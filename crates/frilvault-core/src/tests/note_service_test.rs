use super::helper::{create_test_note_service, create_test_workspace};
use crate::{
    AddNoteRequest, FrilVaultError, LineAnchor, NoteAnchor, NoteQuery, SymbolAnchor, SymbolKind,
    UpdateNoteRequest,
    constants::NOTE_FILE_EXTENSION,
    workspace::{PathResolver, WorkspaceIndexRepository},
};

use std::{fs, path::PathBuf};

#[test]
fn add_line_type_note_creates_json_file() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    let input = AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: crate::note::NoteAnchor::Line(crate::note::LineAnchor {
            line: 10,
            column: 5,
        }),
        content: "여기서 스캔이 시작된다.".to_string(),
        tags: None,
    };

    service.add_note(input).unwrap();

    let note_path = workspace_root
        .join(".vault")
        .join("notes")
        .join(format!("src/main.rs.{}", NOTE_FILE_EXTENSION));

    assert!(note_path.exists());

    let content = fs::read_to_string(note_path).unwrap();

    assert!(content.contains("여기서 스캔이 시작된다."));
}

#[test]
fn add_note_rejects_zero_based_anchor_coordinates() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    for anchor in [
        NoteAnchor::Line(LineAnchor { line: 0, column: 1 }),
        NoteAnchor::Line(LineAnchor { line: 1, column: 0 }),
        NoteAnchor::Symbol(SymbolAnchor {
            name: "main".to_string(),
            kind: SymbolKind::Function,
            signature: None,
            line_hint: Some(0),
        }),
        NoteAnchor::Symbol(SymbolAnchor {
            name: "   ".to_string(),
            kind: SymbolKind::Unknown,
            signature: None,
            line_hint: None,
        }),
    ] {
        let result = service.add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor,
            content: "invalid anchor".to_string(),
            tags: None,
        });
        assert!(result.is_err());
    }

    assert!(
        !workspace_root
            .join(format!(".vault/notes/src/main.rs.{NOTE_FILE_EXTENSION}"))
            .exists()
    );
}

#[test]
fn add_note_prevents_new_duplicates_without_conflating_anchor_kinds() {
    let workspace = create_test_workspace();
    let mut service = create_test_note_service(workspace.root());
    let line_anchor = NoteAnchor::Line(LineAnchor { line: 2, column: 4 });

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: line_anchor.clone(),
            content: "existing line note".to_string(),
            tags: None,
        })
        .unwrap();

    let duplicate = service.add_note(AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: line_anchor,
        content: "must not replace existing note".to_string(),
        tags: None,
    });
    assert!(matches!(
        duplicate,
        Err(FrilVaultError::DuplicateNoteAnchor(_))
    ));

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 2, column: 5 }),
            content: "separate line position".to_string(),
            tags: None,
        })
        .unwrap();
    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "parse".to_string(),
                kind: SymbolKind::Function,
                signature: Some("fn parse()".to_string()),
                line_hint: Some(2),
            }),
            content: "symbol note on the same line".to_string(),
            tags: None,
        })
        .unwrap();

    let duplicate_symbol = service.add_note(AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: NoteAnchor::Symbol(SymbolAnchor {
            name: "parse".to_string(),
            kind: SymbolKind::Function,
            signature: Some("fn parse()".to_string()),
            line_hint: Some(20),
        }),
        content: "same symbol with a newer location hint".to_string(),
        tags: None,
    });
    assert!(matches!(
        duplicate_symbol,
        Err(FrilVaultError::DuplicateNoteAnchor(_))
    ));

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "parse".to_string(),
                kind: SymbolKind::Function,
                signature: Some("fn parse(input: u32)".to_string()),
                line_hint: Some(20),
            }),
            content: "another stable symbol signature".to_string(),
            tags: None,
        })
        .unwrap();

    let notes = service.list_notes("src/main.rs").unwrap();
    assert_eq!(notes.len(), 4);
    assert!(
        notes
            .iter()
            .any(|note| note.note.content == "existing line note")
    );
    assert!(
        !notes
            .iter()
            .any(|note| note.note.content == "must not replace existing note")
    );
}

