//! Workspace-level application services.
//!
//! Provides statistics, health checks, sync, and repair workflows that operate
//! across the whole workspace rather than a single note file.
//!
//! 워크스페이스 전체를 대상으로 하는 통계, 상태 점검, 동기화, 복구
//! 워크플로를 제공합니다.

use crate::runtime::VaultMutationLock;
use crate::{
    FrilVaultResult, NoteAnchor, RepairSuggestion, SyncResult, WorkspaceExplorer, WorkspaceHealth,
    WorkspaceStats,
    runtime::VaultContext,
    workspace::{
        FileMove, IndexDiff, RepairEngine, WorkspaceIndex, WorkspaceIndexRepository,
        WorkspaceWatcher, build_workspace_explorer,
        content_match::{AnchorEvidence, CandidateContent},
    },
};

const REPAIR_MIN_CONFIDENCE: f32 = 0.7;

/// Application service responsible for workspace-level operations.
///
/// Examples include stats, health checks, and repair suggestions.
///
/// 통계, 상태 점검, 복구 제안 같은 workspace 수준 연산을 담당합니다.
pub struct WorkspaceService {
    pub vault_context: VaultContext,
    pub index_repository: WorkspaceIndexRepository,
    notes_watcher: WorkspaceWatcher,
    mutation_lock: VaultMutationLock,
}

impl WorkspaceService {
    pub fn new(vault_context: VaultContext, index_repository: WorkspaceIndexRepository) -> Self {
        let notes_watcher = WorkspaceWatcher::new(index_repository.clone());
        let mutation_lock = VaultMutationLock::new(index_repository.vault_root());

        Self {
            vault_context,
            index_repository,
            notes_watcher,
            mutation_lock,
        }
    }

    pub fn warm_up(&mut self) -> FrilVaultResult<WorkspaceIndex> {
        let index = self.index_repository.load_or_rebuild()?;
        self.notes_watcher.seed_snapshot(index.clone());

        Ok(index)
    }

    /// Synchronize index and cache state after external note directory changes.
    ///
    /// Editor integrations should invoke this from a file watcher callback when
    /// `.vault/notes` is created, modified, moved, or deleted outside FrilVault.
    pub fn sync_notes_directory_changes(&mut self) -> FrilVaultResult<()> {
        let _lock = self.mutation_lock.acquire()?;
        self.sync_notes_directory_changes_unlocked()
    }

    fn sync_notes_directory_changes_unlocked(&mut self) -> FrilVaultResult<()> {
        self.notes_watcher.sync(&mut self.vault_context)
    }

    /// Synchronize note files after source files are renamed or moved in the workspace.
    ///
    /// Editor integrations should invoke this from a file rename/move callback when
    /// a tracked source file changes path outside FrilVault.
    pub fn sync_source_file_changes(&mut self) -> FrilVaultResult<usize> {
        let _lock = self.mutation_lock.acquire()?;
        self.sync_source_file_changes_unlocked()
    }

    fn sync_source_file_changes_unlocked(&mut self) -> FrilVaultResult<usize> {
        let _ = self.index_repository.load_and_refresh_exists()?;
        let repaired = self.apply_repairs_unlocked()?;

        if repaired > 0 {
            let index = self.index_repository.load()?;
            self.notes_watcher.seed_snapshot(index);
        }

        Ok(repaired)
    }

    pub fn sync_external_changes(
        &mut self,
        sync_notes: bool,
        sync_sources: bool,
    ) -> FrilVaultResult<SyncResult> {
        let _lock = self.mutation_lock.acquire()?;
        let mut notes_synced = false;

        if sync_notes {
            self.sync_notes_directory_changes_unlocked()?;
            notes_synced = true;
        }

        let repairs_applied = if sync_sources {
            self.sync_source_file_changes_unlocked()?
        } else {
            0
        };

        Ok(SyncResult {
            notes_synced,
            repairs_applied,
        })
    }

