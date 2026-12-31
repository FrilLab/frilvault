# FrilVault Architecture

## Overview

FrilVault is organized around a shared Rust core and thin integration surfaces.

```text
.
├── AGENTS.md
├── apps/
│   ├── frilvault-cli
│   └── vscode-extension
├── crates/
│   └── frilvault-core
└── docs/
```

- `crates/frilvault-core`: note model, repositories, services, runtime helpers
- `apps/frilvault-cli`: `flvt` command-line interface
- `apps/vscode-extension`: current editor integration
- `docs/`: architecture, workflow, testing, and release guidance

The current repository does not contain a desktop application source tree yet. Release and workflow documents may still refer to future desktop release work, but the active code surfaces in this checkout are the Rust core, CLI, and VS Code extension.

## Core Principles

- FrilVault is local-first. Notes and metadata stay inside the selected vault.
- FrilVault does not modify source files.
- Business logic should live in `frilvault-core`.
- Editor and CLI layers should stay thin.

## Storage Model

```text
<vault-root>/
├── notes/
├── env/
│   ├── manifest.toml
│   ├── recipients.toml
│   └── profiles/
│       └── <profile>.age
├── index/
└── workspace.json
```

- `.vault/notes`: persisted note files
- `.vault/env/manifest.toml`: environment profile schema and display metadata
- `.vault/env/recipients.toml`: environment profile recipient IDs and public age keys
- `.vault/env/profiles/<profile>.age`: versioned UTF-8 profile payload encrypted with age
- `.vault/index`: workspace index data
- `.vault/workspace.json`: workspace-level metadata

`frilvault-core` owns the encrypted profile storage boundary. Profile names are
validated as portable single path components, including Windows-invalid
characters, trailing spaces/dots, and reserved device names. Profile writes
create only ciphertext in a same-directory temporary file before atomically
replacing the target. The version-1 payload is JSON with `version` and a
key/value `values` map; unknown versions are rejected. Private identity
material is supplied by callers and is never persisted by the core profile
store. The core also validates the versioned manifest, portable environment
variable names, non-secret defaults, required profile values, and undeclared
profile keys before a caller can build a child environment. The CLI owns
identity-store selection and the direct child-process boundary.

The core also owns the age identity and recipient domain boundary. Identity
storage is injected through `EnvIdentityStore`; the CLI prefers the platform
credential store and supplies an explicit file adapter only when that store is
unavailable and its permissions can be enforced. Unix fallback files are
owner-only; Windows fallback is rejected when an owner-only ACL cannot be
verified. Private identities never cross into the selected vault.
`recipients.toml` contains only a version and deterministic, ID-sorted public
recipient records. Shared-mode profile writes reject an empty recipient set
before any ciphertext replacement.

Profile rotation is also owned by `frilvault-core`: it decrypts the existing
ciphertext with the caller-provided identity, encrypts the in-memory payload
for the current recipient registry, and atomically replaces the ciphertext
only after all validation and encryption steps succeed. The CLI owns
confirmation, identity-store selection, and redacted diagnostics. Rotation
does not revoke or reissue the external credential represented by a profile.

The core's `EnvReadiness::inspect` combines these validation boundaries into a
value-free readiness report. It can structurally inspect all profile
ciphertext files, and only decrypts profiles in memory when an identity is
available. The CLI supplies the identity-store result and formats the report;
`flvt doctor` adds this Env summary only for configured `.vault/env`
directories, so legacy workspaces without Env data retain their existing
note/workspace health behavior.

The CLI owns the user-facing profile workflow. `flvt env init` creates the
versioned manifest and profile directory without replacing existing metadata;
`env set`, `env list`, and `env validate` keep values in memory while using the
core encrypted profile store. `env import` uses the maintained `dotenvy` parser
for the supported dotenv subset, rejects duplicate keys and expansion syntax,
and writes only age ciphertext. Existing profiles require an explicit replace
flag and confirmation before import can replace them.

### Vault modes

`frilvault-core` owns the `VaultMode` policy used by workspace initialization:

- `Local` is the default policy for a new workspace. In a Git checkout,
  `flvt init` stores it under the checkout-specific Git metadata directory at
  `frilvault/vaults/<workspace-key>`. The checkout root uses `root`; other
  workspace-relative paths map to a collision-free encoded single path
  component. Linked worktrees therefore keep separate Local data, and
  separate workspaces in one checkout have separate paths. Non-Git projects
  retain the project-root `.vault/` fallback.
- `Shared` is opt-in for a new workspace. `flvt init --shared` stores it in the
  project-root `.vault/` so users can track it with Git.

Local/Shared is the storage policy; `--vault PATH` selects a location and does
not choose a mode. Neither new Git Local nor Shared initialization modifies
`.gitignore`. Existing project-root `.vault/` data and its metadata take
precedence and remain in place without migration. Existing Local `.vault/`
initialization retains the repository-local `.git/info/exclude` behavior. If
an existing project vault and checkout-local vault coexist, Core returns an
ambiguity error and asks the user to select a path rather than merging data.