#[test]
fn duplicate_guard_keeps_preexisting_multiple_notes_readable() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);
    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 4, column: 2 }),
            content: "original note".to_string(),
            tags: Some(vec!["original".to_string()]),
        })
        .unwrap();
    drop(service);

    let note_path = workspace_root
        .join(".vault")
        .join("notes")
        .join(format!("src/main.rs.{NOTE_FILE_EXTENSION}"));
    let mut file: serde_json::Value =
        serde_json::from_slice(&fs::read(&note_path).unwrap()).unwrap();
    let mut legacy_duplicate = file["notes"][0].clone();
    legacy_duplicate["id"] = serde_json::Value::String(uuid::Uuid::new_v4().to_string());
    legacy_duplicate["content"] = serde_json::Value::String("legacy note to preserve".to_string());
    legacy_duplicate["tags"] = serde_json::json!(["legacy"]);
    file["notes"].as_array_mut().unwrap().push(legacy_duplicate);
    fs::write(&note_path, serde_json::to_vec(&file).unwrap()).unwrap();

    let mut service = create_test_note_service(workspace_root);
    let duplicate = service.add_note(AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: NoteAnchor::Line(LineAnchor { line: 4, column: 2 }),
        content: "must not replace legacy notes".to_string(),
        tags: None,
    });

    assert!(matches!(
        duplicate,
        Err(FrilVaultError::DuplicateNoteAnchor(_))
    ));
    let notes = service.list_notes("src/main.rs").unwrap();
    assert_eq!(notes.len(), 2);
    assert!(
        notes
            .iter()
            .any(|note| note.note.content == "original note")
    );
    assert!(
        notes
            .iter()
            .any(|note| note.note.content == "legacy note to preserve")
    );
}

#[test]
fn add_symbol_type_note_creates_json_file() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    let input = AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: crate::note::NoteAnchor::Symbol(crate::note::SymbolAnchor {
            name: "NoteService::add_note".to_string(),
            kind: SymbolKind::Method,
            signature: Some(
                "fn add_note(&self, input: AddNoteRequest) -> FrilVaultResult<Note>".to_owned(),
            ),
            line_hint: Some(34),
        }),
        content: "symbol anchor test".to_string(),
        tags: None,
    };

    service.add_note(input).unwrap();

    let note_path = workspace_root
        .join(".vault")
        .join("notes")
        .join(format!("src/main.rs.{}", NOTE_FILE_EXTENSION));

    assert!(note_path.exists());

    let notes = service.list_notes("src/main.rs").unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].note.content, "symbol anchor test");
    match &notes[0].note.anchor {
        NoteAnchor::Symbol(anchor) => {
            assert_eq!(anchor.name, "NoteService::add_note");
            assert_eq!(anchor.kind, SymbolKind::Method);
            assert_eq!(
                anchor.signature.as_deref(),
                Some("fn add_note(&self, input: AddNoteRequest) -> FrilVaultResult<Note>")
            );
            assert_eq!(anchor.line_hint, Some(34));
        }
        _ => panic!("Expected SymbolAnchor"),
    }
}

#[test]
fn load_notes_from_existing_json() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/lib.rs".into(),
            anchor: crate::note::NoteAnchor::Line(crate::note::LineAnchor { line: 1, column: 1 }),
            content: "lib 진입점".to_string(),
            tags: None,
        })
        .unwrap();

    let notes = service.list_notes("src/lib.rs").unwrap();

    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].note.content, "lib 진입점");
}

#[test]
fn add_note_and_load_note() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: crate::note::NoteAnchor::Line(crate::note::LineAnchor {
                line: 10,
                column: 5,
            }),
            content: "여기서 스캔 시작".to_string(),
            tags: None,
        })
        .unwrap();

    let notes = service.list_notes("src/main.rs").unwrap();

    assert_eq!(notes.len(), 1);

    assert_eq!(notes[0].note.content, "여기서 스캔 시작");

    match &notes[0].note.anchor {
        crate::note::NoteAnchor::Line(anchor) => {
            assert_eq!(anchor.line, 10);
            assert_eq!(anchor.column, 5);
        }
        _ => panic!("Expected LineAnchor"),
    }
}

