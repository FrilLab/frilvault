use crate::{
    AddNoteRequest,
    note::{LineAnchor, Note, NoteAnchor},
    workspace::WorkspaceMetadata,
};

#[test]
fn create_note_from_input() {
    let input = AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: NoteAnchor::Line(LineAnchor {
            line: 10,
            column: 5,
        }),
        content: "test note".to_string(),
        tags: None,
    };

    let note = Note::new(input);

    assert_eq!(note.content, "test note");

    match note.anchor {
        NoteAnchor::Line(anchor) => {
            assert_eq!(anchor.line, 10);
            assert_eq!(anchor.column, 5);
        }
        _ => panic!("expected line anchor"),
    }
}

#[test]
fn create_note_generates_uuid() {
    let input = AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
        content: "uuid test".to_string(),
        tags: None,
    };

    let note = Note::new(input);

    assert_ne!(note.id.to_string(), "");
}

#[test]
fn create_note_stores_tags() {
    let input = AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
        content: "tagged note".to_string(),
        tags: Some(vec!["bug".to_string(), "architecture".to_string()]),
    };

    let note = Note::new(input);

    assert_eq!(
        note.tags,
        vec!["bug".to_string(), "architecture".to_string()]
    );
}

// Regression: saving must not rewrite timestamps already stored in a vault.
// 회귀 검증: 저장할 때 vault에 이미 있는 타임스탬프 표기를 바꾸면 안 됩니다.
#[test]
fn stored_timestamps_keep_their_text() {
    let note = Note::new(AddNoteRequest {
        source_file: "src/main.rs".into(),
        anchor: NoteAnchor::Line(LineAnchor { line: 1, column: 1 }),
        content: "note".to_string(),
        tags: None,
    });
    let mut note = serde_json::to_value(note).unwrap();
    let mut metadata = serde_json::to_value(WorkspaceMetadata::default()).unwrap();

    for stored in [
        "2026-08-28T13:24:46Z",
        "2026-08-28T13:24:46.120Z",
        "2026-08-28T13:24:46.123450Z",
        "2026-08-28T13:24:46.123456700Z",
    ] {
        for field in ["created_at", "updated_at"] {
            note[field] = stored.into();
            metadata[field] = stored.into();
        }

        let loaded: Note = serde_json::from_value(note.clone()).unwrap();
        assert_eq!(serde_json::to_value(loaded).unwrap(), note);

        let loaded: WorkspaceMetadata = serde_json::from_value(metadata.clone()).unwrap();
        assert_eq!(serde_json::to_value(loaded).unwrap(), metadata);
    }
}
