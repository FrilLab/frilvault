# Changelog

All notable changes to the FrilVault VS Code extension are documented here.

## Unreleased

### Added

### Changed

- Line notes now follow their code when lines are added, removed, or edited around them. Notes created by earlier versions keep their stored line number

### Fixed

- Symbol notes no longer disappear when a declaration's parameters or modifiers change, and no longer attach to a longer name such as `process_all` for `process`
- Deleting a file or switching branches no longer moves its notes to an unrelated file with the same name, including files in `node_modules`
- Notes on symbols with doc comments, attributes, or decorators now attach to the declaration
- Note positions in files with unsaved changes

## 0.0.4 - 2026-10-14

### Added

- Encrypted environment profiles with safe `.env` import, readiness checks, and run-with-profile support
- Tag Explorer with tag suggestions, colors, statistics, multi-tag filtering, and management commands
- Expandable CodeLens note viewer with anchored note actions
- Unified Add / Edit Note action with a remappable source-editor shortcut, explicit Line/Symbol choice, preserved legacy duplicates, and captured workspace/Vault save targets
- Native `Search Notes` Quick Pick with live text, tag, file, and symbol filters
- Configuration settings `frilvault.noteViewer.enabled` and `frilvault.noteViewer.defaultState`
- Opt-in metadata-only refresh diagnostics through `frilvault.refreshDiagnostics.enabled`
- Compact, accessible FrilVault note result metadata and temporary anchor highlighting

### Changed

- Added Local and Shared vault modes, external vault paths, and Git metadata storage for new Local vaults
- Initialization no longer generates `.vault/AGENTS.md`; existing user-owned files are preserved
- Notes and Tags views now retain their current workspace context and coalesce background refreshes
- Editor drafts are stored in workspace state so they can be recovered after a webview closes; stale recovery drafts are shown as conflicts

### Removed

- Legacy after-line inline note preview decorations and obsolete `frilvault.inlineNotes.*` / `frilvault.inlineLineNotes.*` settings
- Decoration-based multiline viewer rendering, which could not provide a supported block layout or click target

### Fixed

- Repeated Notes and Tags refreshes and stale workspace note results
- Note saves that could appear to fail when editor context changed during a save

## 0.0.3 - 2026-07-27

### Added

- Note count badges for files and aggregated folders in the built-in Explorer
- A workspace note overview in `FrilVault Notes` when no editor file is active
- Folder and file note counts with direct file navigation from the notes view

### Changed

- Prefer line anchors when adding a note from a blank cursor line
- Use shorter command labels while keeping the `FrilVault Notes` view name explicit
- Label editor CodeLens actions as `Note Add` and `Note Edit`

### Fixed

- Workspace notes remaining stuck at `Loading workspace notes...`
- Missing `frilvault.notesPanel.openNote` command contribution
- Workspace note discovery now uses the vault explorer result instead of stale UI index state

## 0.0.2 - 2026-07-24

### Added

- Platform-specific VSIX packages for `darwin-arm64`, `darwin-x64`, `linux-x64`, and `win32-x64`
- GitHub Release assets for manual VSIX installation

### Changed

- Bundle the `flvt` CLI into each platform-specific VSIX package
- Prefer the bundled CLI by default with a custom `frilvault.cliPath` override
- Publish GitHub Release assets and Marketplace packages through separate workflows

### Fixed

- Note creation on fresh installs that did not already have `flvt` on the system path
- Generic CLI startup failures now surface actionable runtime errors and output-channel diagnostics

## 0.0.1 - 2026-07-23

### Added

- Initial VS Code Marketplace release
- Line-anchored and symbol-anchored notes
- Inline note creation and editing
- Current-file notes view
- Workspace note search
- Gutter actions for viewing, editing, deleting, and copying note links
- Local JSON-based persistence through the FrilVault CLI

### Fixed

- Auto-save race conditions during active typing
- Save serialization for overlapping inline editor writes
- IME-aware auto-save behavior for in-progress composition
- Stale save completion handling for newer drafts

### Known limitations

- Targets one workspace root at a time in multi-root workspaces
- Early preview release