    pub fn is_vault_gitignored(&self) -> FrilVaultResult<bool> {
        crate::workspace::gitignore::is_vault_gitignored_at(
            self.index_repository.workspace_root(),
            self.index_repository.vault_root(),
        )
    }

    pub fn append_vault_to_gitignore(&self) -> FrilVaultResult<()> {
        crate::workspace::gitignore::append_vault_to_gitignore_at(
            self.index_repository.workspace_root(),
            self.index_repository.vault_root(),
        )
    }

    pub fn stats(&mut self) -> FrilVaultResult<WorkspaceStats> {
        let index = self.index_repository.load_and_refresh_exists()?;

        let records = self.vault_context.list_all_note_files()?;

        let mut stats = WorkspaceStats {
            file_count: index.files.len(),
            ..Default::default()
        };

        for file in index.files {
            stats.total_notes += file.note_count;

            if file.exists {
                stats.existing_files += 1;
            } else {
                stats.missing_files += 1;
            }
        }

        for record in records {
            for note in record.note_file.notes {
                match note.anchor {
                    NoteAnchor::Line(_) => stats.line_notes += 1,
                    NoteAnchor::Symbol(_) => stats.symbol_notes += 1,
                }
            }
        }

        Ok(stats)
    }

    pub fn index(&mut self) -> FrilVaultResult<WorkspaceIndex> {
        self.index_repository.load_and_refresh_exists()
    }

    pub fn explorer(&mut self) -> FrilVaultResult<WorkspaceExplorer> {
        let index = self.index_repository.load_and_refresh_exists()?;
        let exists_by_file = index
            .files
            .iter()
            .map(|file| (file.source_file.clone(), file.exists))
            .collect::<std::collections::HashMap<_, _>>();

        let records = self.vault_context.list_all_note_files()?;

        let entries = records.into_iter().map(|record| {
            let source_file = record.source_file.to_string_lossy().into_owned();
            let exists = exists_by_file.get(&source_file).copied().unwrap_or(true);

            (source_file, exists, record.note_file.notes)
        });

        Ok(build_workspace_explorer(entries))
    }

    pub fn health_check(&mut self) -> FrilVaultResult<WorkspaceHealth> {
        let index = self.index_repository.load_and_refresh_exists()?;

        let mut health = WorkspaceHealth::default();

        for file in index.files {
            if !file.exists {
                health.missing_source_files.push(file.source_file);
            }
        }

        Ok(health)
    }

    pub fn repair_suggestions(&mut self) -> FrilVaultResult<Vec<RepairSuggestion>> {
        Ok(self
            .rank_repairs()?
            .into_iter()
            .map(|repair| RepairSuggestion {
                missing_file: repair.missing_file,
                candidates: repair
                    .candidates
                    .into_iter()
                    .map(|candidate| candidate.path)
                    .collect(),
            })
            .collect())
    }

