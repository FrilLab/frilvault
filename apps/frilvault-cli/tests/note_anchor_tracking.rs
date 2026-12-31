//! Notes must stay attached to the code they were written on.

use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

use serde_json::Value;

struct Workspace(std::path::PathBuf);

impl Workspace {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("frilvault-anchor-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let workspace = Self(root);
        workspace.run(&["init"], None);
        workspace
    }

    fn write(&self, file: &str, content: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn try_run(&self, args: &[&str], stdin: Option<&str>) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_flvt"))
            .current_dir(&self.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        input
            .write_all(stdin.unwrap_or_default().as_bytes())
            .unwrap();
        drop(input);
        child.wait_with_output().unwrap()
    }

    fn run(&self, args: &[&str], stdin: Option<&str>) -> Vec<u8> {
        let output = self.try_run(args, stdin);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn add(&self, file: &str, line: &str) {
        self.run(
            &["add", "--file", file, "--line", line, "--content", "note"],
            None,
        );
    }

    /// Current lines of the notes in `file`.
    fn lines(&self, file: &str) -> Vec<u64> {
        lines(&self.run(&["list", "--file", file, "--format", "json"], None))
    }

    fn sync(&self) -> u64 {
        let output = self.run(&["sync", "--format", "json"], None);
        let result: Value = serde_json::from_slice(&output).unwrap();
        result["repairs_applied"].as_u64().unwrap()
    }

    fn remove(&self, file: &str) {
        fs::remove_file(self.0.join(file)).unwrap();
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn lines(output: &[u8]) -> Vec<u64> {
    let notes: Value = serde_json::from_slice(output).unwrap();
    notes
        .as_array()
        .unwrap()
        .iter()
        .map(|view| view["note"]["anchor"]["line"].as_u64().unwrap())
        .collect()
}

fn vault_text(directory: &Path) -> String {
    fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| {
            if path.is_dir() {
                vault_text(&path)
            } else {
                fs::read_to_string(path).unwrap_or_default()
            }
        })
        .collect()
}

#[test]
fn line_note_follows_code_after_lines_are_inserted_above() {
    let workspace = Workspace::new();
    workspace.write("a.ts", "one\ntwo\ntarget\nfour\n");
    workspace.add("a.ts", "3");

    workspace.write("a.ts", "new\nnew\none\ntwo\ntarget\nfour\n");

    assert_eq!(workspace.lines("a.ts"), [5]);
}

#[test]
fn duplicate_check_uses_the_current_line() {
    let workspace = Workspace::new();
    workspace.write("a.ts", "one\ntwo\ntarget\nfour\n");
    workspace.add("a.ts", "3");
    workspace.write("a.ts", "new\nnew\none\ntwo\ntarget\nfour\n");

    let duplicate = ["add", "--file", "a.ts", "--line", "5", "--content", "x"];
    assert!(!workspace.try_run(&duplicate, None).status.success());

    // Line 3 now holds different code, so it can take its own note.
    workspace.add("a.ts", "3");
    assert_eq!(workspace.lines("a.ts"), [5, 3]);
}

#[test]
fn unsaved_buffer_supplies_context_and_positions() {
    let workspace = Workspace::new();
    workspace.write("a.ts", "one\ntwo\n- target\nfour\n");
    let buffer = "new\none\ntwo\n- target\nfour\n";

    workspace.run(
        &[
            "add",
            "--file",
            "a.ts",
            "--line",
            "4",
            "--line-text",
            "- target",
            "--line-before",
            "two",
            "--line-after",
            "four",
            "--content",
            "note",
        ],
        None,
    );

    let list = [
        "list",
        "--file",
        "a.ts",
        "--source-stdin",
        "--format",
        "json",
    ];
    assert_eq!(lines(&workspace.run(&list, Some(buffer))), [4]);
    assert_eq!(workspace.lines("a.ts"), [3]);
}

#[test]
fn vault_does_not_store_source_text() {
    let workspace = Workspace::new();
    workspace.write("app.env", "A=1\nTOKEN=super-secret-value\nB=2\n");
    workspace.add("app.env", "2");

    let stored = vault_text(&workspace.0.join(".vault"));

    assert!(stored.contains("anchor_context"));
    assert!(!stored.contains("super-secret-value"));
}

#[test]
fn deleting_a_file_does_not_move_its_notes_to_a_namesake() {
    let workspace = Workspace::new();
    workspace.write("src/a/index.ts", "export const a = 1;\n");
    workspace.write("src/b/index.ts", "export const b = 1;\n");
    workspace.write("node_modules/x/index.ts", "export const a = 1;\n");
    workspace.add("src/a/index.ts", "1");

    workspace.remove("src/a/index.ts");
    assert_eq!(workspace.sync(), 0);

    // For example after switching to a branch without the file and back.
    workspace.write("src/a/index.ts", "export const a = 1;\n");
    assert_eq!(workspace.lines("src/a/index.ts"), [1]);
}

#[test]
fn ambiguous_copies_are_not_repaired_automatically() {
    let workspace = Workspace::new();
    for file in ["src/a/index.ts", "src/b/index.ts", "src/c/index.ts"] {
        workspace.write(file, "export const shared = 1;\n");
    }
    workspace.add("src/a/index.ts", "1");
    workspace.remove("src/a/index.ts");

    assert_eq!(workspace.sync(), 0);
    let suggestions = workspace.run(&["repair", "--format", "json"], None);
    let suggestions: Value = serde_json::from_slice(&suggestions).unwrap();
    assert_eq!(
        suggestions[0]["candidates"],
        serde_json::json!(["src/b/index.ts", "src/c/index.ts"])
    );
}

#[test]
fn line_notes_follow_a_renamed_file() {
    let workspace = Workspace::new();
    let source = "import x\nconst value = compute();\nexport default value;\n";
    workspace.write("src/old.ts", source);
    workspace.write("src/other.ts", "import x\n");
    workspace.add("src/old.ts", "2");

    workspace.remove("src/old.ts");
    workspace.write("src/renamed.ts", source);

    assert_eq!(workspace.sync(), 1);
    assert_eq!(workspace.lines("src/renamed.ts"), [2]);
}
