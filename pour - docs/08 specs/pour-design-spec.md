---
tags:
  - architecture
  - design
  - spec
aliases:
  - design spec
  - pour spec
date created: Tuesday, March 31st 2026, 12:14:29 am
date modified: Friday, December 11th 2026
---

# Project Pour — Design Specification (V0.2)

## __1. Product Overview__

__Pour__ is a blazing-fast, terminal-native (TUI) capture tool designed to eliminate the friction of logging structured data into Obsidian. Built in Rust (using [[ratatui]]), it acts as a headless data-entry client, allowing users to rapidly "pour" thoughts and coffee logs directly into their vault without breaking their CLI workflow.

__Core Philosophy:__

- __Offline-First Resilience:__ Works with the Obsidian Local REST API, but falls back seamlessly to direct file-system operations if the vault is closed.
- __Snappy & Rhythmic:__ Designed around the `pour` command. Fast muscle memory.
- __Data Integrity:__ Generates strict YAML frontmatter and standard Markdown to ensure 100% compatibility with Obsidian Properties (Bases) and Dataview.

## __2. User Experience & Command Routing__

The application has two primary execution paths:

### __2.1 The Dashboard (`pour`)__

Running the base command opens the main interactive hub.

- __Header:__ Displays vault connection status (🟢 API Connected | 🟡 Direct File Mode).
- __Body:__ Shows a summary of today's stats (e.g., "Poured today: 2 Coffees, 1 Journal"). *[Deviation: the dashboard reads ambient stats from capture history instead of a sentence like this one. A stats row shows the last pour, today and week counts, and a streak. Each module row carries its own count for today, and recent captures and gap indicators sit below the list. See `src/tui/dashboard.rs`.]*
- __Menu:__ Navigable list to launch specific modules (`me`, `coffee`).

### __2.2 The Fast Path (`pour <module>`)__

Bypasses the dashboard and launches directly into a specific data-entry view.

- `pour me` — Opens the journal appending view.
- `pour coffee` — Opens the coffee logging form.

