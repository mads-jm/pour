# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

**Pour** is a terminal-native (TUI) capture tool written in Rust that logs structured data into an Obsidian vault. It acts as a headless data-entry client driven entirely by a TOML config file (`~/.pour/config.toml`). All runtime state lives under `~/.pour/` (override with `POUR_HOME` env var). Users run `pour` for a dashboard or `pour <module>` (e.g., `pour me`, `pour coffee`) for fast direct entry. `pour init` writes a starter config, `pour serve` runs the LAN server behind the mobile PWA (`web/`, embedded in the binary), and `pour shelf [<template>]` opens the shelf screen, where an archive-enabled template's options are archived and restocked and their logs read. `pour <module> <field> [value]` writes one field of an `update` module without opening the TUI. `pour --help` (`-h`) and `pour --version` (`-V`) print the usage text and the version without reading the config, and any other first argument starting with `-` exits 1. `USAGE` in `src/main.rs` is the one list of these forms and their flags.

## Build & Development Commands

```bash
cargo build              # compile
cargo run                # run dashboard
cargo run -- coffee      # run a specific module
cargo test               # run all tests
cargo test <test_name>   # run a single test
cargo clippy             # lint
cargo fmt                # format
cargo fmt -- --check     # check formatting without modifying
```

## Architecture

### Hybrid Transport Layer

Pour writes to Obsidian via two paths, falling back automatically:

1. **API** — HTTPS requests via `reqwest` to Obsidian Local REST API (`https://127.0.0.1:27124`) with Bearer token auth (accepts self-signed certs)
2. **File System** — Direct `std::fs` writes to the vault path if the API is unavailable

`Transport::connect` picks one backend at startup and again on a transport refresh or a vault-settings save; it does not re-choose per write. A module with its own `base_path` root always writes over the filesystem (`Transport::for_module`), since the API can only reach the vault it serves. Moving a note (archive and restock) is a rename on disk under either backend, because the Local REST API has no move endpoint. Over the API, Pour first checks that the note on disk matches what Obsidian returns, and refuses the move if it doesn't.

### Dynamic Data Fetching (3-tier fallback)

For populating dropdowns (e.g., bean list): directory listing over the active transport (API if connected, otherwise a disk scan) -> `~/.pour/cache/state.json` cache -> freetext input. The fetch is awaited inline before the form opens (ADR-003); there is no background refresh. A field in shelf order then reads each listed note's frontmatter to sort, up to 500 notes, but only when the listing answered; the cache and empty tiers send no reads. A field in recent order sorts by `~/.pour/cache/recent_options.json` on any tier, with no vault read. Every other field keeps the listing order (option-archive spec §8.2).

### File Write Modes

- **Append** (`pour me`): Inserts under a heading in an existing daily note. Both transports splice in place (API: GET, splice, PUT; filesystem: read, splice, atomic replace). If the note or heading is missing, the write fails; there is no standalone-note fallback.
- **Create** (`pour coffee`): Generates a new file with YAML frontmatter. It never replaces what is already at its path, on either transport: the write fails with `transport::NoteExists`, which `pour serve` answers with `409 note_exists`. Over the filesystem, Pour writes the note to a temp file and renames it into place.
- **Update** (`pour habit`): Rewrites named frontmatter keys on a note that already exists (API `PATCH` with `Target-Type: frontmatter`, or a guarded single-line filesystem edit: stat before read, never re-emit YAML, atomic replace). Never creates the note. One-shot form skips the TUI: `pour <module> <field> [value]`.

Which mode a signal belongs in is a design rule, not a preference. See `pour - docs/01 concepts/Pour-Types.md`.

### Field-to-Output Mapping

Fields go to YAML frontmatter by default (`text`, `number`, `static_select`, `dynamic_select`, and `composite_array`, which also renders a Markdown table in the body). `textarea` fields go to the Markdown body. `toggle` and `counter` default to frontmatter and are valid in any mode, but are built for `update` mode, which rejects body-target fields. Each field can override via `target = "frontmatter"` or `target = "body"`. See `pour - docs/02 references/field-types.md` for the full field type reference.

### Config-Driven Design

The app has no hardcoded knowledge of specific modules. All modules, fields, paths, and templates are defined in the user's `config.toml`. See `pour - docs/08 specs/pour-design-spec.md` for the design spec.

## Tech Stack

- **Rust 2024 Edition**
- `ratatui` + `crossterm` (TUI)
- `serde` + `toml` + `toml_edit` + `serde_json` (serialization)
- `reqwest` + `tokio` (async HTTP)
- `axum` + `rust-embed` (`pour serve` HTTP server and the embedded PWA)
- `chrono` (timestamps/date formatting in file paths)
- `cpal` (audio output for the opt-in completion sound; links ALSA/libasound on Linux)

## Testing

- Tests live in dedicated files under `tests/` mirroring `src/` structure — NOT inline `#[cfg(test)]` blocks
- Example: `src/config.rs` tests are in `tests/config.rs`
- `tempfile` is available as a dev-dependency for filesystem tests
- Use `POUR_CONFIG` env var to point tests at temporary config files
- Use `POUR_HOME` env var to override the `~/.pour/` state directory in tests or alternate environments. `paths::pour_home()` panics under `cargo test` when `POUR_HOME` is unset (the `test-guard` feature, enabled only by the crate's dev-dependency on itself), so tests that touch state must bind a `StateHome` from `tests/common/mod.rs`

## Documentation

Project documentation lives in `pour - docs/`, an Obsidian vault. **After any task that changes behavior, config schema, or architecture, update the affected docs before considering the task complete.** This includes:

- `pour - docs/08 specs/pour-design-spec.md` — Design spec. Aspirational; annotate deviations inline with `*[Deviation: ...]*` rather than rewriting the vision.
- `pour - docs/04 architecture/System-Architecture-Overview.md` — Subsystem map. Keep in sync with `src/` structure.
- `pour - docs/02 references/field-types.md` — Field types, config keys, validation rules, output targets. Update when adding or changing field types or config schema.
- `pour - docs/09 milestones/v0.2.0-Foundation.md` — Foundation retrospective (capture loop shipped in v0.2.x). Update known limitations as they are resolved.
- `pour - docs/09 milestones/v1.0.0-Release.md` — Aspirational freeze criteria. Update gates as they close.
- Each folder's index note (`08 specs/SPECS.md`, `04 architecture/ARCHITECTURE.md`, `02 references/REFERENCES.md` and so on). Link new docs there. `pour - docs/00 index/` holds the backlog board and the Obsidian `.base` views most of those notes embed. Each lists every note in one folder (`file.inFolder`), so a new note shows up there without an edit.
- `README.md` — Config examples and tech stack. Keep in sync with actual schema and dependencies.
- Sprint reports (consolidated into `pour - docs/06 reports/v0.1.0-report.md`) are **frozen historical records** — do not update them.

Library-specific API references are in `pour - docs/02 references/`.