#[test]
fn add_note_accepts_absolute_workspace_path_without_writing_a_sidecar() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let source_file = workspace_root.join("src/main.rs");
    fs::create_dir_all(source_file.parent().unwrap()).unwrap();
    fs::write(&source_file, "fn main() {}\n").unwrap();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: source_file.clone(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "absolute workspace path".to_string(),
            tags: None,
        })
        .unwrap();

    let notes = service.list_notes("src/main.rs").unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].note.content, "absolute workspace path");
    assert!(!workspace_root.join("src/main.rs.json").exists());
}

#[cfg(unix)]
#[test]
fn add_note_accepts_an_absolute_path_through_a_workspace_symlink() {
    use std::os::unix::fs::symlink;

    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let source_file = workspace_root.join("src/main.rs");
    fs::create_dir_all(source_file.parent().unwrap()).unwrap();
    fs::write(&source_file, "fn main() {}\n").unwrap();
    let alias = workspace_root.with_extension("alias");
    symlink(workspace_root, &alias).unwrap();
    let mut service = create_test_note_service(workspace_root);

    let result = service.add_note(AddNoteRequest {
        source_file: alias.join("src/main.rs"),
        anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
        content: "same workspace through a symlink".to_string(),
        tags: None,
    });
    fs::remove_file(&alias).unwrap();

    result.unwrap();
    assert_eq!(service.list_notes("src/main.rs").unwrap().len(), 1);
}

#[cfg(unix)]
#[test]
fn add_note_rejects_a_relative_symlink_that_escapes_the_workspace() {
    use std::os::unix::fs::symlink;

    let workspace = create_test_workspace();
    let outside = create_test_workspace();
    symlink(outside.root(), workspace.root().join("outside-link")).unwrap();
    let mut service = create_test_note_service(workspace.root());

    let result = service.add_note(AddNoteRequest {
        source_file: "outside-link/escape.rs".into(),
        anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
        content: "must not follow the symlink".to_string(),
        tags: None,
    });

    assert!(matches!(
        result,
        Err(FrilVaultError::SourcePathOutsideWorkspace)
    ));
    assert!(!outside.root().join("escape.rs.json").exists());
}

#[test]
fn add_note_rejects_parent_traversal_without_writing_outside_notes_root() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    let result = service.add_note(AddNoteRequest {
        source_file: "../../escaped.rs".into(),
        anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
        content: "must not escape".to_string(),
        tags: None,
    });

    assert!(matches!(
        result,
        Err(FrilVaultError::SourcePathOutsideWorkspace)
    ));
    assert!(!workspace_root.join("escaped.rs.json").exists());
}

#[test]
fn add_note_rejects_absolute_path_outside_workspace_without_writing() {
    let workspace = create_test_workspace();
    let outside = create_test_workspace();
    let outside_source = outside.root().join("outside.rs");
    let mut service = create_test_note_service(workspace.root());

    let result = service.add_note(AddNoteRequest {
        source_file: outside_source.clone(),
        anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
        content: "must stay in the vault".to_string(),
        tags: None,
    });

    assert!(matches!(
        result,
        Err(FrilVaultError::SourcePathOutsideWorkspace)
    ));
    assert!(!outside_source.with_extension("rs.json").exists());
}

#[test]
fn update_and_delete_accept_absolute_workspace_paths() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let source_file = workspace_root.join("src/main.rs");
    fs::create_dir_all(source_file.parent().unwrap()).unwrap();
    fs::write(&source_file, "fn main() {}\n").unwrap();
    let mut service = create_test_note_service(workspace_root);
    let note = service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "before".to_string(),
            tags: None,
        })
        .unwrap();

    service
        .update_note(
            &source_file,
            note.id,
            UpdateNoteRequest {
                content: "after".to_string(),
                tags: None,
                expected_updated_at: None,
            },
        )
        .unwrap();
    assert_eq!(
        service.list_notes("src/main.rs").unwrap()[0].note.content,
        "after"
    );

    service.delete_note(&source_file, note.id).unwrap();
    assert!(service.list_notes("src/main.rs").unwrap().is_empty());
    assert!(!workspace_root.join("src/main.rs.json").exists());
}

