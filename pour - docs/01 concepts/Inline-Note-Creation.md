---
tags:
  - concept
  - data
  - tui
  - dynamic_select
date created: Friday, April 3rd 2026, 2:20:35 am
date modified: Saturday, October 3rd 2026, 6:47:29 am
---

# Inline Note Creation

When a `dynamic_select` field has `allow_create = true`, Pour extends the capture flow to include vault-side note creation. This closes the loop between data entry and data management — the user never leaves the TUI to scaffold a new option.

## How It Works

1. The user types a value that doesn't match any existing option in the dropdown.
2. The dropdown shows `+ Create "{value}"` as a visual affordance.
3. On form submit, Pour detects the novel value and auto-creates a bare note at `{source}/{value}.md` with minimal frontmatter (`date` only).
4. The note is created __before__ the main module output is written, so any `wikilink = true` references resolve immediately in Obsidian.
5. The local cache is updated so subsequent form loads include the new option without a transport round-trip.

## Relationship to the 3-Tier Fallback

This feature extends [[The-3-Tier-Data-Fallback]] with an __output side__. The fallback pipeline handles *reading* options into the TUI; inline creation handles *writing* new options back to the vault. Together they form a closed loop:

```ts
Vault ──[fetch]──> Cache ──> Dropdown ──[novel value]──> Auto-create ──> Vault
```

When the dropdown is empty, `allow_create` fields accept freetext input. That happens when the source folder lists with no notes in it, and when the listing fails with nothing cached for that source (Tier 3). The submitted value triggers note creation, seeding the cache for future sessions.

## Filename Sanitization

User-typed values are sanitized before becoming filenames:

