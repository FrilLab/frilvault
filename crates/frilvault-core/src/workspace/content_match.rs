use std::path::Path;

use crate::note::{LineContext, NoteAnchor, NoteFile, SourceLines};
use crate::symbol::symbol_marker;

/// Source files larger than this are not read while looking for a moved file.
const MAX_CANDIDATE_BYTES: u64 = 2 * 1024 * 1024;

/// What the notes of one source file say about its content.
pub struct AnchorEvidence {
    symbols: Vec<String>,
    lines: Vec<LineContext>,
}

impl AnchorEvidence {
    pub fn from_notes(note_file: &NoteFile) -> Self {
        Self {
            symbols: ContentMatcher::extract_markers(note_file),
            lines: note_file
                .notes
                .iter()
                .filter_map(|note| note.anchor_context)
                .collect(),
        }
    }

    /// Fraction of anchors found in `content`, or `None` when the notes carry no evidence.
    pub fn score(&self, content: &CandidateContent) -> Option<f32> {
        let total = self.symbols.len() + self.lines.len();
        if total == 0 {
            return None;
        }

        let symbols = self
            .symbols
            .iter()
            .filter(|marker| content.text.contains(marker.as_str()))
            .count();
        let lines = self
            .lines
            .iter()
            .filter(|context| content.lines.contains(context))
            .count();

        Some((symbols + lines) as f32 / total as f32)
    }
}

/// Text of a possible new location for notes whose source file is gone.
pub struct CandidateContent {
    text: String,
    lines: SourceLines,
}

impl CandidateContent {
    pub fn read(workspace_root: &Path, relative_path: &str) -> Option<Self> {
        let metadata = std::fs::metadata(workspace_root.join(relative_path)).ok()?;
        if metadata.len() > MAX_CANDIDATE_BYTES {
            return None;
        }

        let text = read_source_file_content(workspace_root, relative_path)?;
        let lines = SourceLines::new(&text);
        Some(Self { text, lines })
    }
}

pub struct ContentMatcher;

impl ContentMatcher {
    pub fn extract_markers(note_file: &NoteFile) -> Vec<String> {
        note_file
            .notes
            .iter()
            .filter_map(|note| match &note.anchor {
                NoteAnchor::Symbol(symbol) => Some(symbol_marker(symbol)),
                NoteAnchor::Line(_) => None,
            })
            .collect()
    }
}

pub fn read_source_file_content(workspace_root: &Path, relative_path: &str) -> Option<String> {
    std::fs::read_to_string(workspace_root.join(relative_path)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AddNoteRequest, LineAnchor, Note, NoteAnchor, SymbolAnchor, SymbolKind};

    fn candidate(text: &str) -> CandidateContent {
        CandidateContent {
            text: text.to_string(),
            lines: SourceLines::new(text),
        }
    }

    #[test]
    fn score_returns_one_when_all_anchors_are_present() {
        let evidence = AnchorEvidence {
            symbols: vec!["struct UserService".to_string()],
            lines: vec![LineContext::from_text("id: u64,", Some("{"), None)],
        };

        let score = evidence.score(&candidate("pub struct UserService\n{\n    id: u64,\n"));

        assert!((score.unwrap() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn score_is_absent_without_evidence() {
        let evidence = AnchorEvidence::from_notes(&NoteFile::default());

        assert!(evidence.score(&candidate("anything")).is_none());
    }

    #[test]
    fn extract_markers_uses_symbol_signatures_when_available() {
        let note_file = NoteFile {
            notes: vec![Note::new(AddNoteRequest {
                source_file: "src/service.rs".into(),
                anchor: NoteAnchor::Symbol(SymbolAnchor {
                    name: "UserService".to_string(),
                    kind: SymbolKind::Struct,
                    signature: Some("pub struct UserService".to_string()),
                    line_hint: None,
                }),
                content: "note".to_string(),
                tags: None,
            })],
        };

        let markers = ContentMatcher::extract_markers(&note_file);

        assert_eq!(markers, vec!["pub struct UserService"]);
    }

    #[test]
    fn extract_markers_skips_line_anchors() {
        let note_file = NoteFile {
            notes: vec![Note::new(AddNoteRequest {
                source_file: "src/service.rs".into(),
                anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
                content: "note".to_string(),
                tags: None,
            })],
        };

        assert!(ContentMatcher::extract_markers(&note_file).is_empty());
    }
}