#[test]
fn delete_note_removes_note() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    let note = service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: crate::note::NoteAnchor::Line(crate::note::LineAnchor {
                line: 10,
                column: 5,
            }),
            content: "delete me".to_string(),
            tags: None,
        })
        .unwrap();

    service.delete_note("src/main.rs", note.id).unwrap();

    let notes = service.list_notes("src/main.rs").unwrap();

    assert_eq!(notes.len(), 0);
}

#[test]
fn delete_note_rejects_duplicate_ids_without_deleting_any_note() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);
    let first = service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "first".to_string(),
            tags: None,
        })
        .unwrap();
    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 2, column: 1 }),
            content: "second".to_string(),
            tags: None,
        })
        .unwrap();
    let note_path = workspace_root
        .join(".vault/notes")
        .join(format!("src/main.rs.{NOTE_FILE_EXTENSION}"));
    let mut note_file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&note_path).unwrap()).unwrap();
    note_file["notes"][1]["id"] = note_file["notes"][0]["id"].clone();
    fs::write(&note_path, serde_json::to_string(&note_file).unwrap()).unwrap();

    let mut fresh_service = create_test_note_service(workspace_root);
    let result = fresh_service.delete_note("src/main.rs", first.id);

    assert!(result.is_err());
    let persisted: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(note_path).unwrap()).unwrap();
    assert_eq!(persisted["notes"].as_array().unwrap().len(), 2);
}

#[test]
fn find_note_by_id_rejects_duplicate_ids_across_files() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);
    let first = service
        .add_note(AddNoteRequest {
            source_file: "src/first.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "first".to_string(),
            tags: None,
        })
        .unwrap();
    service
        .add_note(AddNoteRequest {
            source_file: "src/second.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "second".to_string(),
            tags: None,
        })
        .unwrap();
    let second_note_path = workspace_root
        .join(".vault/notes")
        .join(format!("src/second.rs.{NOTE_FILE_EXTENSION}"));
    let mut note_file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&second_note_path).unwrap()).unwrap();
    note_file["notes"][0]["id"] = serde_json::Value::String(first.id.to_string());
    fs::write(
        &second_note_path,
        serde_json::to_string(&note_file).unwrap(),
    )
    .unwrap();

    let mut fresh_service = create_test_note_service(workspace_root);
    assert!(fresh_service.find_note_by_id(first.id).is_err());
}

#[test]
fn update_note_changes_content() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    let note = service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: crate::note::NoteAnchor::Line(crate::note::LineAnchor {
                line: 10,
                column: 5,
            }),
            content: "old content".to_string(),
            tags: None,
        })
        .unwrap();

    service
        .update_note(
            "src/main.rs",
            note.id,
            UpdateNoteRequest {
                content: "new content".to_string(),
                tags: None,
                expected_updated_at: None,
            },
        )
        .unwrap();

    let notes = service.list_notes("src/main.rs").unwrap();

    assert_eq!(notes.len(), 1);

    assert_eq!(notes[0].note.content, "new content");
}

#[test]
fn update_note_changes_tags() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    let note = service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "tagged".to_string(),
            tags: Some(vec!["alpha".to_string()]),
        })
        .unwrap();

    service
        .update_note(
            "src/main.rs",
            note.id,
            UpdateNoteRequest {
                content: "tagged".to_string(),
                tags: Some(vec!["beta".to_string(), "gamma".to_string()]),
                expected_updated_at: None,
            },
        )
        .unwrap();

    let notes = service.list_notes("src/main.rs").unwrap();
    assert_eq!(notes[0].note.tags, vec!["beta", "gamma"]);
}

