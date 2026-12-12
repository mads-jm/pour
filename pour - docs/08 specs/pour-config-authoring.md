---
tags: [spec, config, tui, configure, cleanup]
aliases:
  - config authoring
  - config hell
  - schema diet
date created: Wednesday, December 9th 2026
status: draft — not started, targeting v1.4, decisions proposed and not yet settled
date modified: Friday, December 11th 2026
---

# Pour Config Authoring

> Draft, targeting v1.4 on `1-4-staging`. [[pour-option-archive]] goes ahead alone in v1.3.0 ([[pour-v1.3.0-plan]] decisions 1 and 2). The decisions in §4 are proposals. Settle them in an interview before step 1 starts.

## 1. Problem

Pour has no hardcoded modules. Everything lives in `config.toml`, and that file has outgrown the people meant to write it.

A simple create or append module is still easy to write by copying the starter config and editing it. Anything past that is not. A `dynamic_select` with `allow_create`, `create_template` and `post_create_command`, a `priors` block, or a `show_when` rule all take a careful read of [[field-types]], which is 839 lines long. Without an LLM to read the schema, a new user won't write a config like that. Getting users before this improves will be hard.

The key count matters less than the rules that don't agree with each other. Keys that look alike behave differently, and the user has to learn each exception:

- `{{date}}` follows `[vault].date_format` in `path`. In `append_template` it is always `%Y-%m-%d` (`src/output/template.rs:354`, [#41](https://github.com/mads-jm/pour/issues/41)).
- Every place that takes tokens takes a different set. `path` has strftime, `{{field}}`, `{{date}}`, `{{time}}`, `{{slug}}` and `{{slug_or_time}}`. `append_template` adds `{{callout}}`. `post_write_shell` has its own list and rejects any other token at load (`src/config.rs:2997`). `[modules.<n>.frontmatter]` does no interpolation at all.
- Load only checks tokens in `post_write_shell`. `path = "Coffee/{{baen}}.md"` loads without a word, and the typo shows up as a wrong filename at write time.
- There are three field-type enums and three field structs. `FieldType` (`src/config.rs:432`) has eight types. `SubFieldType` (`:452`) and `TemplateFieldType` (`:471`) each allow `text`, `number` and `static_select`. `FieldConfig`, `SubFieldConfig` and `TemplateFieldConfig` each carry their own copy of `name`, `field_type`, `prompt` and `options`.
- Some keys only work in a chain. `post_create_command` needs `create_template`, which needs `allow_create`, which only works on the two select types. Some keys aren't checked at all. `wikilink` is accepted on any field type.
- Pour drops unknown keys without a warning. A config with `tagret = "body"` on a field loads, and the field goes to frontmatter. That was a deliberate choice in v1.1.0, made so an older binary could read a newer config ([[v1.1.0-Roots-Hooks-Habit]]). The `config_version` guard has since taken over that job (§4, D4).

The maintainer's own config shows the cost. It is 756 lines for 10 modules and 58 fields. 42 fields set `target` explicitly, and 34 of those restate the default. When the author doesn't trust the defaults, a new user won't either.

### The code cost

The same sprawl makes the code expensive to extend. Adding one module-level bool, `append_shallow`, touched 20 sites across 7 files: `config.rs`, `config_updates.rs`, `app.rs`, `tui/loop_.rs`, `output/mod.rs` and two server DTO files. Each key needs a struct field, an `Option<Option<T>>` on an `*Updates` struct, a match arm in `config_updates.rs`, a hand-built `ConfigSetting` row, validation and docs. Each of those has to be kept in step with the others by hand.

`src/config.rs` is 3,387 lines, and `scripts/check-file-size.sh` sets the limit at 800. `tui/configure/render.rs:32` has its own copy of `{{date}}`/`{{time}}` substitution for the path help preview, a fourth renderer next to the three in `output/template.rs` and the shell hook.

## 2. What exists today

- **Configure screen.** `src/tui/configure/` edits vault settings, creates a module, adds and removes fields, and edits field and sub-field settings. It writes through `toml_edit`, so comments survive, and every `*_on_disk` call re-validates the whole config before it saves.
- **What it covers.** The new-module screen asks for a key, display name, mode and path (`src/tui/configure/init.rs:287`), and the mode is a bare `append`/`create`/`update` toggle. Module settings cover 9 of the 19 module keys. These are missing: `append_template`, `preset_axes`, `base_path`, `platform`, `frontmatter`, `frontmatter_date_format`, `post_write_shell`, `post_write_shell_on_serve` and `priors`. Field settings cover 17 of 22 keys, with `list`, `unit`, `goal` and `format` missing. `[templates]` has no editor.
- **`pour init`.** Prompts for the vault on stdin (`src/init.rs:166`), then writes the whole 408-line `resources/default_config.toml`, which has four modules (`me`, `todo`, `note`, `coffee`) and two templates.
- **Error messages.** Parse errors are good: serde points at the line and lists valid enum values. Validation messages name the module and field in prose (`Field 'x' in module 'y' has ...`), with no line number and no key path.
- **Versioning.** `CURRENT_CONFIG_VERSION` is `0.5.0`, which the option archive took in v1.3.0. While the major is 0, a config with a higher minor fails at load with "update Pour". Older versions always load.
- **Mode choice.** [[Pour-Types]] already writes down the questions that pick a mode ("Will anything ever link to it?" and the two after it). The configure screen doesn't ask them.

## 3. Goals and non-goals

**Goals**

1. A user who has never seen the TOML can build an event, entry or ambient-state module, with its fields, from the TUI, and see what it will write before saving.
2. A typo in a key name, a token or a field reference produces a message at load that names the key path and suggests the likely fix.
3. One rule for each concept: one token grammar, one field-type enum and one place that knows what each key means.
4. Adding a module or field key touches at most three source files: the key table, the code that acts on it, and its tests. Docs are a fourth place, and a test catches a key left undocumented.
5. `src/config.rs` splits into a `config/` module with every file under the 800-line limit.

**Non-goals**

- Replacing TOML. The file stays the source of truth, and the TUI is one way to write it.
- TUI editing for every key. `priors`, `post_write_shell`, `platform`, `[modules.<n>.frontmatter]` and `[templates.<n>.archive]` stay TOML-only in v1.4. The TUI shows them read-only, so nothing set in the file is invisible (§6.4).
- Config authoring in the PWA.
- An LLM in the loop.
- Changing what any existing config writes. A config declaring `0.5.0` or lower produces the same bytes on a v1.4 binary (§5.2).

## 4. Decisions (proposed)

| # | Question | Proposal |
|---|---|---|
| D1 | Where key metadata lives | One table in code, `config::keys`, with one row per key: scope, name, value kind, default, the modes and field types it applies to, whether the TUI edits it, and a one-line summary. Serde structs stay as the typed parse. The table holds everything else. |
| D2 | Field types | One `FieldType` enum. Each context (module field, sub-field, template field) has an allowed set in the key table, and load rejects a type outside it with a message naming the context. `SubFieldType` and `TemplateFieldType` go away. |
| D3 | Tokens | One grammar for `path`, `append_template` and `post_write_shell`. `{{date}}` means `[vault].date_format` everywhere. `{{date:FMT}}` and `{{time:FMT}}` take an explicit strftime format. Each context has a fixed set of built-in tokens, and anything else must name a field of the module, or load fails. |
| D4 | Unknown keys | Warn, don't fail. Pour walks the parsed `toml::Value` against the key table and reports each unknown key with its path and the closest known key. No new crate is needed. Keys stay tolerated, so the v1.1.0 reasoning still holds. |
| D5 | Editing from the TUI | One generic edit: set or remove the value at a key path with `toml_edit`, then reload and validate. The `*Updates` structs and `config_updates.rs` go away. |
| D6 | New-module flow | Intent first. The flow asks the [[Pour-Types]] questions and picks the mode from the answers. The `mode` toggle stays in module settings for editing an existing module. |
| D7 | Preview | The configure screen renders the note or line a module would write from sample values, using the real output code. The same renderer backs `pour config preview <module>`. |
| D8 | Version | *Settled 2026-12-09 ([[pour-v1.3.0-plan]] decision 2).* The archive takes `0.5.0` alone in v1.3.0. The token change takes `0.6.0` in v1.4. |

## 5. Schema changes

### 5.1 The key table

```rust
pub struct KeySpec {
    pub scope: Scope,            // Vault, Module, Field, SubField, Template, TemplateField
    pub name: &'static str,
    pub kind: Kind,              // Bool, Str, Int, Float, Enum(&[..]), List, Table
    pub default: Option<&'static str>,
    pub modes: &'static [WriteMode],     // empty = every mode
    pub field_types: &'static [FieldType], // empty = every type; Field scopes only
    pub requires: &'static [&'static str], // other keys that must be set
    pub tui: Tui,                // Edit, ReadOnly
    pub summary: &'static str,
}
```

The shape is a sketch. A hand-written `const` slice is the starting point (open question 2).

The table drives:

- **Applicability checks.** Rules like "`unit` is only valid on `counter`", "`append_under_header` requires append mode" and the `post_create_command` chain become rows, not hand-written `errors.push` blocks. `config.rs` has 72 of those today. The rules that compare values, such as `show_when` referencing a real field, stay as code.
- **Unknown-key warnings** (D4).
- **Configure rows.** The settings list for a module or field comes from the rows that apply to its mode and type, so a field never shows a key that doesn't apply to it.
- **A docs check.** A test fails if a key in the table has no row in [[field-types]].

Error and warning messages use the key path and the field name: `modules.coffee.fields[2] (bean).target`.

### 5.2 Tokens

| Context | Built-in tokens | Field tokens |
|---|---|---|
| module `path` | strftime `%…`, `{{date}}`, `{{time}}`, `{{slug}}`, `{{slug_or_time}}` | yes |
| `append_template` | `{{date}}`, `{{time}}`, `{{callout}}` | yes |
| `post_write_shell` | as today: `{{base_path}}`, `{{rel_path}}`, `{{abs_path}}`, `{{slug}}`, `{{slug_or_time}}` | no |
| template `path` | as today: `{{name}}` required | template fields |
| `[modules.<n>.frontmatter]` | none, values stay literal | no |

`{{date:FMT}}` and `{{time:FMT}}` work wherever `{{date}}` and `{{time}}` do.

A config that declares a version below `0.6.0` keeps the old meaning: `{{date}}` in `append_template` renders `%Y-%m-%d`. That is one version check in `render_append_template`, and it keeps the promise that older configs load and write what they wrote before. `pour config migrate` rewrites `{{date}}` to `{{date:%Y-%m-%d}}` in each `append_template` and sets `config_version = "0.6.0"`, so output stays byte-identical after the bump.

The load-time token check is new for `path` and `append_template`. A 0.5.0 config with a stray token will start failing to load on v1.4. That is the point of the check, but the failure message has to name the token and the key so the fix takes one edit.

### 5.3 One field type

`FieldConfig` becomes the only field struct. Sub-fields and template fields parse into it, and the key table limits which types and keys each context accepts. Templates keep `format` and sub-fields keep only `options`, as now, enforced by table rows, not by struct shape. A sub-field with `field_type = "textarea"` fails with `modules.coffee.fields[4] (stages).sub_fields[1]: textarea is not allowed in a composite_array column; allowed: text, number, static_select`.

## 6. Authoring flow

### 6.1 New module, intent first

The new-module screen asks [[Pour-Types]]' three questions in order and stops at the first yes.

1. "Will anything link to one of these, or will you want to find a single one later?" → event (`create`).
2. "Is it something that happened at a time, belonging in a day's story?" → entry (`append`).
3. "Is it a fact about the day itself, like done or not, or a running total?" → ambient state (`update`).

Each answer leads to its own setup steps, and each step checks the vault through the active transport.

- **Event.** Pick a folder with the existing browser. Pick a filename pattern from suggestions (`{{date}} {{slug}}.md`, `%Y-%m-%d-%H%M.md`) or type one. Toggle `daily_link`.
- **Entry.** Pick the note path, such as the daily note pattern. Pour opens today's resolved note and lists its headings to pick from. Append fails at write time when the heading is missing, so picking from what exists heads that off. If today's note doesn't exist, the flow says so and falls back to typing the heading.
- **Ambient state.** Pick the periodic note path. Pour reads today's note's frontmatter and offers its keys as fields: a bool becomes a `toggle` and a number becomes a `counter`. This follows the creed in [[Pour-Types]], where the field name is the frontmatter key and the module should match the template.

The module key and display name come last, with the key suggested from the display name.

### 6.2 Field recipes

"Add field" offers intents before types. Each recipe fills `field_type` and sensible defaults, and the user can change any of them after.

| Recipe | Becomes |
|---|---|
| A short label | `text` |
| A number, maybe with a unit | `number` |
| One of a fixed list | `static_select` with `allow_create = true` |
| A note from a folder | `dynamic_select` with `source`, `wikilink = true`, `allow_create = true` |
| Yes or no for the day | `toggle` (update mode only offers this and the next) |
| A running total | `counter` with `unit` and `goal` prompts |
| Free-form notes | `textarea` |
| A table of rows | `composite_array`, then the sub-field editor |

The recipes on offer depend on the mode. Update mode rejects body fields, so it doesn't offer `textarea` or `composite_array`.

Advanced keys sit behind a toggle on the field screen and only list rows from the key table that apply to the field's type.

### 6.3 Preview

A pane beside the module and field settings shows the output: the resolved path, the frontmatter, and the body or appended line. It fills each field with a sample value (the default, the first option, `3` for a number) and calls `render_path`, `render_append_template` and the frontmatter builder. It never writes. Every edit updates it, so "where does this field end up?" gets answered without opening the docs. The duplicate substitution in `tui/configure/render.rs:32` goes away.

`pour config preview <module>` prints the same output to stdout.

### 6.4 TOML-only keys

Keys whose table row says `ReadOnly` show in the settings list with their value and the label `config.toml`. Enter on one shows the key's summary and its path in the file. A user who inherited a config can see that a module has a `post_write_shell` hook without opening the file.

### 6.5 `pour init`

`pour init` keeps its stdin vault prompt and adds a second step. It offers the starter modules from `default_config.toml` as a checklist and writes only the ones picked, with the templates they need. Picking none writes a vault section and nothing else, and the next step it prints points at the new-module flow.

### 6.6 `pour config`

- `pour config check` loads and validates the config, prints errors and warnings with key paths, and exits non-zero on errors. It touches no state and needs no vault.
- `pour config preview <module>` (§6.3).
- `pour config migrate` (§5.2). It edits in place through `toml_edit` and prints a diff first.

## 7. The option archive

[[pour-v1.3.0-plan]] decisions 1 and 2, made 2026-12-09, split the two pieces of work.

- Config authoring is v1.4 work, on its own `1-4-staging`. Its steps 1, 3 and 4 rewrite the `config.rs` code that archive step 7 added keys to, and two streams in that file at once would have meant rework on both.
- The archive goes out in v1.3.0 with all of its config: `[templates.<n>.archive]`, `archive.order` and the field-level `order` key, on top of `format = "date"` from v1.2.0.
- Step 7's `order` keys landed on `1-3-staging` with hand-written checks. `field_order_error` in `src/config_archive.rs` checks the field `order` key, and `ArchiveConfig::validate` beside it checks `archive.order`. Step 1 here turns them into key-table rows, and the archive table's other keys go in as `ReadOnly` rows.
- The archive takes `config_version` `0.5.0` alone. v1.1.0 and v1.2.0 refuse a config that declares `0.5.0`. v1.0.0 and earlier check only the major version, so they load it and ignore the archive table. v1.1.0 was never published, so v1.2.0 is the only installer build that refuses it. A config that still declares `0.4.0` loads on every older binary, which ignores its archive table. The token change takes `0.6.0` (§5.2, D8).

## 8. Build order

Each step ships on its own and leaves the tree green.

1. **Key table and the `config/` split.** Add `config::keys`. Move the applicability rules into it. Split `config.rs` into files under 800 lines. Behavior doesn't change, and the existing `tests/config.rs` cases pass unchanged, which proves it.
2. **`pour config check` and better messages.** Key paths in every validation message, unknown-key warnings with suggestions, and the CLI command. Warnings also go to the dashboard's startup overlay, which already shows the archive source warnings.
3. **One field type** (§5.3).
4. **Tokens and 0.6.0** (§5.2), with `pour config migrate`. Closes #41.
5. **Generic edits.** Configure rows come from the key table. Delete `ModuleUpdates`, `FieldUpdates`, `VaultUpdates`, `SubFieldUpdates` and `config_updates.rs`. Read-only rows (§6.4). Fix [#25](https://github.com/mads-jm/pour/issues/25) while the render code is open.
6. **Preview** (§6.3) and `pour config preview`.
7. **Intent-first new module and field recipes** (§6.1, §6.2).
8. **`pour init` module picker** (§6.5).
9. **Docs.** [[field-types]] (token table, key paths, the one field type), [[System-Architecture-Overview]] (`config/` module), [[pour-design-spec]], [[Guide-Config-to-Vault]], README, and backlog cleanup.

Steps 1 to 5 are the cleanup. Steps 6 to 8 are the user-facing flow, and they get much cheaper once 1 to 5 are done. If v1.4 runs long, 6 to 8 can slip to the release after it without stranding anything.

## 9. Success checks

- A new user builds a create-mode coffee module with a `dynamic_select` bean field from the TUI with no TOML editing, and the preview matches what the first capture writes.
- `tagret = "body"` produces a warning naming `modules.coffee.fields[0] (bean).tagret` and suggesting `target`.
- `path = "Coffee/{{baen}}.md"` fails at load, naming the token and suggesting `{{bean}}`.
- Adding a new module-level bool key touches at most three source files.
- Every config in `resources/config_archive/` and `resources/`, at `0.5.0` or lower, loads on v1.4 and writes identical output for the same input.
- `scripts/check-file-size.sh` passes with no `LINTOK` annotation in `src/config/`.

## 10. Open questions

1. Should unknown keys fail instead of warn when the config declares the current version? A typo can't be a key from the future in that case. Failing is stricter, but it breaks configs that never bumped their version.
2. Hand-written key table or a derive macro on the serde structs? A macro keeps struct and table from drifting, but adds a proc-macro crate to the build.
3. Where do warnings go for `pour <module>` and `pour serve`? Today the archive warnings show only in the dashboard and the configure screen.
4. Should `pour config migrate` offer to drop keys that equal their default, like the 34 redundant `target` lines? It shortens configs, but some people keep explicit keys on purpose.
5. Should the init module picker be a TUI screen, or stay on stdin like the vault prompt?
6. Does the recipe list (§6.2) need a "pick several" recipe for `list = true` now, or later?

## 11. Cross-references

- [[Pour-Types]]: the questions §6.1 asks.
- [[field-types]]: the reference the key table checks against.
- [[pour-option-archive]]: goes out alone in v1.3.0 (§7).
- [[v1.1.0-Roots-Hooks-Habit]]: why unknown keys are tolerated.
- [[pour-design-spec]]: config-driven design.
- Backlog: "Configuration validation UI", "Config migration — aspirational or planned?", #41, #25.