The selected mode is serialized as the top-level `mode` field in
`<vault-root>/workspace.json`, using the lowercase values `"local"` and `"shared"`.
`WorkspaceMetadata` defaults a missing field to Local so legacy workspace
metadata remains readable. Re-initializing an existing workspace loads and
preserves its metadata, including its current mode; initialization does not
provide a mode-switch or migration operation.

The CLI presents this core policy in its text output (`Mode: local` or
`Mode: shared`) and `flvt status` reports the persisted mode alongside the
current Git tracking state. Opening a workspace, reading it, activating the
VS Code extension, and refreshing its views do not create a Vault. VS Code
initialization delegates to the same CLI/Core path selection.

### Following code changes

Notes store where they were written; Core works out where that code is now each
time notes are read, and never rewrites stored anchors to do so.

- Line notes store `anchor_context`: 32-bit fingerprints of the anchored line and
  its nearest non-blank neighbours. Source text is not stored, so a Shared Vault
  does not gain a copy of annotated code. Notes without a context keep their
  stored line. In a `NoteView`, `note.anchor.line` is the current line.
- Symbol notes try the stored signature, then the part of it that names the
  symbol, then common declaration keywords.
- For unsaved editor buffers, the extension passes the text to `flvt list
  --source-stdin` and the anchored lines to `flvt add --line-text`.

When a source file disappears, sync moves its notes only if exactly one file is
the best match and its content does not contradict the notes. Other candidates
are left to `flvt repair --interactive`. Dependency, build, and tool directories
are never candidates.

## Runtime Shape

`VaultContext` is the current runtime container inside `frilvault-core`.

It currently owns:

- `NoteRepository`
- `WorkspaceIndexRepository`
- `NoteCache`

Its job is to centralize cache-aware note loading, index rebuild helpers, and workspace scans.

## Current Boundaries

### `frilvault-core`

The core crate owns:

- note CRUD
- note attachments
- note search
- note query and explorer DTOs
- note URI parsing and resolution
- symbol resolution helpers
- workspace stats and health
- workspace sync and gitignore helpers
- repair suggestions and repair application
- `.vault` persistence

### `frilvault-cli`

The CLI is the primary executable surface today.

- parses commands
- opens the workspace
- calls the `FrilVault` facade
- prints human or JSON output

### `apps/vscode-extension`

The VS Code extension is the current editor-facing integration.

Current feature scope:

- add note
- workspace Notes overview with a conditional active-file section
- built-in Explorer note count decorations
- gutter decorations
- gutter actions
- note edit and delete
- inline note editor
- expandable CodeLens note viewer above line and resolved symbol anchors
- CodeLens note creation and edit actions
- search
- note URI handling
- workspace stats
- workspace health
- repair apply
- workspace rename and watcher hooks
- workspace enable/disable state
- gitignore prompt on first persisted note flow

The note viewer uses `vscode.languages.registerCodeLensProvider` for compact
`+`, disclosure, tag, and delete controls. Its expanded preview is a
line-decoration suffix containing only the first non-empty logical line from
each note at the anchor; it does not turn the full Markdown body into stacked
CodeLens rows. Full Markdown is provided by the Hover provider on the anchored
line or resolved Symbol declaration. VS Code does not expose a supported
extension-owned multiline block widget in a normal text editor. Source
documents remain read-only from the viewer's perspective.

The Notes provider keeps the workspace explorer snapshot visible when the
active editor changes. It adds an `Active file` section only when that file has
notes. Presentation redraws do not invalidate the snapshot. Workspace and
Vault identity scope each snapshot and refresh request; stale context results
are discarded, real invalidations during a read are retained for a follow-up,
and unchanged results do not trigger another tree update. The filesystem
watcher serializes sync work for the selected context and refreshes views only
when synchronization reports note or repair changes.

Its active backend is currently CLI-backed:

- add note
- notes panel
- gutter decorations
- inline editor mutations
- search
- stats
- health
- repair
- URI resolution
- workspace sync and rename-related flows

The `frilvault.addNote` command and the create-here flow both currently route through the inline editor path.

## Known Architectural Reality

The runtime boundary exists, but the project is still consolidating around shared core behavior.

- `NoteService` uses `VaultContext` for cache-aware file note loading
- note mutations still write through repositories stored inside the context
- note search still scans persisted note files directly
- `WorkspaceService` still keeps its own `WorkspaceIndexRepository` field
- the extension now centralizes current-file note state through a shared store, but its active behavior still shells out through the CLI boundary

That is acceptable for the current MVP, but it means the runtime layer is only partially unified.

## Current Risks

The following limitations remain important to release readiness:

- the extension targets one workspace root at a time
- extension integration tests require a working VS Code Electron test host
- the CLI boundary and UI caches must be invalidated together after note mutations