// Regression: stale expected_updated_at must not overwrite a newer note revision.
// 회귀 검증: stale expected_updated_at로 더 새로운 note revision을 덮어쓰면 안 됩니다.
#[test]
fn update_note_rejects_stale_expected_updated_at() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    let note = service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "original".to_string(),
            tags: None,
        })
        .unwrap();

    let stale = note.updated_at - jiff::SignedDuration::from_secs(1);

    assert!(matches!(
        service.update_note(
            "src/main.rs",
            note.id,
            UpdateNoteRequest {
                content: "conflict".to_string(),
                tags: None,
                expected_updated_at: Some(stale),
            },
        ),
        Err(FrilVaultError::ConcurrentModification(id)) if id == note.id
    ));

    let notes = service.list_notes("src/main.rs").unwrap();
    assert_eq!(notes[0].note.content, "original");
}

#[test]
fn search_notes_finds_matching_notes() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),

            anchor: NoteAnchor::Line(LineAnchor {
                line: 10,
                column: 5,
            }),

            content: "parser 개선 필요".to_string(),
            tags: None,
        })
        .unwrap();

    service
        .add_note(AddNoteRequest {
            source_file: "src/lib.rs".into(),

            anchor: NoteAnchor::Line(LineAnchor { line: 3, column: 1 }),

            content: "Parser trait 검토".to_string(),
            tags: None,
        })
        .unwrap();

    service
        .add_note(AddNoteRequest {
            source_file: "src/mod.rs".into(),

            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),

            content: "hello world".to_string(),
            tags: None,
        })
        .unwrap();

    let notes = service.search_notes("parser").unwrap();

    assert_eq!(notes.len(), 2,);

    assert!(
        notes
            .iter()
            .any(|result| result.source_file == std::path::Path::new("src/main.rs"))
    );

    // case_insensitive
    let notes = service.search_notes("PARSER").unwrap();

    assert_eq!(notes.len(), 2,);
}

#[test]
fn search_finds_symbol_anchor() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/service.rs".into(),

            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "NoteService::add_note".to_string(),

                kind: SymbolKind::Method,

                signature: None,

                line_hint: None,
            }),

            content: "service logic".to_string(),
            tags: None,
        })
        .unwrap();

    let results = service.search_notes("add_note").unwrap();

    assert_eq!(results.len(), 1,);
}

#[test]
fn search_by_symbol_returns_matching_notes() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),

            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "main".to_string(),

                kind: SymbolKind::Function,

                signature: None,

                line_hint: None,
            }),

            content: "main symbol note".to_string(),
            tags: None,
        })
        .unwrap();

    let results = service.search_by_symbol("main").unwrap();

    assert_eq!(results.len(), 1);

    assert_eq!(results[0].note.content, "main symbol note");
}

#[test]
fn search_by_symbol_returns_empty_when_not_found() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),

            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "main".to_string(),

                kind: SymbolKind::Function,

                signature: None,

                line_hint: None,
            }),

            content: "main symbol note".to_string(),
            tags: None,
        })
        .unwrap();

    let results = service.search_by_symbol("parser").unwrap();

    assert!(results.is_empty());
}

#[test]
fn list_symbol_notes_returns_only_symbol_notes() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "line".to_string(),
            tags: None,
        })
        .unwrap();

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "main".to_string(),
                kind: SymbolKind::Function,
                signature: None,
                line_hint: None,
            }),
            content: "symbol".to_string(),
            tags: None,
        })
        .unwrap();

    let results = service.list_symbol_notes("src/main.rs").unwrap();

    assert_eq!(results.len(), 1);

    match &results[0].note.anchor {
        NoteAnchor::Symbol(anchor) => {
            assert_eq!(anchor.name, "main");
        }
        _ => panic!("expected symbol note"),
    }
}

#[test]
fn find_symbol_note_returns_matching_symbol() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "Parser".to_string(),
                kind: SymbolKind::Struct,
                signature: None,
                line_hint: None,
            }),
            content: "parser note".to_string(),
            tags: None,
        })
        .unwrap();

    let result = service.find_symbol_note("src/main.rs", "Parser").unwrap();

    assert!(result.is_some());

    assert_eq!(result.unwrap().note.content, "parser note");
}