*[Deviation: not in the original vision. A first argument starting with `-` is a flag, not a module. `pour --version` (`-V`) prints `pour <version>`, and `pour --help` (`-h`) prints the usage text, both without loading the config or touching `~/.pour/`. Any other `-` first argument exits 1 before the config loads, so a module whose key starts with `-` opens only from the dashboard. Arguments after a module name are never treated as flags, so `pour habit water -8` still subtracts 8. The usage text is the `USAGE` constant in `src/main.rs` (#70).]*

*[Deviation: not in the original vision. `pour shelf [<template>]` is a subcommand, not a module: it opens the shelf screen, where an archive-enabled template's options are archived and restocked and their logs read ([[pour-option-archive]] §8.3). A module keyed `shelf` opens only from the dashboard, where `a` opens the same screen.]*

*[Deviation: not in the original vision. The shelf screen also checks each note against its folder and its log. A note whose `status` key doesn't match its folder, an archived note whose last bag is still open, an on-shelf note with no open bag, the same name in both folders, an unreadable log and a few date mismatches get a `!` and a line naming the problem. Where a fix exists, `f` runs it: close the last row, set the status key, or finish a move that failed. Each fix reads the note again first and writes nothing if it changed since the shelf opened ([[pour-option-archive]] §8.3, step 8b).]*

*[Deviation: not in the original vision. The capture form shows a read-only priors panel to its right, one column per similar earlier capture from the same module, each row on the same line as its form field. A narrower terminal drops columns, and below 74 columns the panel shrinks to a one-line hint. It resolves when the form opens and again when a match or `show_when` gate field changes, never on submit. Ctrl+R collapses it. A `create` or `update` module with no `[modules.<name>.priors]` block gets a zero-config panel when it has a frontmatter field to show; an `append` module gets a panel only with the block. TUI only. See [[pour-review-priors]].]*

### __2.3 Post-Execution Summary__

Upon submitting a form, the app does *not* immediately exit. It transitions to a __Summary View__ displaying:

- A success message with the destination file path.
- Options: `[Enter]` Main Menu, `[A]` Pour Another → .., `[Q]` Quit, `[O]` Open file in `$EDITOR`. *[Deviation: `[O]` opens the written note in Obsidian through an `obsidian://` URI (the `open` crate), not in `$EDITOR`.]*

*[Deviation: not in the original vision. An opt-in tone (`[sound] on_save = true`) plays when the summary shows a success. It is off by default, silent on failure, and TUI-only. See `src/sound.rs` and the Summary section of [[Design-Language]].]*

## __3. Architecture & Data Layer__

### __3.1 Hybrid Transport Layer__

Pour uses a dual-pronged approach to writing data:

1. __Primary (API):__ Attempts a fast local HTTPS request via [[reqwest]] to the [[obsidian-local-rest-api|Obsidian Local REST API]] (`https://127.0.0.1:27124`, accepts self-signed certs). *[Deviation: originally spec'd as HTTP; implementation uses HTTPS with `danger_accept_invalid_certs`.]*
2. __Fallback (File System):__ If the connection is refused, it gracefully falls back to `std::fs` to write directly to the absolute vault path defined in the configuration.

*[Deviation: the root is no longer one path. `[vault.platform]` overrides `base_path` per OS. A module can set its own `base_path` (plus `[modules.<name>.platform]`) to write outside the vault, and such a module always writes over the filesystem, because the API only reaches the vault it serves. See [[pour-roots-and-hooks]].]*

__API Authentication:__ The REST API plugin requires a Bearer token. Pour resolves the key in this order (first found wins):

1. `POUR_API_KEY` environment variable.
2. `api_key` key in `~/.pour/secrets.toml` (preferred — keep out of version control).
3. `api_key` field under `[vault]` in `config.toml` (legacy fallback; auto-migrated to `secrets.toml` on first load).

### __3.2 Dynamic Data Fetching & Caching__

3-tier fallback with async background refresh. *[Deviation: there is no background refresh. The form waits for `fetch_options`, which tries the transport first and reads the cache only when the listing errors; an empty listing is an answer (#40). See ADR-003.]* *[Deviation: the options aren't always in listing order. A select can set `order`. On a `dynamic_select` whose `create_template` has an archive table the default is `"shelf"`, which, when the listing answered, reads each listed note's dates as the form opens and lists the oldest first with an age hint. `"recent"` puts the options the field last picked first, from `~/.pour/cache/recent_options.json`, on a `static_select` or a `dynamic_select`. `"listing"` keeps the folder's order, or the config's on a `static_select` ([[pour-option-archive]] §8.2).]* The three data source tiers are: (1) transport layer (API or FS scan), (2) JSON cache (`~/.pour/cache/state.json`), (3) empty vector — which causes the field to accept freetext. Freetext is a UI mode, not a data source, which is why the count is three rather than four. See also [[The-3-Tier-Data-Fallback]].

#### Inline Creation (`allow_create`)

When `allow_create = true` on a `dynamic_select` field, the dropdown enters search mode as the user types — filtering options by case-insensitive substring match and showing a "Create new" affordance for unmatched text. Submitting a novel value auto-creates a bare note at `{source}/{sanitized_value}.md` (via the transport layer) before the module output is written. The new entry is appended to the in-memory cache immediately. *[Deviation: the original spec described dynamic_select as a closed list only; inline creation was added post-spec.]*

#### Template-Driven Creation (`create_template` + `post_create_command`)

When a `dynamic_select` field has `create_template` referencing a `[templates.<name>]` section, novel values trigger a __sub-form overlay__ instead of bare stub creation. The overlay prompts the user for template-defined fields (text, number, static_select), then writes a note with full YAML frontmatter. *[Deviation: not in original spec. Added to support richer inline-created notes without leaving the TUI.]*

An optional `post_create_command` fires an Obsidian plugin command (e.g. `templater:run`) via the REST API's `/commands/` endpoint after note creation. This bridges Pour's structured data capture with Obsidian's plugin ecosystem — Pour handles frontmatter, the plugin handles body/presentation. The command is best-effort: silently skipped on filesystem transport. *[Deviation: command execution via REST API was not in original spec.]*

*[Deviation: neither a bare stub nor a templated note replaces a note already at its path. Since v1.2.0 Pour reads the path first on both transports, because an API create is a PUT that would overwrite. A bare stub that finds a note writes nothing, and the capture saves with a warning (#65). A templated note that finds one keeps the TUI sub-form open with an error, and on `pour serve` the capture saves with a warning (#34).]*

*[Deviation: options are never deleted. A template with a `[templates.<name>.archive]` table gives every note it creates a log of bags, and an option that runs out is archived: `Ctrl+D` in the dropdown closes its log row and moves the note into the archive folder beside it, such as `Beans/archive/`. A typed name that matches an archived note is never created again. The TUI offers a restock, which moves the note back and adds a row, or a use once, and `pour serve` links it as a use once with an `option_archived` warning. `Ctrl+E` shows the archived options in the dropdown ([[pour-option-archive]]).]*

### __3.3 Conditional Field Visibility (`show_when`)__

*[Deviation: not in original spec. Added to support method-specific form layouts (e.g., espresso-only fields that are meaningless for pour-over).]*

Any field can declare a `show_when` block that gates its visibility on the value of another field in the same module:

```toml
show_when = { field = "brew_method", equals = "Espresso" }
# or match multiple values:
show_when = { field = "brew_method", one_of = ["Espresso", "Moka"] }
```

The visibility computation lives in `src/visibility.rs` (`is_field_visible`, `visible_field_indices`) — pure functions called on every key event. Hidden fields are excluded from TUI rendering, navigation, validation, and output. Hidden `required` fields do not block submit. Hidden field values are cleared on submit.

Config validation enforces: exactly one of `equals`/`one_of`, no self-reference, no `composite_array` controllers, no circular chains. Forward references are allowed.

v1 limitations: no AND/OR combinators, no negation, case-sensitive matching only, not supported on `composite_array` sub-fields.

### __3.4 Module Presets__

*[Deviation: not in original spec. Added to support fast re-entry for repeated captures with the same base configuration (e.g., same bean, method, and dose across a brew series).]*

Per-module named presets let users save the current form's field values and recall them on future runs. Presets are stored in `~/.pour/presets.json` keyed by module name. The hierarchical drilldown picker on top of this is specified in [[pour-preset-hierarchy]].

__Keybindings:__
- `Ctrl+S` — save current form values as a named preset (name input overlay appears)
- `Ctrl+D` — delete the selected preset (y/n confirmation)
- `Left/Right` on the preset selector row — cycle through `<none>` and saved presets
- `Ctrl+Left/Right` — reorder presets

*[Deviation: delete works only with the preset row focused, with plain `d`. `Ctrl+D` did the same there until v1.3.0, which made `Ctrl+D` archive an option from an open dropdown and do nothing on the preset row. The per-field preset picker of a `composite_array` still deletes the highlighted field preset with `Ctrl+D`. Plain `s` on the preset row or the submit button also opens the save dialog. When the module sets `preset_axes`, Left/Right does not cycle and `p` opens the hierarchical picker instead. Full list in [[keyboard-shortcuts]].]*

A preset selector row appears at the top of every form. Applying a preset is deterministic: fields present in the preset are populated; fields absent from the preset reset to their config defaults.

__`preset_exclude`__ — a boolean field-level config key (`Option<bool>`, default `false`). When `true`, the field is excluded from both preset capture and preset application. Intended for notes, observations, or any value that changes on every entry. `composite_array` fields are implicitly excluded regardless of this flag.

### __3.5 File Write Modes & Field → Output Mapping__

Append vs. create modes, and how fields map to frontmatter/body.

*[Deviation: a third mode, `update`, shipped 2026-08-06 (habit-capture v1). It rewrites the frontmatter keys a module names on a note that already exists and touches nothing else, on both transports. The three modes are now three kinds of pour; [[Pour-Types]] says which kind a signal gets, [[pour-habit-capture]] has the mechanism and its guard rails. Two frontmatter-only field types came with it, `toggle` and `counter`, plus a one-shot argv grammar (`pour <module> <field> [value]`) that skips the TUI for them.]*

*[Deviation: a `create` capture never replaces a note. Since v1.2.0 a capture whose path already holds a note fails and writes nothing on both transports. Through v1.1.0 the API transport replaced the note with a PUT (#66).]*

*[Deviation: v1.1.0 also added per-module output keys. `[modules.<name>.frontmatter]` merges static keys in after the captured fields, `frontmatter_date_format` shapes the auto-injected `date`, and `post_write_shell` runs a shell command after a successful write, with a 30 s timeout. A capture submitted over `pour serve` skips the hook unless `post_write_shell_on_serve = true`. See [[pour-roots-and-hooks]].]*

### __3.6 Mobile Visibility (`mobile_visible`)__

*[Deviation: not in original spec. Added in Step B of the mobile/PWA initiative alongside `/api/v1/config` to support per-module opt-out from the phone interface.]*

An optional boolean key on each module section:

```toml
[modules.secret]
mobile_visible = false   # hides this module from the PWA
```

- __Default:__ `true` — all modules are mobile-visible unless explicitly opted out.
- __Effect:__ When `false`, the module is entirely omitted from the `GET /api/v1/config` response. The PWA cannot see or submit to hidden modules.
- __Persistence:__ Togglable from the module configure screen (Left/Right cycling with `◂ ▸` indicators). Persisted via `update_module_on_disk`.
- __Getter:__ `ModuleConfig::is_mobile_visible()` returns `mobile_visible.unwrap_or(true)` — call sites never need to handle `None` vs `Some(true)` distinctly.

#### Wikilink Output (`wikilink`)

When `wikilink = true` on a `text`, `static_select`, or `dynamic_select` field, the output value is wrapped in Obsidian wikilink syntax (`[[value]]`) before being written to frontmatter. This creates graph edges between the current note and the named note. For comma-separated multi-values, each item is wrapped individually. See [[field-types]] for the full key reference. *[Deviation: wikilink wrapping was not in the original field spec; added alongside [[Inline-Note-Creation|inline creation]].]*

## __4. Configuration, Field Types & Validation__

Full TOML schema, field type reference, and validation rules — see config schema section.

> __FieldType set is frozen at v1.0.0__ — the `FieldType` enum (text, textarea, number, static_select, dynamic_select, composite_array, plus the template-driven variants) is the canonical, closed set for this major version. Adding a new variant requires shotgun surgery across config validation, app state, configure render, form render, form key handling, and output partitioning. The Pragmatic-Programmer-correct fix (a `FieldType` trait with per-variant `render`/`key`/`validate`/`to_yaml`) is deliberately deferred to v2.0.0. Until then, the enum is closed; new field shapes go through `composite_array` columns or `create_template` sub-forms. *[Deviation: original spec assumed extensibility was free.]* *[Deviation: v1.1.0 added two variants anyway, `toggle` and `counter`, for `update` mode. The enum-over-trait choice holds. The set did not stay closed.]*

### __4.1 `config_version`__

An optional top-level string field in `config.toml` that declares the schema version the file was written against.

```toml
config_version = "1.0.0"
```

*[Deviation: this example no longer loads. The schema is at `0.5.0` (`Config::CURRENT_CONFIG_VERSION`), and pour rejects `1.0.0` as newer than the build. The constant read `1.0.0` from The Freeze until v1.1.0, which put it back on its own track. While the major is 0, the minor is the breaking axis: a config with a higher minor than the build (0.6.0 against 0.5.0) fails to load with an "update Pour" error, and an older or equal one always loads. From 1.0.0 on, only a higher major would be refused. The schema stays on 0.x on purpose, since a new `WriteMode` or `FieldType` variant is a parse error on any older binary. Optional keys added since 0.4.0 (`[modules.<name>.priors]`, `[sound] on_save`, `format` on template fields) did not bump it, because an older binary ignores them. `[templates.<name>.archive]` loaded under 0.4.0 too, and moved the schema to 0.5.0 once it began changing what autocreate writes. See `validate_config_version` in `src/config.rs`.]*

- __Format:__ Semver string (e.g. `"1.0.0"`). Non-semver values are rejected at config load.
- __Default:__ When absent, Pour treats the file as `"0.1.0"` — all existing configs without this field continue to work unchanged.
- __Validation:__ Unsupported major versions are rejected with a clear error. All versions with major version `0` or `1` are currently accepted (e.g., `0.1.0`, `0.2.0`, `0.3.0`, `1.0.0`). Existing `0.x.y` configs continue to load on v1.0.0 unchanged. The current version is `1.0.0`.
- __Versioning policy (decoupled from app version):__ `config_version` tracks the __schema__ independently of the app version in `Cargo.toml`. They start aligned at `1.0.0` but drift on purpose:
   - __Patch digit drifts freely.__ A minor schema tweak (e.g. adding an optional default-valued field) bumps `config_version` patch (`1.0.0` → `1.0.1`) without requiring an app version bump, and an app patch release (`1.0.1`) does not imply a schema change.
   - __Minor digit bumps with additive schema changes.__ New top-level keys, new module-level keys, new field types — additive only — bump the schema's minor digit. An app minor release that introduces them moves both numbers; an app patch release that only adds a schema-additive optional field bumps the schema minor without the app minor.
   - __Major digit bumps with breaking schema changes.__ Removing or renaming a key, changing semantics of an existing field, or breaking the parse contract bumps the schema major digit. Such a change should also bump the app major. After v1.0.0 the bar for this is "I am intentionally breaking my own vault." Migrations land in the same release.
- __Purpose:__ Enables forward migration paths as the config schema evolves — Pour can detect the file's declared version and apply any necessary transformations before parsing. *[Deviation: no migration/transformation logic exists yet — version is validated but not used for schema migration.]*

#### Version History

| Version | Changes |
|---------|---------|
| `0.1.0` | Initial schema. |
| `0.2.0` | Added `mobile_token` to `secrets.toml`, `pour serve` command, `/api/health` endpoint (Step A). |
| `0.3.0` | Added `mobile_visible` module-level key. Bumped alongside `/api/v1/config` (Step B). |
| `1.0.0` | *[Deviation: never a real schema. No config declared it, and v1.1.0 reset the constant to `0.4.0`. The row records what the constant read at The Freeze.]* Major-version freeze marker. No on-disk schema additions or removals; existing `0.x.y` configs load unchanged. Foundation work shipped under this version: 18 atomic-write blocks collapsed via `Config::edit`, generic `JsonStore<T>` introduced, three god-modules decomposed, and the Open Bugs list from `[[v1.0.0-pre-release-assessment]]` closed (path traversal, Windows atomicity, char-indexed cursor, strftime injection, expect discipline, surfaced silent persistence failures). See `[[pour-v1-decomposition]]` and `[[ADR-006-V1-Lock-In-Patterns]]`. |
| `0.4.0` | v1.1.0. Module roots and write hooks: module-level `base_path` and `[modules.<name>.platform]`, `[modules.<name>.frontmatter]`, `frontmatter_date_format`, `post_write_shell`, `post_write_shell_on_serve`, and the `{{slug}}` / `{{slug_or_time}}` path tokens. Habit capture in the same release: `mode = "update"`, the `toggle` and `counter` field types, and the counter-only `unit` and `goal` keys. `[vault.platform]` landed shortly before, while configs still declared `0.3.0`. |
| `0.5.0` | Unreleased, aimed at v1.3.0. `[templates.<name>.archive]` starts changing what Pour writes: autocreate through an archive-enabled template seeds the note's log, and a typed value that names an archived note is linked instead of created (see [[pour-option-archive]]). The table itself loaded under `0.4.0`, where it changed nothing. The field `order` key and `archive.order` came in the same version. |

### __4.2 File-Size Budget (CI-enforced)__

Active project policy as of v1.0.0. Enforced by `scripts/check-file-size.sh` in the `file-size` CI job.

| Tier              | Budget (LOC) | Enforced |
|-------------------|--------------|----------|
| Default cap       | 400          | Advisory |
| Render/UI files   | 600          | Advisory |
| Schema/DTO        | 500          | Advisory |
| Hard ceiling      | 800          | __Yes — CI fails__ unless the file carries a `// LINTOK: oversized: <reason>` comment near its top. |

Files annotated as oversized at v1.0.0 (`src/app.rs`, `src/config.rs`, `src/tui/configure/render.rs`, `src/tui/loop_.rs`) are tracked in `pour - docs/08 specs/pour-v1-decomposition.md` Phase 6 as v1.1 candidates. The annotation count is the maintainer-facing health metric. *[Deviation: original design spec did not contemplate a file-size policy; the v0.3 → v1.0 decomposition pass introduced it.]*

## __5. Technical Stack__

- __Language:__ Rust (2024 Edition)
- __TUI Framework:__ [[ratatui]] + [[crossterm]]
- __Serialization:__ `serde`, `serde_json`, [[toml-serde|toml]], `toml_edit` *[Deviation: `serde_yaml` was originally included but removed — YAML frontmatter uses custom serialization instead. See [[ADR-002-Custom-YAML-Serialization]].]*
- __Network:__ [[reqwest]] (with `tokio` for async fetching)
- __Time:__ [[chrono]] (for file formatting and timestamps)
- __URL encoding:__ `percent-encoding` — encodes vault paths containing spaces in REST API request URLs
- __Shell open:__ `open` — cross-platform crate for opening a file or URL in the system default handler (used for "Open in Obsidian" via `obsidian://` URI)
- __Server:__ `axum` and `tower-http` run `pour serve`, `rust-embed` puts the PWA in the binary, `qrcode` prints the startup QR code, and `subtle` does the constant-time token compare. *[Deviation: not in the original stack, which was terminal-only. See §7.]*
- __Audio:__ `cpal`, which plays the opt-in completion tone. On Linux it links ALSA (`libasound.so.2`), and the binary needs that library to start. On macOS it needs 14.2 or later, and the release binary declares that floor.

## __6. Scope — v0.1__

The following are explicitly __in scope__ for v0.1:

- Dashboard with connection status and module menu
- `pour me` (append mode with Templater integration + atomic note fallback) *[Deviation: the atomic note fallback was never built. Both transports splice the entry under the heading in place, and a missing note or heading fails the write. [[pour-append-target-recovery]] specs the recovery path; it is not started.]*
- `pour coffee` (create mode with frontmatter generation)
- [[ADR-001-Hybrid-Transport-Layer|Hybrid transport layer]] (API → filesystem fallback)
- [[The-3-Tier-Data-Fallback|Dynamic data fetching]] (API → disk scan → cache → freetext)
- Configurable append templates with `{{callout}}` placeholder resolved from module-level `callout_type`; field-level `callout` wraps textarea body output in `> [!type]` blockquote syntax
- `allow_create` on `dynamic_select` fields — [[Inline-Note-Creation|inline creation]] with freetext filtering, "Create new" affordance, and auto-created bare notes
- `wikilink` on `text`, `static_select`, and `dynamic_select` fields — wraps output in `[[...]]` for Obsidian graph connectivity (see [[field-types]])
- Configurable theme (accent color, border style) *[Deviation: not implemented in v1 — all styling is inline via ratatui's Style builder.]*
- Post-execution summary view
- `required` field validation

The following are explicitly __in scope__ for v0.2:

- Template-driven [[Inline-Note-Creation|inline creation]] with [[Inline-Note-Creation#Sub-Form Overlay|sub-form overlay]] (`create_template` + `[templates]`)
- Post-creation command hook (`post_create_command`) for Obsidian plugin integration
- Command execution via REST API transport (`/commands/{commandId}/`)
- [[field-types|Conditional field visibility]] (`show_when`) — gates field rendering, navigation, validation, and output on another field's value

The following are explicitly __deferred__:

- `pour music` module (generic config supports it when ready)
- Rich validation (min/max, regex)
- Tag-based dynamic_select sources
- Plugin/extension system
- Nested templates / recursive sub-forms
- Dynamic data sources in template fields (only static_select, not dynamic_select)
- TUI configure screen support for `create_template` / `post_create_command` fields

## __7. Mobile Capture (PWA Companion)__

*[Deviation: the original product framing was terminal-only. The mobile companion was always directionally correct given the manifesto ("near-zero time between thought and capture") but landed as a separate initiative. See [[ADR-005-PWA-Companion]] for the decision record.]*

The engine is library-shaped. The TUI has always been a thin presentation layer over pure data functions. `pour serve` is a second presentation layer over that same engine — distributed in the same binary, writing the same Markdown.

### __7.1 `pour serve` Subcommand__

```
pour serve            # bind 0.0.0.0:8421
pour serve --port 9000
```

On startup: binds `0.0.0.0:<port>` (LAN-accessible, not loopback), generates a `mobile_token` if absent, writes it to `~/.pour/secrets.toml`, and prints a QR code + raw URL to stdout. The URL carries `?token=<token>` for the bootstrap first-visit. Off-LAN access is the user's responsibility (Tailscale / ZeroTier are orthogonal to Pour's scope).

*[Deviation: the banner box also says the plain `http://` address has no offline queue, that the queue needs HTTPS, and prints the URL of the published phone guide, `https://pour.madigan.app/03-guides/guide-phone-capture.html`, whose HTTPS section covers `tailscale serve` and Caddy. The text is static. Pour doesn't detect a proxy or print an `https://` address for the user's host. The dashboard's `s` handoff prints the same box (#69).]*

### __7.2 Auth__

Bearer token stored as `mobile_token` in `~/.pour/secrets.toml`. Two acceptance paths, with explicit precedence:

1. `Authorization: Bearer <token>` header — authoritative. Used by the PWA after first contact.
2. `?token=<token>` query param — bootstrap-only. The QR code URL uses this so the phone can open the app without a manual paste step. Once the PWA has stored the token client-side, it sends the header exclusively — keeping the token out of access logs after first contact.

All comparisons are constant-time (`subtle::ConstantTimeEq`). Plain `==` is forbidden on secret values. Static assets (the PWA shell itself) require no auth — the browser must load the page before it can present a token.

*[Deviation: an earlier draft specified "32 bytes base64-url." The implementation uses `Uuid::new_v4().simple()` — 122 bits of entropy, URL-safe by construction, consistent with `uuid` already being a dependency.]*

### __7.3 Endpoint Surface__

Nine endpoints under `/api/v1/`, all responding with `Cache-Control: no-store`. Full shape definitions: [[pour-api-contract]].

| Method | Path | Purpose |
|--------|------|---------|
| `GET` | `/api/v1/health` | Transport status, vault path, server uptime |
| `GET` | `/api/v1/config` | All mobile-visible modules and fields |
| `GET` | `/api/v1/options/:module/:field` | Dynamic select options (3-tier fallback) |
| `POST` | `/api/v1/submit/:module` | Submit a form — full engine reuse |
| `GET` | `/api/v1/captures/:history_id` | Read back a vault file by history ID |
| `GET` | `/api/v1/history` | Recent captures |
| `GET` | `/api/v1/presets/:module` | Saved presets for a module |
| `POST` | `/api/v1/presets/:module` | Save a preset |
| `PUT` | `/api/v1/presets/:module/reorder` | Reorder presets |

*[Deviation: the preset rows above are the early sketch. The router in `src/server/routing.rs` serves `PUT /api/v1/presets/:module/:name` to save or overwrite one preset, `DELETE /api/v1/presets/:module/:name` to delete it, and `PUT /api/v1/presets/:module/order` to reorder. [[pour-api-contract]] §6.7 to §6.10 has the shapes.]*

The submit handler is the same call sequence as the TUI's `handle_submit` — `autocreate` → `write_create` / `write_append` → `History::record` — driven by JSON request body instead of TUI state.

*[Deviation: the write step also dispatches `write_update` for `update` modules, and runs `post_write_shell` after the write only when the module sets `post_write_shell_on_serve = true`. See `src/server/handlers/submit/write_step.rs`.]*

*[Deviation: not every write failure is a 500. A `create` capture whose path already holds something gets `409 note_exists`, and a capture whose filename renders to a Windows device name gets `422 invalid_path`, in any mode. Both are final: the same capture gets the same answer, so the PWA drops a queued capture that drains into `note_exists` and keeps one that gets `invalid_path` for the user to edit. Every other write failure is still `500 write_error` ([[pour-api-contract]] rounds 12 and 13, #67, #78).]*

### __7.4 Embedded PWA__

Vanilla HTML/CSS/JS (~600 LOC), embedded in the binary at compile time via `rust-embed`. Served at `/`. No build step, no `npm`. Static assets carry no auth requirement — the page must load before a token can be presented.

Phase 1 (shipped): module list as tappable tiles, per-module forms rendered dynamically from `/api/v1/config`, form submit with success/error feedback, history list. "Add to Home Screen" gives an app-like icon on iOS and Android.

Why vanilla JS and not a Rust→WASM framework: see [[Rust-WASM-Frontend-Tradeoffs]].

*[Deviation: the plan sketched ~300 LOC. Shipped closer to ~600. The form rendering is fully data-driven from the config JSON, so the delta is mostly defensive handling and mobile UX polish.]*

*[Deviation: Phase 2 grew it well past that. `web/` now holds about 6,000 lines, `app.js` alone about 3,750. The PWA has no widget for `toggle` or `counter`, so the seed `habit` module in `resources/mads_config.toml` sets `mobile_visible = false`.]*

### __7.5 Offline-Correctness Foundations__

Phase 1 ships two correctness primitives:

- __`Idempotency-Key` header__ (optional, 1–128 bytes): the server maintains an in-memory LRU (capacity 1024) per [[pour-api-contract]] §9. In-flight entries TTL at 60 s; completed entries TTL at 5 min. Duplicate submits within that window return the original response without re-writing to the vault.
- __`captured_at` timestamp__: the submit body may include a client-side ISO 8601 timestamp. If present and parseable, it is used as the entry's timestamp instead of server time — preserving the moment of capture even when connectivity is restored later.

Phase 2 (closed 2026-04-27): offline queue via IndexedDB, service worker app-shell cache, background sync on reconnect via `pour-queue-drain` with `window.online` fallback for iOS Safari. Synthetic 202 returned for offline submits; FIFO drain on reconnect with idempotency-key reuse for safe retries. See `[[v1.0.0-phase2-closeout]]`.

*[Deviation: the queue and its background sync run in the service worker, and browsers register one only on a page served over HTTPS or from `localhost`. `pour serve` serves plain HTTP, so a phone on the LAN address it prints has no queue. A failed submit there shows an error and keeps the form, and nothing resends until the user taps Pour again. TLS in `pour serve` is still deferred, per [[pour-pwa-roadmap]] §4.1. The route that works today is an HTTPS reverse proxy in front of `pour serve`, such as `tailscale serve` or Caddy, described in [[Guide-Phone-Capture#Offline Capture Over HTTPS]] (#69).]*

### __7.6 Module Visibility (`mobile_visible`)__

Described in §3.6. Repeated here for completeness: `mobile_visible = false` in a module section hides it entirely from `/api/v1/config`. The PWA cannot see or submit to hidden modules. Default is `true`. Bumped `config_version` to `0.3.0`.