    fn rank_repairs(&mut self) -> FrilVaultResult<Vec<RankedRepair>> {
        let missing_files = self.health_check()?.missing_source_files;
        if missing_files.is_empty() {
            return Ok(Vec::new());
        }

        let mut repairs = missing_files
            .into_iter()
            .map(|missing_file| {
                let evidence = self.anchor_evidence(&missing_file);
                let repair = RankedRepair {
                    missing_file,
                    candidates: Vec::new(),
                };
                (repair, evidence)
            })
            .collect::<Vec<_>>();

        let workspace_root = self.index_repository.workspace_root();
        for path in self.vault_context.scan_workspace_files()? {
            let content = CandidateContent::read(workspace_root, &path);

            for (repair, evidence) in &mut repairs {
                let candidate =
                    RepairCandidate::new(&repair.missing_file, &path, evidence, content.as_ref());
                if path != repair.missing_file && candidate.confidence() >= REPAIR_MIN_CONFIDENCE {
                    repair.candidates.push(candidate);
                }
            }
        }

        Ok(repairs
            .into_iter()
            .map(|(mut repair, _)| {
                repair.candidates.sort_by(|left, right| {
                    right
                        .rank()
                        .partial_cmp(&left.rank())
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| left.path.cmp(&right.path))
                });
                repair
            })
            .collect())
    }

    fn anchor_evidence(&mut self, source_file: &str) -> AnchorEvidence {
        let note_file = self
            .vault_context
            .load_notes(std::path::Path::new(source_file))
            .unwrap_or_default();

        AnchorEvidence::from_notes(&note_file)
    }

    pub fn repair_confidence(
        &mut self,
        missing_file: &str,
        candidate: &str,
    ) -> FrilVaultResult<f32> {
        let evidence = self.anchor_evidence(missing_file);
        let content = CandidateContent::read(self.index_repository.workspace_root(), candidate);

        Ok(RepairCandidate::new(missing_file, candidate, &evidence, content.as_ref()).confidence())
    }

    pub fn apply_repair_moves(&mut self, moves: Vec<FileMove>) -> FrilVaultResult<usize> {
        let _lock = self.mutation_lock.acquire()?;
        self.apply_repair_moves_unlocked(moves)
    }

    fn apply_repair_moves_unlocked(&mut self, moves: Vec<FileMove>) -> FrilVaultResult<usize> {
        let applied = RepairEngine::apply_moves_with_min_confidence(
            &mut self.vault_context,
            moves,
            REPAIR_MIN_CONFIDENCE,
        )?;

        for mv in &applied {
            self.index_repository.move_source_file(&mv.from, &mv.to)?;
        }

        Ok(applied.len())
    }

    /// Moves notes of missing source files to where their code is now.
    ///
    /// Only unambiguous matches are applied. Files that merely share a name are left
    /// for `repair_suggestions`, because moving notes to the wrong file loses them.
    ///
    /// 사라진 source file의 note를 현재 코드 위치로 옮깁니다. 후보가 하나로 분명할
    /// 때만 적용하며, 이름만 같은 파일은 `repair_suggestions`에서 선택하도록 남깁니다.
    pub fn apply_repairs(&mut self) -> FrilVaultResult<usize> {
        let _lock = self.mutation_lock.acquire()?;
        self.apply_repairs_unlocked()
    }

    fn apply_repairs_unlocked(&mut self) -> FrilVaultResult<usize> {
        let moves = self
            .rank_repairs()?
            .into_iter()
            .filter_map(|repair| {
                let confidence = repair.unambiguous()?.confidence();
                let to = repair.candidates.into_iter().next()?.path;

                Some(FileMove {
                    from: repair.missing_file,
                    to,
                    confidence,
                })
            })
            .collect();

        self.apply_repair_moves_unlocked(moves)
    }
}

struct RankedRepair {
    missing_file: String,
    /// Best candidate first.
    candidates: Vec<RepairCandidate>,
}

impl RankedRepair {
    fn unambiguous(&self) -> Option<&RepairCandidate> {
        let best = self.candidates.first()?;
        let tied = self
            .candidates
            .get(1)
            .is_some_and(|second| second.rank() == best.rank());

        (!tied && best.content_score != Some(0.0)).then_some(best)
    }
}

struct RepairCandidate {
    path: String,
    path_score: f32,
    /// `None` when the notes or the candidate offer nothing to compare.
    content_score: Option<f32>,
}

impl RepairCandidate {
    fn new(
        missing_file: &str,
        path: &str,
        evidence: &AnchorEvidence,
        content: Option<&CandidateContent>,
    ) -> Self {
        Self {
            path: path.to_string(),
            path_score: IndexDiff::similarity_score(missing_file, path),
            content_score: content.and_then(|content| evidence.score(content)),
        }
    }

    fn confidence(&self) -> f32 {
        IndexDiff::combined_repair_score(self.path_score, self.content_score.unwrap_or(0.0))
    }

    /// Matching content outranks a matching path.
    fn rank(&self) -> (f32, f32) {
        (self.content_score.unwrap_or(0.0), self.path_score)
    }
}