#[test]
fn add_note_updates_persisted_index() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    fs::create_dir_all(workspace_root.join("src")).unwrap();
    fs::write(workspace_root.join("src/main.rs"), "").unwrap();

    let mut service = create_test_note_service(workspace_root);
    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "indexed note".to_string(),
            tags: None,
        })
        .unwrap();

    let index = WorkspaceIndexRepository::new(PathResolver::new(workspace_root))
        .load()
        .unwrap();

    assert_eq!(index.files.len(), 1);
    assert_eq!(index.files[0].source_file, "src/main.rs");
    assert_eq!(index.files[0].note_count, 1);
    assert!(index.files[0].exists);
}

#[test]
fn update_rolls_back_note_when_index_write_fails() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    fs::create_dir_all(workspace_root.join("src")).unwrap();
    fs::write(workspace_root.join("src/main.rs"), "").unwrap();
    let mut service = create_test_note_service(workspace_root);
    let original = service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "original".to_string(),
            tags: None,
        })
        .unwrap();
    let note_path = workspace_root.join(".vault/notes/src/main.rs.json");
    let index_path = workspace_root.join(".vault/index/workspace.json");
    let original_note = fs::read(&note_path).unwrap();
    let original_index = fs::read(&index_path).unwrap();

    service.fail_index_writes_after(0);
    let error = service
        .update_note(
            "src/main.rs",
            original.id,
            UpdateNoteRequest {
                content: "must roll back".to_string(),
                tags: None,
                expected_updated_at: None,
            },
        )
        .unwrap_err();

    assert!(matches!(
        error,
        FrilVaultError::NoteOperationFailed {
            rollback: crate::TagOperationRollback::Succeeded,
            ..
        }
    ));
    assert_eq!(fs::read(note_path).unwrap(), original_note);
    assert_eq!(fs::read(index_path).unwrap(), original_index);
    assert_eq!(
        service.list_notes("src/main.rs").unwrap()[0].note.content,
        "original"
    );
}

#[test]
fn delete_note_updates_persisted_index_count() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();
    fs::create_dir_all(workspace_root.join("src")).unwrap();
    fs::write(workspace_root.join("src/main.rs"), "").unwrap();

    let mut service = create_test_note_service(workspace_root);
    let first = service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "first".to_string(),
            tags: None,
        })
        .unwrap();
    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 2, column: 1 }),
            content: "second".to_string(),
            tags: None,
        })
        .unwrap();

    service.delete_note("src/main.rs", first.id).unwrap();

    let index = WorkspaceIndexRepository::new(PathResolver::new(workspace_root))
        .load()
        .unwrap();

    assert_eq!(index.files.len(), 1);
    assert_eq!(index.files[0].note_count, 1);
}

#[test]
fn search_notes_by_file_returns_notes_for_source_file() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();

    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "main note".to_string(),
            tags: None,
        })
        .unwrap();

    service
        .add_note(AddNoteRequest {
            source_file: "src/parser/lib.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 3, column: 2 }),
            content: "parser note".to_string(),
            tags: None,
        })
        .unwrap();

    let results = service.search_notes_by_file("src/parser/lib.rs").unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].source_file, PathBuf::from("src/parser/lib.rs"));
    assert_eq!(results[0].note.content, "parser note");
}

#[test]
fn search_notes_by_file_accepts_absolute_workspace_paths() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();

    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "absolute path note".to_string(),
            tags: None,
        })
        .unwrap();

    let results = service
        .search_notes_by_file(workspace_root.join("src/main.rs"))
        .unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].source_file, PathBuf::from("src/main.rs"));
}

#[test]
fn search_by_tag_returns_matching_notes() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();

    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "bug fix".to_string(),
            tags: Some(vec!["bug".to_string(), "optimization".to_string()]),
        })
        .unwrap();

    service
        .add_note(AddNoteRequest {
            source_file: "src/lib.rs".into(),
            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "Architecture".to_string(),
                kind: SymbolKind::Struct,
                signature: None,
                line_hint: Some(7),
            }),
            content: "architecture note".to_string(),
            tags: Some(vec!["#architecture".to_string()]),
        })
        .unwrap();

    service
        .add_note(AddNoteRequest {
            source_file: "src/other.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "untagged".to_string(),
            tags: None,
        })
        .unwrap();

    let bug_notes = service.search_by_tag("bug").unwrap();
    assert_eq!(bug_notes.len(), 1);
    assert_eq!(bug_notes[0].note.content, "bug fix");

    let architecture_notes = service.search_by_tag("ARCHITECTURE").unwrap();
    assert_eq!(architecture_notes.len(), 1);
    assert_eq!(architecture_notes[0].note.content, "architecture note");
    assert!(matches!(
        architecture_notes[0].note.anchor,
        NoteAnchor::Symbol(_)
    ));

    let prefixed_architecture_notes = service.search_by_tag("#architecture").unwrap();
    assert_eq!(prefixed_architecture_notes.len(), 1);
}