- Characters invalid in cross-platform filenames (`: ? * < > | " \ /`) are replaced with `-`
- Control characters (anything below U+0020, such as a tab or a pasted newline) are replaced with `-`
- Consecutive dashes are collapsed
- Surrounding whitespace and leading dashes are trimmed
- Any trailing run of `.`, spaces and dashes is trimmed, so `Ethiopia.` and `Foo -.` become `Ethiopia` and `Foo`
- Windows reserved device names (`CON`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`) are rejected with or without an extension, judged on the text before the first `.` and ignoring case: `CON.txt` and `nul.tar.gz` are refused, `Console.txt` and `COM10` are not
- Empty results after sanitization are skipped

Duplicate detection is __case-insensitive__ and checks the raw typed value against existing options first, then its sanitized form. A value listed as typed matches before it is sanitized, so selecting an existing `CON.txt` (a note made on Linux) creates nothing and prints nothing. Matching never tries the stem an older Pour would have made: with `Foo-..md` on the shelf, typing `Foo:.` creates `Foo.md`.

A module `path` cleans the filename part of its rendered path with fewer of these rules. There `/` and `\` separate folders, a leading or trailing `-` stays, only `.` and spaces at the very end of the filename are dropped, after the `.md` when the path has one, and a device name fails the write instead of being skipped. See `path` in [[field-types#Module Config Keys]].

## Archived Options

When the field's `create_template` has an archive table ([[pour-option-archive]]), a value missing from the dropdown's listing is checked against `{source}/{archive.folder}/` before anything is created, by the same rule as above. A match is not novel, and nothing is created. In the TUI, `Enter` on it opens a prompt instead of the sub-form: `r` restocks the note, moving it back to the shelf with a new log row, and `o` links it as a use once, changing nothing in the vault. Retyping the name isn't the only way there: `Ctrl+E` with the dropdown open lists the archived options under the on-shelf ones, each with the date it was archived, and `Enter` on one opens the same prompt. A value that reaches submit without the dropdown is linked as a use once without asking, and the summary says `'<name>' is archived; linked without restocking`. `pour serve` links it as a use once and returns an `option_archived` warning. If the archive folder can't be read for any reason other than not being there, Pour creates nothing, since it can't rule out a duplicate. A template that routes notes into subfolders keeps one archive per subfolder, and this check reads only the one under `source`. See [[field-types#Auto-create Behavior]].

## Best-Effort Semantics

Note creation is best-effort. If the transport layer fails (network error, permission issue), the main form write still proceeds. The failure is logged to stderr but does not block the user's capture flow.

The bare stub is never written over an existing note, on either transport. The options list the value was checked against can be stale, so Pour checks the vault for the stub's path right before it writes. If a note is already there, no stub is written, the capture still saves, and the failure is reported like any other: on stderr after the TUI exits, or as an `autocreate_failed` warning from `pour serve`.

## Template-Driven Creation

By default, inline creation produces a __bare stub__ — a note with only a `date` field. For richer notes, add a `create_template` reference to the field:

```toml
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"
allow_create = true
wikilink = true
create_template = "bean"
post_create_command = "templater:run"  # optional — fires an Obsidian command after creation
```

When the user types a novel value, a __sub-form overlay__ appears with the template's fields. The user fills them in without leaving Pour, and the created note gets full structured frontmatter. If the template has an archive table, the note also starts with its log: the summary keys and one open row built from the values just collected.

### Sub-Form Overlay

The overlay is a centered modal that appears over the main form:

- Shows the template's fields (text, number, static_select)
- `Tab`/`Shift+Tab` navigates fields
- `Enter` on the submit button creates the note
- If a `format = "date"` field holds anything other than a real `YYYY-MM-DD` date (empty is fine), `Enter` on the submit button refuses: no note is written, `post_create_command` does not fire, a red line names the field's prompt, and every typed value stays in place to fix
- `Esc` cancels without creating anything
- Falls back to bare stub creation if the terminal is too small

The PWA's overlay makes the same check on `Confirm`. A bad date keeps the overlay open with every typed value in place and a message under the input, for example "Roast date: enter a date as YYYY-MM-DD, e.g. 2026-09-11". Otherwise `Confirm` stores the typed values, closes the overlay and moves focus to __Pour__. The server checks again at submit, which catches a page whose config is stale and a capture that was queued offline. If it rejects a value (400, `invalid_date`), the overlay reopens for that field with every typed value in place, the message under the offending input, and the same message under the parent field. If you have left the form by then, a toast says the entry was not saved. Fix the value, `Confirm`, and Pour again. `Cancel` drops the typed values, and the next Pour asks for the template from scratch.

### Post-Creation Command Hook

`post_create_command` fires an Obsidian command via the REST API after note creation. This bridges Pour's data capture with Obsidian plugins:

- Pour writes frontmatter (structured data it collected)
- Templater (or any plugin) adds body content, formatting, and dynamic expressions
- Only fires when connected via API; silently skipped on filesystem transport

When the template has an archive table, the log is already in the note Pour first writes, so the command runs on a note that has the log heading. The Templater template must not write that heading itself: a second copy makes archive and restock refuse the note.

### Template Definition

Templates are defined at the top level of `config.toml`:

```toml
[templates.bean]
path = "Coffee/Beans/{{name}}.md"

[[templates.bean.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"

[[templates.bean.fields]]
name = "origin"
field_type = "static_select"
prompt = "Origin"
options = ["Ethiopia", "Colombia", "Kenya"]
```

`{{name}}` is replaced with the user's typed value, and the name of any template field with that field's value, so `Coffee/Beans/{{origin}}/{{name}}.md` files the note by origin. Pour refuses to create the note if one by that name is already there, on either transport: the TUI sub-form stays open with an error, and on `pour serve` the capture saves with an `autocreate_failed` warning. The path also supports strftime tokens (`%Y`, `%m`, `%d`). See [[field-types#Templates]] for the full schema reference.

## Config

```toml
# Basic — bare stub creation
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"
allow_create = true
wikilink = true

# Advanced — template-driven creation with Templater hook
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"
allow_create = true
wikilink = true
create_template = "bean"
post_create_command = "templater:run"
```

See [[field-types]] for the full `allow_create`, `wikilink`, `create_template`, and `post_create_command` reference.