#[test]
fn search_by_tag_returns_empty_when_not_found() {
    let workspace = create_test_workspace();
    let mut service = create_test_note_service(workspace.root());

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "tagged note".to_string(),
            tags: Some(vec!["todo".to_string()]),
        })
        .unwrap();

    assert!(service.search_by_tag("architecture").unwrap().is_empty());
}

#[test]
fn query_notes_combines_file_keyword_and_tag_filters() {
    let workspace = create_test_workspace();
    let workspace_root = workspace.root();

    let mut service = create_test_note_service(workspace_root);

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "parser bug fix".to_string(),
            tags: Some(vec!["bug".to_string()]),
        })
        .unwrap();

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 2, column: 1 }),
            content: "architecture note".to_string(),
            tags: Some(vec!["architecture".to_string()]),
        })
        .unwrap();

    service
        .add_note(AddNoteRequest {
            source_file: "src/lib.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "parser in lib".to_string(),
            tags: Some(vec!["bug".to_string()]),
        })
        .unwrap();

    let keyword_and_file = service
        .query_notes(&NoteQuery {
            source_file: Some("src/main.rs".into()),
            keyword: Some("parser".to_string()),
            tag: None,
            symbol: None,
        })
        .unwrap();
    assert_eq!(keyword_and_file.len(), 1);
    assert_eq!(keyword_and_file[0].note.content, "parser bug fix");

    let tag_and_file = service
        .query_notes(&NoteQuery {
            source_file: Some("src/main.rs".into()),
            keyword: None,
            tag: Some("bug".to_string()),
            symbol: None,
        })
        .unwrap();
    assert_eq!(tag_and_file.len(), 1);
    assert_eq!(tag_and_file[0].note.content, "parser bug fix");

    let all_filters = service
        .query_notes(&NoteQuery {
            source_file: Some("src/main.rs".into()),
            keyword: Some("parser".to_string()),
            tag: Some("bug".to_string()),
            symbol: None,
        })
        .unwrap();
    assert_eq!(all_filters.len(), 1);
    assert_eq!(all_filters[0].note.content, "parser bug fix");

    let tag_and_keyword = service
        .query_notes(&NoteQuery {
            source_file: None,
            keyword: Some("parser".to_string()),
            tag: Some("bug".to_string()),
            symbol: None,
        })
        .unwrap();
    assert_eq!(tag_and_keyword.len(), 2);
}

#[test]
fn query_notes_symbol_filter_only_matches_symbol_anchors() {
    let workspace = create_test_workspace();
    let mut service = create_test_note_service(workspace.root());

    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "parse_config documentation".to_string(),
            tags: None,
        })
        .unwrap();
    service
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Symbol(SymbolAnchor {
                name: "parse_config".to_string(),
                kind: SymbolKind::Function,
                signature: None,
                line_hint: Some(2),
            }),
            content: "Parser configuration details".to_string(),
            tags: None,
        })
        .unwrap();

    let results = service
        .query_notes(&NoteQuery {
            source_file: None,
            keyword: None,
            tag: None,
            symbol: Some("PARSE_CONFIG".to_string()),
        })
        .unwrap();

    assert_eq!(results.len(), 1);
    assert!(matches!(
        results[0].note.anchor,
        NoteAnchor::Symbol(SymbolAnchor { ref name, .. }) if name == "parse_config"
    ));
}

#[test]
fn query_notes_file_filter_accepts_a_workspace_directory() {
    let workspace = create_test_workspace();
    fs::create_dir_all(workspace.root().join("src/core")).unwrap();
    let mut service = create_test_note_service(workspace.root());

    for source_file in ["src/core/parser.rs", "src/core/cache.rs", "src/main.rs"] {
        service
            .add_note(AddNoteRequest {
                source_file: source_file.into(),
                anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
                content: source_file.to_string(),
                tags: None,
            })
            .unwrap();
    }

    let results = service
        .query_notes(&NoteQuery {
            source_file: Some("src/core".into()),
            keyword: None,
            tag: None,
            symbol: None,
        })
        .unwrap();

    assert_eq!(
        results
            .iter()
            .map(|view| view.source_file.to_string_lossy().to_string())
            .collect::<Vec<_>>(),
        vec!["src/core/cache.rs", "src/core/parser.rs"]
    );

    let absolute_results = service
        .query_notes(&NoteQuery {
            source_file: Some(workspace.root().join("src/core")),
            keyword: None,
            tag: None,
            symbol: None,
        })
        .unwrap();

    assert_eq!(absolute_results.len(), 2);
}

#[test]
fn concurrent_cached_services_reject_duplicates_and_preserve_both_anchor_kinds() {
    use std::sync::{Arc, Barrier};

    let workspace = create_test_workspace();
    let source_file = "src/노트.ts";
    let source = "\nfunction parse() {}\n";
    fs::create_dir_all(workspace.root().join("src")).unwrap();
    fs::write(workspace.root().join(source_file), source).unwrap();
    let barrier = Arc::new(Barrier::new(12));
    let handles: Vec<_> = (0..12)
        .map(|index| {
            let mut service = create_test_note_service(workspace.root());
            // Every writer has the same stale empty snapshot before locking.
            assert!(service.list_notes(source_file).unwrap().is_empty());
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                let anchor = if index % 2 == 0 {
                    NoteAnchor::Line(LineAnchor { line: 2, column: 1 })
                } else {
                    NoteAnchor::Symbol(SymbolAnchor {
                        name: "parse".to_string(),
                        kind: SymbolKind::Function,
                        signature: Some("function parse() {}".to_string()),
                        line_hint: Some(index + 1),
                    })
                };
                service.add_note(AddNoteRequest {
                    source_file: source_file.into(),
                    anchor,
                    content: format!("writer {index}"),
                    tags: None,
                })
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 2);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(FrilVaultError::DuplicateNoteAnchor(_))))
            .count(),
        10
    );
    let mut reopened = create_test_note_service(workspace.root());
    let persisted = reopened.list_notes(source_file).unwrap();
    assert_eq!(persisted.len(), 2);
    for saved in results.into_iter().filter_map(Result::ok) {
        assert!(persisted.iter().any(|view| view.note == saved));
    }
    assert_eq!(
        fs::read(workspace.root().join(source_file)).unwrap(),
        source.as_bytes()
    );
}

#[test]
fn cached_service_checks_newer_persisted_notes_before_adding() {
    let workspace = create_test_workspace();
    let mut cached = create_test_note_service(workspace.root());
    assert!(cached.list_notes("src/main.rs").unwrap().is_empty());
    let mut other = create_test_note_service(workspace.root());
    let saved = other
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
            content: "external writer".to_string(),
            tags: None,
        })
        .unwrap();
    let duplicate = cached.add_note(AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: saved.anchor.clone(),
        content: "must not overwrite".to_string(),
        tags: None,
    });
    assert!(matches!(
        duplicate,
        Err(FrilVaultError::DuplicateNoteAnchor(_))
    ));
    cached
        .add_note(AddNoteRequest {
            source_file: "src/main.rs".into(),
            anchor: NoteAnchor::Line(LineAnchor { line: 2, column: 1 }),
            content: "another anchor".to_string(),
            tags: None,
        })
        .unwrap();
    let mut reopened = create_test_note_service(workspace.root());
    let persisted = reopened.list_notes("src/main.rs").unwrap();
    assert_eq!(persisted.len(), 2);
    assert!(persisted.iter().any(|view| view.note == saved));
}
