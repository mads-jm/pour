---
tags:
  - reference
  - config
  - fields
date created: Wednesday, April 1st 2026, 10:49:25 pm
date modified: Friday, December 11th 2026
---

# Field Types Reference

This document covers all field types available in Pour's `config.toml` schema, their config keys, validation rules, default output targets, and TUI rendering behavior.

## The Creed: Frontmatter Habits vs. Event Notes

> [!quote] Ambient state gets a property. Novel experience gets a note. Never both for the same signal.

Pour has two capture shapes, and the line between them is a lasting rule:

- __Frontmatter habit__ — transient, ambient, binary-or-cumulative state of a *day*: partaken or not, ounces so far. It has no story to tell beyond its value, so it lives as a property on a periodic note. The __template owns the key and its default__ (`cannabis: false`, `water: null`); pour only ever *mutates* it, via `mode = "update"` with `toggle`/`counter` fields.
- __Event note__ — anything with novelty or nuance: a coffee has a bean, a ratio, a taste worth remembering. It gets its own note via `create` mode.

Corollary: if a signal could be *derived* from event notes (coffee count from coffee notes), __derive it — never mirror it into frontmatter.__ Two sources of truth drift by week one. A frontmatter habit is only for signals that have no event notes.

See [[pour-habit-capture]] for the full spec.

## Module Config Keys

Every module defined in `[modules.<name>]` supports these keys:

| Key | Type | Required | Description |
|-----|------|----------|-------------|
| `mode` | string | yes | `"create"` (new file; the write fails if a note is already at the path), `"append"` (add to existing file), or `"update"` (mutate frontmatter on an existing file) |
| `path` | string | yes | Vault-relative path template. Supports strftime tokens (`%Y`, `%m`, `%d`) and field placeholders (`{{field_name}}`). `%%` is a literal `%`, and a `%` that starts no chrono specifier stays a literal `%` (`100% off`, `%:q`). Every specifier chrono formats expands, `%j` (day of the year), `%q` (quarter) and a padding modifier before a number (`%-d`, `%_d`, `%0e`) included. A padding modifier before anything else (`%-a`, `%-D`) stays literal. `\` separates folders as `/` does. The filename part of the rendered path is cleaned: `:` `?` `*` `<` `>` `|` `"` and control characters become `-`, and a trailing `.` or space is dropped, so `Notes/{{title}}` with title `Done.` writes into a `Notes/Done/` folder, as `Done` does. A filename that is a Windows device name, judged on the text before its first `.` and ignoring case (`CON.md`, `con.txt.md`, `Notes/CON`), fails the write in every mode with an error naming the path. Folder parts are left as rendered. A folder name can't start with `%.f`, `%.3f`, `%.6f` or `%.9f`: those write a leading `.` (`.123`), and Obsidian hides notes in such a folder, so config load fails. Put text before it (`t%.3f`). |
| `display_name` | string | no | Human-readable label shown on the dashboard. Defaults to the module key. |
| `append_under_header` | string | conditional | Required for `append` mode. Markdown heading to insert content under. |
| `append_template` | string | no | Template string for append-mode output. Supports `{{field}}`, `{{date}}`, `{{time}}`, `{{callout}}` placeholders. A multi-line value on a line that starts with `>` gets `> ` on every continuation line, blank lines included, so it stays inside the blockquote or callout. See [[#`textarea`]]. |
| `callout_type` | string | no | Default Obsidian callout type for `{{callout}}` in templates. |
| `icon` | string | no | Optional icon displayed on the TUI dashboard next to the module name (e.g. `"☕"`). For create-mode modules, also written to output frontmatter as `icon: <value>`, making it queryable by Dataview and compatible with Iconize/Supercharged Links. |
| `preset_axes` | string[] | no | Ordered list of field names used as drilldown axes in the preset picker. Empty/absent → no picker; the legacy `←→` cycler stays active. See [[pour-preset-hierarchy]]. |
| `priors` | table | no | Read-only "priors" review panel declaration. See [[pour-review-priors]] and the [`[priors]` block](#priors-block) below. |

<a id="priors-block"></a>

### `[modules.<name>.priors]` Block

Declares a read-only review panel that shows your most similar prior captures beside the capture form, one column per prior, with each row on the same line as its form field (see [[pour-review-priors]]). __All keys are optional.__ Omitting the whole block yields a zero-config default. The panel never writes, never blocks submit, and resolves only at form-open and when a `match_on` field or a gate field changes.

Before scoring, the panel applies a __hard filter__ that needs no config. Any field that another field's `show_when` names is a gate. When the form has a value for a gate, priors with a different value, or no value, for it are dropped. A gate on a `number` field compares numbers, so `18.0` on the form keeps a prior holding `18`. On coffee that keeps espresso brews off a pour-over form. Values in fields that `show_when` currently hides are ignored, as they are at submit, so a stale `brewer` left over from Pour Over doesn't affect an Espresso form.

| Key | Type | Required | Description |
|-----|------|----------|-------------|
| `match_on` | array | no | Ordered list (most → least important) of fields that define "similar". Each prior scores one point per field that agrees with the form's current value. Fields left empty on the form don't count. Equal scores go to the prior that agrees on the earlier field. Each entry is a __bare string__ (equality, or wikilink when the referenced field has `wikilink = true`) or an __object__ `{ field, mode }`. Equality on a `number` field compares the values as numbers when both parse as finite ones, so a form's `18.0` agrees with a stored `18` or `"18.0"`. Otherwise it compares the text. Only `mode = "equality"` / `"wikilink"` are accepted; `"overlap"` / `"window"` are reserved for L2 and rejected at config-load. |
| `rank_by` | string | no | Tie-breaker between equally similar priors: `"<field> desc"` / `"<field> asc"`, `"recent"` (newest first), or `"none"` (scan order, newest name first). A prior missing the `rank_by` field sorts after the ones that have it, and its column renders dimmed. The `"<field> max"` / `"<field> min"` forms are reserved and rejected. Absent → `"recent"`. Recency always breaks the last tie, except under `"none"`. |
| `show` | array | no | Which fields get a cell in each prior's column. Each entry is a __bare string__ or an __object__ `{ field, agg }`. `agg` ∈ `median` (default), `mean`, `max`, `min`, `latest`, and only matters for the summary column. Absent → every field except `textarea`, `composite_array`, and any field whose target is the body (cells come from frontmatter). A `show` you write is used as written, body fields included, and their rows stay blank. Rows for fields outside `show` stay blank. `composite_array` rows are always blank: presets are how you reuse recipe stages. |
| `limit` | integer | no | How many priors to show, one column each. Must be `> 0`. Defaults to `3`. |
| `summary` | bool | no | `true` adds one column on the far right that aggregates each `number` row (per its `agg`, median by default) over the displayed priors. Other rows stay blank. The header names the aggregation, or reads `summary` when the rows use different ones. Defaults to `false`, because an average across brews reads like a recipe nobody brewed. |

All `match_on` / `rank_by` / `show` field names must reference fields that exist on the module.

__Zero-config default__ (no `[priors]` block): `match_on` is every `wikilink`/select field in config field order; `rank_by = "recent"`; `show` = every field except `textarea`, `composite_array`, and body-target fields; `limit = 3`; `summary = false`. Only `create` and `update` modules get a zero-config panel, and only when that `show` keeps at least one field. An `append` module never writes frontmatter, so it gets no panel without a `[priors]` block. Adding a `[priors]` block turns the panel on in every mode.

```toml
[modules.coffee.priors]
match_on = ["bean", "brewer", "grinder", "intent"]  # similarity, most → least important
rank_by  = "rating desc"                             # tie-breaker only
limit    = 3                                         # one column per prior
summary  = true                                      # optional median column

# object forms: explicit wikilink mode and a mean-aggregated summary row
[modules.brew.priors]
match_on = [{ field = "roaster", mode = "wikilink" }]
show     = ["dose_g", { field = "water_temp_c", agg = "mean" }]
```

__TUI:__ the panel sits to the right of the form. Each cell holds one prior's value for the field on that line. `·` means the value equals what the form holds now, including a value filled from a field's `default`, and the marks follow your edits as you type. A differing value is highlighted. The header reads `similar`, or `no close match` when you've filled at least one `match_on` field and no shown prior agrees on any of them, plus the `rank_by` label when it names a field. Column headers show each prior's `rank_by` value and the footer row shows each prior's age (`3d`, `1w`). The active field's row is highlighted across the panel. The form keeps at least 60 columns, so the panel drops columns as the terminal narrows: with `limit = 3`, 3 columns from 94 columns wide, 2 from 84, 1 from 74. The summary column is the first to go. Below 74 the panel becomes a one-line hint on the bottom row, and `Ctrl+R` collapses it to the same hint. When no prior survives the hard filter, that row shows a one-line empty state. A module that gets no panel (an `append` module, or one whose default `show` is empty, with no `[priors]` block) draws no columns and no hint. The captures come from the folder part of the module's `path` (everything before the last `/` or `\`, and a `\` separates folders as `/` does, the way Pour writes them). A token there matches every folder it could have produced: in `Coffee/%Y/%Y-%m-%d-{{bean}}.md`, `%Y` matches `Coffee/2026/` and `Coffee/2025/` but not `Coffee/Beans/`, and a `{{field}}` folder matches every value. A `{{date}}` folder matches only names in the shape of `[vault].date_format` (default `%Y%m%d`, so `20261209` but not `archive` or `2026-12-09`), and a `/` or `\` in the format spans folder levels as it does when Pour writes. After you change `date_format`, priors no longer look in folders written under the old format. A `{{time}}` folder matches only `%H:%M` names such as `14:30`. Folders and notes whose names start with `.` (`.obsidian`, `.trash`) are skipped over both the API and the filesystem. Notes in subfolders below that depth are not read. Each resolve reads at most 500 notes across all matched folders. Folders and notes are read newest name first (`2026/` before `2025/`, `2026-12-09` before `2026-12-08`), so the cap keeps the 500 newest names. A module with its own `base_path` or `platform` root reads its priors from that root over the filesystem, as its writes do.

## Field Config Keys

Every field in a module's `[[modules.<name>.fields]]` array supports these keys:

| Key | Type | Required | Description |
|-----|------|----------|-------------|
| `name` | string | yes | Field identifier, used as the YAML frontmatter key |
| `field_type` | string | yes | One of the eight types below |
| `prompt` | string | yes | Label shown in the TUI form |
| `required` | bool | no | If `true`, submit is blocked when the field is empty |
| `default` | string | no | Pre-filled value on form init |
| `options` | string[] | conditional | Required for `static_select`; ignored otherwise |
| `source` | string | conditional | Required for `dynamic_select`; vault-relative directory path |
| `target` | string | no | `"frontmatter"` or `"body"` — overrides the default routing |
| `sub_fields` | array | conditional | Required for `composite_array`; column definitions |
| `callout` | string | no | Obsidian callout type (e.g. `"note"`, `"tip"`). When set on a `textarea` field targeting body, the output is wrapped in `> [!type]` blockquote syntax. |
| `callout_title` | string | no | Default title rendered on the callout line: `> [!type] <callout_title>`. Only used when `callout` is set. In the TUI, press `t` while focused on the textarea row (editor closed) to edit the title for the current entry — an empty title clears it. A `t title` hint appears in the footer bar when the hotkey is available. Bare `t` is used rather than `Ctrl+T` because some IDEs/terminals intercept Ctrl-letter chords before they reach the TUI. |
| `allow_create` | bool | no | Only valid on `static_select` and `dynamic_select`. When `true`, the user can type characters to filter options and enter a completely novel value if nothing matches. On `static_select` the new value is appended to the field's `options` in `config.toml`; on `dynamic_select` it creates a note in the `source` directory (see [[#Auto-create Behavior]]). Defaults to `false` (closed list). |
| `wikilink` | bool | no | If `true`, wraps the output value in Obsidian wikilink syntax: `[[value]]`. Meant for `text`, `static_select`, and `dynamic_select` fields. Config load does not check the type, so it wraps any field it is set on. No-ops if the value is already wrapped. Defaults to `false`. |
| `create_template` | string | no | Only valid on `dynamic_select` fields with `allow_create = true`. References a template name from `[templates.<name>]`. When set, typing a novel value opens a sub-form overlay to fill in the template's fields before creating the note. Without this key, novel values create a bare stub note. |
| `post_create_command` | string | no | Obsidian command ID to execute after template-driven note creation (e.g. `"templater:run"`). Only valid when `create_template` is set. Fires via the REST API `/commands/` endpoint; silently skipped on filesystem transport. |
| `show_when` | object | no | Conditional visibility rule. When present, the field is only rendered and navigable if the condition is satisfied. If the condition becomes false while the field is focused, focus moves to the nearest visible field. See __Conditional Visibility__ below. |
| `icon` | string | no | Optional icon displayed next to the field prompt in the TUI form (e.g. `"🫘"`). Purely cosmetic — not written to output. |
| `preset_exclude` | bool | no | When `true`, this field is excluded from preset capture and application. Useful for notes/textarea fields whose values change every entry and shouldn't be part of a saved preset. Defaults to `false`. |
| `unit` | string | no | Only valid on `counter`. Display-only suffix (e.g. `"oz"`) shown in the TUI and the one-shot echo. __Never written to YAML.__ |
| `goal` | number | no | Only valid on `counter`. Reach-target rendered as `64/96`. __Config-only — pour never writes a goal into the vault.__ Obsidian-side progress rendering (Bases/Dataview) mirrors it in its own query. |
| `order` | string | no | Only valid on `static_select` and `dynamic_select`. The order the dropdown lists its options in: `"shelf"` (oldest first by the template's `archive.order`, with an age hint, see [[#Archive Table]]), `"recent"` (the options this field last picked first, newest first, then the rest in listing order, or config order on a `static_select`) or `"listing"` (the order the folder lists them, or on a `static_select` the order of `options`). `"shelf"` needs a `create_template` whose template has an archive table, so a `static_select` can't take it. Absent, it is `"shelf"` on such a field and `"listing"` everywhere else. Recent picks are kept per machine in `~/.pour/cache/recent_options.json`, written after each save that has a recent field; a `pour serve` submit records on the server's host. A recent field shows no age hint. Template fields and `composite_array` sub-fields have no `order` key. |
| `list` | bool | no | When `true`, values containing `", "` are split on that delimiter and emitted as a YAML sequence in frontmatter (e.g. `"a, b"` → `- a\n- b`). When `wikilink = true` is also set, each split item is individually wrapped in `[[...]]`. Defaults to `false` — value is treated as a literal string and properly escaped. Valid on `text`, `static_select`, and `dynamic_select`. |

## Output Target Defaults

| Field Type | Default Target |
|------------|---------------|
| `text` | frontmatter |
| `number` | frontmatter |
| `static_select` | frontmatter |
| `dynamic_select` | frontmatter |
| `textarea` | body |
| `composite_array` | frontmatter |
| `toggle` | frontmatter |
| `counter` | frontmatter |

Any field can override its default via `target = "frontmatter"` or `target = "body"`.
`update`-mode modules are the exception: they write frontmatter and nothing else, so a body-targeted field there is a config error rather than a silently dropped value.

---

## [[Conditional-Visibility|Conditional Visibility]]

Any field can be conditionally shown using a `show_when` block. Hidden fields are skipped during rendering and navigation.

```toml
[[modules.brew.fields]]
name = "pressure"
field_type = "number"
prompt = "Pressure"
[modules.brew.fields.show_when]
field = "method"        # name of the controlling field
equals = "Espresso"     # show only when method == "Espresso"
```

Or using `one_of` to match multiple values:

```toml
[modules.brew.fields.show_when]
field = "method"
one_of = ["Espresso", "Moka"]
```

__Visibility rules:__
- `equals`: visible if `field_values[field] == equals` (case-sensitive).
- `one_of`: visible if `field_values[field]` matches any listed value (case-sensitive).
- If the controlling field is absent or empty, the conditional field is hidden.

__Submit behavior:__
- Hidden fields are skipped during validation — a hidden `required` field does not block submit.
- Hidden field values are cleared on submit, so no stale data appears in output.
- Hidden fields are excluded from frontmatter, body, and template placeholder resolution. Template placeholders for hidden fields resolve to empty string.

__Navigation behavior:__
- Tab/Shift-Tab/Up/Down bounds are computed from the *visible* field set, not total field count.
- If a field becomes hidden while focused (e.g. the user changes a controlling field), focus moves to the next visible field, then previous, then the submit button.
- New fields becoming visible do __not__ steal focus.

__Config validation rules:__
- Exactly one of `equals` or `one_of` must be specified — not both, not neither.
- `equals` must not be an empty string.
- `one_of` must not be an empty array.
- `show_when.field` must reference an existing field in the same module.
- A field cannot reference itself.
- A field cannot reference a `composite_array` field as the controller.
- Circular dependencies are rejected (A→B→A, or longer chains).
- Forward references (referencing a field defined later in the array) are allowed.

__Limitations (v1):__
- `show_when` is not supported on `composite_array` sub-fields.
- Only a single condition per field — no AND/OR combinators.
- No negation operators (`not_equals`, `none_of`).
- Matching is case-sensitive only.

---

## `text`

Single-line free text input.

```toml
[[modules.coffee.fields]]
name = "origin"
field_type = "text"
prompt = "Bean origin"
```

__TUI__: Inline text input with cursor. Accepts any characters. A value wider than its row scrolls sideways within that row, keeping the cursor and the two characters after it on screen; `◂` and `▸` mark text hidden to the left and right. The cursor position counts display width per glyph as the terminal draws it, so CJK and emoji line up, including emoji built from several characters such as `❤️` and `👍🏽`. `number` and `counter` inputs behave the same way.
__Output__: Value written to frontmatter (or body if overridden). In frontmatter it is double-quoted only when YAML would misread it bare: a value that parses as a number, a YAML word (`true`, `false`, `null`, `yes`, `no`, `on`, `off`, any case), a leading `-`, a line break, or a special character such as `:` `#` `[` `,` `"`. If `wikilink = true`, the value is wrapped in `[[...]]` before output.

## `textarea`

Multi-line text input with an editor overlay.

```toml
[[modules.me.fields]]
name = "body"
field_type = "textarea"
prompt = "What's on your mind?"
target = "body"
```

__TUI__: Opens a bordered overlay editor on Enter, directly below the field's row. While it is open the row shows only `[^]`, after the `[!type]` header on a callout field, so the value is not drawn twice. Supports multi-line editing. The editor is 4 to 10 rows tall; near the bottom of the form it covers the footer. A value with more lines than the editor scrolls to keep the cursor's line on screen, with `▲` and `▼` on the border when lines are hidden above or below. Long lines scroll sideways, all lines by the same amount, with `◂` and `▸` marking hidden text. Escape closes the overlay.
__Output__: Defaults to Markdown body. Can be overridden to frontmatter.
__Callout wrapping__: When `callout = "note"` (or any Obsidian callout type) is set, the body output is automatically wrapped in blockquote callout syntax. This applies in both create mode (`partition_fields`) and append mode (template `{{field}}` substitution). Every line of the value gets `> `, and a blank line between paragraphs is written as `> ` so the callout does not end at the gap. `\r\n` line endings are treated like `\n`, and a single trailing newline is dropped.

```toml
[[modules.me.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"
callout = "tip"
```

Produces:

```markdown
> [!tip]
> First paragraph, line one
> First paragraph, line two
> 
> Second paragraph
```

__Template-line bridging__: A field without its own `callout` can still land in a callout through `append_template`, as the shipped `me` module does with `"#### {{time}}\n> [!{{callout}}] {{title}}\n> {{body}}"`. When a multi-line value is substituted onto a template line that starts with `>`, every continuation line gets `> ` and blank lines become `> `, the same lines the field-level wrapping above produces. A plain blockquote line such as `> {{body}}` bridges too, with or without a `[!type]` opener. The check runs per occurrence, so a placeholder used on a `>` line and again on an unprefixed line is bridged only on the `>` line. Lines that do not start with `>`, such as `"- [ ] {{body}}"`, get the value verbatim, and a multi-line value there still spills past the first line.

__Runtime cycling__: When a textarea field has `callout` configured, Left/Right arrow keys cycle through callout types while the editor overlay is closed. The `[!type]` label is shown on the field row. The selected type overrides the config default for that entry only.

Available callout types: `note`, `info`, `todo`, `tip`, `success`, `question`, `warning`, `failure`, `danger`, `bug`, `example`, `quote`.

## `number`

Numeric input. Restricts keyboard input to digits, `.`, and `-`.

```toml
[[modules.coffee.fields]]
name = "rating"
field_type = "number"
prompt = "Rating (1-5)"
default = "3"
```

__TUI__: Inline text input, filtered to numeric characters only.
__Output__: Depends on the write mode.

- `create` modules write a bare YAML number, normalized the way update mode writes one: `rating: 4`, `dose_g: 15.5`. Integral values drop the `.0`, so a typed `18.0` is written `18`, and `1e3` is written `1000`, `007` is written `7`, and `" 12 "` from `pour serve` is written `12`. `inf` and `NaN` pass the submit check but stay quoted, since YAML reads them bare as strings. This holds for the TUI and for `pour serve` captures alike, since both call the same create writer. Notes created before Pour 1.3.0 hold the quoted form (`rating: "4"`), and Pour never rewrites them. See [[Data-and-Text]] for why frontmatter is normalized and body text is not.
- `update` modules write a bare YAML number: `rating: 4`. Integral values drop the `.0`.
- `append` modules substitute the value into the template text exactly as typed.

Two related cases: `number` cells in a `composite_array`'s frontmatter rows are written bare and normalized the same way, while its Markdown table in the body keeps them as typed (`18.0` stays `18.0`). `number` fields in a `[templates.<name>]` sub-form are written bare and normalized like create-mode fields, in the note autocreate writes and in each restock. Template fields have no submit check, so a value that isn't a finite number reaches the writer and is written as text, as before: `about 250` and `1-2` as plain strings, and `inf` or `NaN` quoted, since YAML reads those bare as strings.
__Validation__: Non-numeric characters are rejected as you type. On submit, a non-empty value must also parse as a number (`1-2` or `.` fails), in the TUI and over `pour serve` (`invalid_number`).

## `static_select`

Dropdown with hardcoded options defined in config.

```toml
[[modules.coffee.fields]]
name = "brew_method"
field_type = "static_select"
prompt = "Brew method"
options = ["V60", "AeroPress", "Espresso", "French Press"]
```

__TUI__: Enter toggles a dropdown overlay, directly below the field's row. When fewer than three options (or the whole list, if shorter) fit under the row, it opens above the row instead, so the row and any typed search text stay visible. That count is taken from the full option list, not the search results, so typing or deleting search text never moves the dropdown to the other side of the row. The `+ Create` box shown when a search matches nothing opens on the same side as the dropdown. Up/Down cycles options while open. A list longer than its box scrolls to keep the selected option in view, with `▲`/`▼` at its right when options are hidden above or below. Enter again confirms selection. The selected value is shown inline when the dropdown is closed.
__Output__: Selected string written to frontmatter. If `wikilink = true`, the value is wrapped in `[[...]]` before output (e.g. `roaster: "[[Onyx]]"`), creating an Obsidian backlink to the named note.
__Extensible options__: With `allow_create = true`, a novel value typed into the open dropdown is accepted on Enter, appended to the in-memory options list, and persisted back to the field's `options` array in `config.toml`. Fields without `allow_create` remain locked to the configured options.
__Validation__: `options` must be present and non-empty. Config load fails otherwise. `allow_create` is only valid on `static_select` and `dynamic_select` fields.

## `dynamic_select`

Dropdown populated from vault directory contents at runtime via [[The-3-Tier-Data-Fallback|the 3-tier fallback pipeline]]. With `allow_create = true`, novel values trigger [[Inline-Note-Creation|inline note creation]] back into the vault.

```toml
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"
```

__TUI__: Same dropdown interaction as `static_select`. Options are populated via the 3-tier fallback: a directory listing over the active transport (API or filesystem scan), then the JSON cache (`~/.pour/cache/state.json`), then freetext input. Options are the stems of the folder's `.md` notes; subfolders and other files are skipped. A listing that succeeds with no notes is an empty dropdown, not a cue to read the cache; the cache answers only when the listing errors (missing folder, unreachable API).

When `allow_create = true`, the user can type characters directly into the field to filter the dropdown options (case-insensitive substring match). If typing produces no matching options, `Enter` accepts the typed text as a novel value. `Backspace` trims the typed text. `Esc` clears the search buffer before closing the dropdown. Navigating away (Tab/Shift-Tab) discards any unsaved search text.

__Output__: Selected (or typed) string written to frontmatter. If `wikilink = true`, the value is wrapped in `[[...]]` before output.
__Validation__: `source` must be present and must be a vault-relative path (no absolute, drive-qualified, UNC, or `..` traversal paths). Config load fails otherwise. `allow_create` is only valid on `dynamic_select` and `static_select`; using it on any other field type fails config validation.
__Source path__: Relative to the vault root. Example: `"Coffee/Beans"` resolves to `<vault_base_path>/Coffee/Beans/`.

### Auto-create Behavior

When `allow_create = true` and the submitted value is not in the existing options list (case-insensitive), Pour automatically creates a note at `{source}/{sanitized_value}.md` before writing the module output.

__Without `create_template`__ — a bare stub note is created:

```markdown
---
date: YYYY-MM-DD
---
```

__With `create_template`__ — a sub-form overlay appears in the TUI, prompting the user to fill in the template's fields. The created note gets full frontmatter from the template. See [[#Template-Driven Creation]] below.

The filename is sanitized: characters invalid on any platform (`:`  `?`  `*`  `<`  `>`  `|`  `"`  `\`  `/`) and control characters (a tab, a pasted newline) are replaced with `-`, consecutive dashes are collapsed, and leading dashes and any trailing run of `.`, spaces and dashes are trimmed, so `Ethiopia.` creates `Ethiopia.md`. Windows reserved device names (`CON`, `NUL`, `COM1`–`COM9`, etc.) are rejected with or without an extension, judged on the text before the first `.` and ignoring case: `CON.txt` is refused, `Console.txt` and `COM10` are not. If the value sanitizes to an empty or reserved string, auto-creation is skipped and a one-line note is printed to stderr after the TUI exits. A value that is already in the options list as typed is never checked this way, so selecting an existing `CON.txt` creates nothing and prints nothing. A module `path` cleans the filename part of its rendered path with fewer of these rules. There `/` and `\` separate folders, a leading or trailing `-` stays, only `.` and spaces at the very end of the filename are dropped, after the `.md` when the path has one, and a device name fails the write instead of being skipped. See the `path` row in [[#Module Config Keys]].

The new entry is appended to the in-memory cache so the next dropdown opens with the value available immediately. Creation is best-effort — a transport failure is logged to stderr but does not block form submission.

A bare stub never replaces a note, over the API or the filesystem. The options list can be stale: the TUI checks the options it loaded when the form opened, and `pour serve` can answer from the cache. So Pour checks the vault for `{source}/{sanitized_value}.md` right before it writes. If a note is already there, no stub is written and the failure is reported like any other: the capture still saves, the TUI summary lists no auto-created note, and `pour: auto-create failed for '<path>': a note already exists at <path>` prints to stderr after the TUI exits. On `pour serve` the 201 carries an `autocreate_failed` warning with that message, and the PWA shows "Saved, but note creation for '<field>' failed".

__Archived names.__ When the field's `create_template` has an [[#Archive Table|archive table]], a value missing from the listing is checked against the archive folder before Pour creates anything. The folder is `{source}/{archive.folder}/`, read through the active transport, and the match follows the same rule as the listing: case and surrounding spaces don't count, and the sanitized filename counts too. Nothing is created for a match:

- In the TUI, pressing `Enter` on the typed value opens a prompt instead of the sub-form, in a terminal of any size: `r` restock, `o` use once, `Esc` cancel. The same prompt opens on `Enter` over an archived option listed with `Ctrl+E` (see [[#Archive Table]]), with no further request. `o` fills the field with the archived note's name as the folder lists it and changes nothing in the vault. `r` opens the restock form and moves the note back to the shelf (see [[#Archive Table]]). `Esc` leaves the field and the typed text as they were. A value that reaches submit without the dropdown, from a preset for instance, is checked there and linked as a use once without asking, and the summary reads `'<name>' is archived; linked without restocking`.
- On `pour serve`, a match is linked as a use once. The capture saves with the value as submitted, `auto_created` has no entry for the field, and the 201 carries a warning with code `option_archived` and the field's name. This is decided before `auto_create_inputs` are required, so a submit without them still links. Inputs that are sent are still validated.

A missing archive folder, or a 404 over the API, means nothing is archived. Any other failure to read it, such as a network error, a 5xx or a permission error, means Pour can't rule out a duplicate, so it creates nothing. In the TUI the error shows on the status line and the typed text stays in the field's search, or at submit the summary shows it and the capture still saves. On `pour serve` the capture saves with an `autocreate_failed` warning. The archive folder is never read when a form opens, only when a value would otherwise be novel or on `Ctrl+E`, and a field without an archive table sends no extra request.

Known limit: a template whose `path` routes notes into subfolders (`Brewers/{{category}}/{{name}}.md`) keeps one archive folder per subfolder, such as `Brewers/Pour Over/archive/`. The check reads only `{source}/{archive.folder}/`, so a name archived in a subfolder's archive still counts as novel and gets a new note.

### Combined Example (Bare Stub)

```toml
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"
allow_create = true
wikilink = true
```

With this config, selecting or typing `"Ethiopia Guji"` writes `bean: "[[Ethiopia Guji]]"` to frontmatter and, if the value is novel, creates `Coffee/Beans/Ethiopia Guji.md` with a `date` frontmatter entry.

### Template-Driven Creation

When `create_template` references a `[templates.<name>]` section, novel values trigger a __sub-form overlay__ instead of creating a bare stub. This lets you capture structured metadata for the new note without leaving the TUI.

#### Flow

1. User types a value that doesn't match any existing option.
2. The sub-form overlay appears with the template's fields (text, number, static_select).
3. User fills in the fields. `Tab`/`Shift+Tab` navigates, `Enter` on the submit button creates the note.
4. Pour writes the note with full YAML frontmatter: `date`, `name` (the typed value), and all template fields.
5. If `post_create_command` is set and the API is connected, the Obsidian command fires (e.g. Templater processes the new file to add body content).
6. The parent form field is populated with the new value.

`Esc` cancels the sub-form without creating anything. If the terminal is too small for the overlay (< 10 rows or < 30 cols), Pour falls back to bare stub creation. If the terminal shrinks below that while the overlay is open, the overlay shrinks with it rather than disappearing: the rows scroll to keep the active one on screen, and the key hints shorten to `Esc cancel  Enter submit`.

#### Combined Example (Template + Command Hook)

```toml
# Field references the template
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "02 - Areas/204 - Cooking/Coffee/Beans"
allow_create = true
wikilink = true
create_template = "bean"
post_create_command = "templater:run"

# Template defines the sub-form fields and output path
[templates.bean]
path = "02 - Areas/204 - Cooking/Coffee/Beans/{{name}}.md"

[[templates.bean.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"

[[templates.bean.fields]]
name = "origin"
field_type = "static_select"
prompt = "Origin"
options = ["Ethiopia", "Colombia", "Guatemala", "Kenya", "Brazil", "Yemen", "Blend"]

[[templates.bean.fields]]
name = "process"
field_type = "static_select"
prompt = "Process"
options = ["Washed", "Natural", "Honey", "Anaerobic", "Wet Hulled"]
default = "Washed"

[[templates.bean.fields]]
name = "roast_level"
field_type = "static_select"
prompt = "Roast level"
options = ["Light", "Light-Medium", "Medium", "Medium-Dark", "Dark"]
default = "Light"

[[templates.bean.fields]]
name = "bag_weight_g"
field_type = "number"
prompt = "Bag weight (g)"
default = "250"
```

Typing `"Ethiopia Guji"` opens the sub-form. After filling in roaster, origin, etc., Pour creates `Beans/Ethiopia Guji.md`:

```markdown
---
date: 2026-04-02
name: Ethiopia Guji
roaster: Onyx
origin: Ethiopia
process: Washed
roast_level: Light
bag_weight_g: 250
---
```

The `number` value comes out bare and normalized, as it does for create-mode `number` fields (see [[#`number`]]). `name` is always text, so a note named `2026` or `true` gets `name: "2026"` or `name: "true"`.

If the template has an [[#Archive Table|archive table]], the note also starts with its log. The status key holds the `shelf` value, the count key holds `1`, and `last_added` holds the same date as `date`. Below the frontmatter come the log heading, the header row and one open row: `added` is that date, each restock column holds the field's value as typed or else its `default`, and `removed` is blank. The cell keeps the value as typed while the frontmatter key holds its normalized form, so a `number` field typed `18.0` reads `18.0` in the cell and `18` in the key: the log is text for people, the key is data (see [[Data-and-Text]]). A restock field with neither gets a blank cell and no key. The TUI and `pour serve` write the same bytes.

Then `post_create_command` fires `templater:run`, which can add body content (brew log table, tasting notes section, metadata) via an Obsidian Templater template.

## `toggle`

A boolean property. Valid in __any__ write mode — a general primitive, not a habit-only type.

```toml
[[modules.habit.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"
```

__TUI__: Renders as `[x]` / `[ ]`; __space__ flips it, and the footer says so (`space flip`) whenever the row is focused. Typing does nothing — there is no text buffer. On an `update` module the checkbox is seeded from the note's current value when the form opens. If the note holds something that is *not* a boolean word (a hand-edit, a value from before the field existed), the field is left unseeded and renders `[?]`: pour will not guess `false` on your behalf, and an unflipped `[?]` is skipped on submit so the note's value survives.
__One-shot__: `pour habit cannabis` sets `true`; `pour habit cannabis false` (or `off`) clears it. Also accepts `on`/`yes`/`1` and `no`/`0`.
__Output__: A bare YAML boolean, never `"true"`, on an `update` module and on a `create` module alike: `cannabis: true`. A token such as `yes`, `on` or `1` that `pour serve` accepts is written as the boolean it means, so `yes` lands as `true`. Notes created before Pour 1.3.0 hold `cannabis: "true"`, and Pour never rewrites them (see [[Data-and-Text]]).

## `counter`

A number that __accumulates__. Valid in any write mode, but only meaningful over time on an `update` module.

```toml
[[modules.habit.fields]]
name = "water"
field_type = "counter"
prompt = "Water"
unit = "oz"        # display only, never written to YAML
goal = 96          # reach-target; progress renders as 64/96 oz
```

__Semantics__ (`update` mode):

- `pour habit water 16` → read the current value, __add__ 16, write.
- `pour habit water =160` → __set__ it. The fat-finger correction.
- A missing key, an empty value, and an explicit `null`/`~` all read as `0`, so a template's `water: null` ("untouched today") stays meaningfully distinct from an explicit `0` in the note.
- A non-numeric current value (`water: lots`) is an __error__, not a silent reset — incrementing it would destroy what is there.
- Values parse as `f64`; integral results emit bare (`64`, not `64.0`).
- A __blank__ counter on a submitted form means "no change", not "set to zero".

__TUI__: Inline input filtered to digits, `.`, `-`, and `=`. The footer spells out which is which (`0-9 add`, `= set`) whenever the row is focused, since a bare number and an `=`-prefixed one do opposite things. On an `update` module the row also shows the note's current state — `now 64/96 oz` — read once when the form opens. A failed or slow read renders `now —/96 oz` rather than blocking the form.
__Echo__: every write echoes the resulting state, `water: 64/96 oz`, which is simultaneously the confirmation, the correction prompt, and the progress display.
__Output__: A bare YAML number on an `update` module and on a `create` module alike. A create has no prior value to read, so `16` and `=16` both write `water: 16`, and `-8` writes `water: -8`. The count is normalized as a `number` is (`2.50` is written `2.5`), and a blank counter writes no key. Notes created before Pour 1.3.0 hold `water: "16"`, and Pour never rewrites them (see [[Data-and-Text]]).

> [!note] Reserved for v2
> `limit` and `limit_period` are reserved on `counter` for periodic stay-under targets (the inverse of `goal`). They are __not implemented__ — nothing reads them today.

## `composite_array`

Tabular data entry with multiple columns (sub-fields). With the default `frontmatter` target it is written twice: as a YAML array of objects in frontmatter and as a Markdown table in the body. With `target = "body"` only the table is written.

```toml
[[modules.recipe.fields]]
name = "ingredients"
field_type = "composite_array"
prompt = "Ingredients"

[[modules.recipe.fields.sub_fields]]
name = "item"
field_type = "text"
prompt = "Item"

[[modules.recipe.fields.sub_fields]]
name = "amount"
field_type = "number"
prompt = "Amount"

[[modules.recipe.fields.sub_fields]]
name = "unit"
field_type = "static_select"
prompt = "Unit"
options = ["g", "ml", "oz", "cups", "tbsp", "tsp"]
```

__TUI__: Enter opens a bordered table editor overlay directly below the field's row, filling the space there up to 14 rows, or 15 when it shows a preset name or status. With fewer than 5 rows free under the row, it opens above the row instead and fills the space there, so the row stays visible. Navigate cells with arrow keys. Tab advances to next cell. Enter inserts a new row below the current one, and Delete removes the current row. Space cycles a `static_select` cell. Escape closes the overlay. Empty rows are stripped on output. Inside the overlay, `Ctrl+S` saves the current rows as a per-field preset, `Ctrl+L` opens a picker over saved presets, and `Ctrl+P` cycles through them in place. On the field's row with the overlay closed, bare `s`, `l` and `p` do the same without opening it. See "Per-field presets" below. Letters type into text cells, `s`, `l` and `p` included.
__Output (frontmatter)__: Serialized as a YAML array of objects. Number sub-fields are written as bare YAML numbers, normalized as a `number` field is (`18.0` is written `18`), with `inf` and `NaN` quoted. The body table keeps each cell as typed. Other cells follow the text quoting rules, so plain words stay bare.

```yaml
ingredients:
  - item: flour
    amount: 200
    unit: g
  - item: milk
    amount: 250
    unit: ml
```

__Output (body)__: Rendered as a Markdown table.
__Validation__: `sub_fields` must be present and non-empty. Sub-field names must be unique. `static_select` sub-fields must have non-empty `options`.

### Per-field Presets

Composite-array fields support saved row-set presets so high-friction inputs (recipes, pressure profiles, ingredient lists) can be replayed with a single keypress. Presets are scoped per `module.field` — `coffee.recipe` and `coffee.pressure_profile` have independent lists.

__Storage__: `~/.pour/field_presets.json` (or `$POUR_HOME/field_presets.json`). User-curated, atomic-replaced on save, separate from module-level `presets.json`.

__Keys__: the same three actions have two ways in. On the field's own form row with the overlay closed they are bare letters and act without opening the overlay. Inside the overlay, where letters type into cells, they are Ctrl chords. The bare letters come first for the same reason the callout title key is bare `t`: some terminals and multiplexers take Ctrl chords before pour sees them (stock zellij takes `Ctrl+P` and `Ctrl+S`).

| Row, overlay closed | Inside the overlay | Action |
|---|---|---|
| `s` | `Ctrl+S` | Save current rows as a named preset. Opens a name + description prompt. Empty tables are rejected with a status message. |
| `l` | `Ctrl+L` | Open the load picker. Up/Down navigate, Enter applies, `Ctrl+D` deletes, Esc cancels. |
| `p` | `Ctrl+P` | Quick-cycle to the next saved preset. Wraps; no modal. |

On the field's row, `Ctrl+S` and `Ctrl+P` keep their form-level meaning (save the form as a preset, open the `preset_axes` picker), so only the bare letters reach the table's presets there.

__Apply behaviour__: Always replaces all existing rows silently — no confirmation prompt. Once a preset has been applied or saved, `from preset: <name>` shows as a subtitle in the composite overlay, and after the row's value while the overlay is closed. It names the preset the rows were loaded from or last saved as, not a promise that they still match: it stays after you edit, add or drop rows. `s` / `Ctrl+S` prefill that name, `l` / `Ctrl+L` preselect it, and `p` / `Ctrl+P` cycle to the preset after it. Deleting that preset removes the marker.

__Schema drift__: If `sub_fields` changed since the preset was saved (column added or removed), each saved row is right-padded with empty strings or truncated to match the current sub-field count on apply. The status line reads "preset shape adjusted to current schema" so the change is visible; the on-disk preset is not rewritten. Re-save with `s` on the row, or `Ctrl+S` in the overlay, to clean it up. Status messages show in the overlay, or after the row's value when the overlay is closed.

### PWA Overlay Rendering

The PWA sub-form overlay (shipped in Phase 2, closed 2026-04-27) renders template fields using the same field-type contract defined in this document. __Overlay rendering does not change any field-type semantics__: `text` and `number` fields render as standard inputs; `static_select` fields render as inline-cycling controls (◂ ▸ chevrons) instead of a `<select>` element (PWA-only, no `<select>` in overlays per UX convention). The `dynamic_select` and `composite_array` types are not permitted as template fields (§7.4 already restricts templates to `text | number | static_select`). Output targets, required semantics, and default-value behavior are identical to the TUI sub-form overlay.

### Template Fields and `allow_create`

Template fields (`[[templates.<name>.fields]]`) support `allow_create = true` on `static_select` fields only. When set, typing a novel value in the sub-form is accepted; after the templated note is written successfully, the new value is appended to the template field's `options` array in `config.toml` so it appears next session. The restock overlay (see [[#Archive Table]]) does the same once a restock writes its new row. A restock that is refused, that moves the note without writing the row, or that can't tell whether the row was written, adds nothing. Without `allow_create`, the sub-form static_select remains locked to the configured cycle of options.

### Sub-field Types

Sub-fields support a restricted set of types — no nesting or dynamic data:

| Sub-field type | Description |
|---------------|-------------|
| `text` | Free text cell |
| `number` | Numeric cell (digits, `.`, `-` only) |
| `static_select` | Dropdown cell with `options` |

---

## Module-Level Config Keys

These keys are set on the module itself, not on individual fields:

| Key | Type | Required | Description |
|-----|------|----------|-------------|
| `mode` | string | yes | `"create"` (new file per entry; the write fails if a note is already at the path), `"append"` (add to existing note), or `"update"` (mutate frontmatter keys on an existing note — see [[#`update` mode]]) |
| `path` | string | yes | Vault-relative output path. Supports strftime tokens: `%Y`, `%m`, `%d`, `%H`, `%M`, `%S`. `%%` is a literal `%`, and a `%` that starts no chrono specifier stays a literal `%`. `%j`, `%q` and a padding modifier before a number (`%-d`) expand. `\` separates folders as `/` does, and a folder name can't start with `%.f`, `%.3f`, `%.6f` or `%.9f`. See the `path` row in [[#Module Config Keys]]. |
| `fields` | array | yes | At least one field definition |
| `display_name` | string | no | Human-readable name shown in the dashboard (defaults to module key) |
| `append_under_header` | string | conditional | Required when `mode = "append"`. The Markdown heading to append under |
| `append_template` | string | no | Template for append-mode content. Supports `{{time}}`, `{{date}}`, `{{callout}}`, and field name placeholders. A multi-line value on a line that starts with `>` gets `> ` on every continuation line, so `> {{body}}` keeps a multi-paragraph body inside the callout |
| `callout_type` | string | no | Obsidian callout type (e.g. `"note"`, `"tip"`). Resolved as `{{callout}}` in `append_template` |
| `icon` | string | no | Unicode emoji shown in the TUI dashboard and written to frontmatter in create-mode output |
| `daily_link` | boolean | no | When `true`, create-mode output includes a `daily` frontmatter key linking to today's daily note, named with `[vault].date_format` (default `%Y%m%d`): `daily: "[[20260405]]"` |
| `append_shallow` | boolean | no | When `true` (append mode only), treats any subsequent heading as a section boundary — prevents sub-headings from being absorbed into the append target |
| `mobile_visible` | boolean | no | When `false`, this module is hidden from the mobile PWA (`/api/v1/config` omits it entirely). Defaults to `true`. Togglable from the module configure screen. |
| `base_path` | string | no | Per-module root override. When set, this module's `path` resolves against it instead of `[vault].base_path`. __Absolute only — `~` is not expanded__ (Pour expands it nowhere). Absent → the vault, exactly as before. See [[#Per-module root (`base_path`)]]. |
| `[modules.<name>.platform]` | table | no | Per-OS overrides for this module's `base_path`, keyed by `std::env::consts::OS` (`linux`, `macos`, `windows`). Mirrors `[vault.platform]`. |
| `[modules.<name>.frontmatter]` | table | no | Static key→value frontmatter merged into __create__-mode output. Arrays render as YAML block sequences; scalars as scalars. __No token interpolation__ — values are emitted literally. See [[#Static module frontmatter]]. |
| `frontmatter_date_format` | string | no | strftime format for the auto-injected create-mode `date` key. Absent → `%Y-%m-%d`. Per-module only; there is no global equivalent. Create mode only. A value chrono can't format, such as `%:x` or a trailing `%`, fails the whole config at load, and the error names the module. |
| `post_write_shell` | string | no | Shell command run after a successful write. Only the tokens in [[#`post_write_shell`]] may be interpolated; anything else is rejected at load. |
| `post_write_shell_on_serve` | boolean | no | Whether `post_write_shell` also fires for captures submitted over the LAN (`pour serve`). __Defaults to `false`.__ Requires `post_write_shell`. |

## `update` Mode

`update` resolves `path` (strftime-templated, like `append`) to an __existing__ note and merges only the frontmatter keys named by the module's fields. The body is never touched, key order and quoting survive byte-for-byte, and no key outside the field list is rewritten.

```toml
[modules.habit]
mode = "update"
path = "06 - Periodic/00 - Daily/%Y%m%d.md"
display_name = "Habits"
icon = "🌱"

[[modules.habit.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"
```

__Transports.__ Over the API, one `PATCH /vault/{path}` per key with `Operation: replace`, `Target-Type: frontmatter`, `Target: <key>` — Obsidian's own metadata layer does the mutation, so pour never re-emits YAML. Over the filesystem it is a guarded surgical edit: capture mtime → read → replace exactly one line → re-verify mtime → atomic rename. The stat comes __before__ the read deliberately, so a concurrent save that lands while pour is reading is caught as well. A mismatch aborts __without writing__. An API too old to serve the PATCH degrades to the filesystem path rather than failing the capture.

__Multi-key writes are not atomic.__ The patch operation is single-key on both transports, so a module with two live fields writes two keys in sequence. Every *value* error (a bad token, a non-numeric current value) is raised before the first byte is written; only a transport failure — a concurrent save landing between the two patches, or I/O — can strike mid-write. When one does, the keys that already landed stay landed and the error names them, so a retry is an informed choice rather than a blind double-count.

__Missing note.__ Pour __never fabricates a daily note__ — the template owns that shape. Over the API it fires the `daily-notes` command and retries the read once; over the filesystem it fails loudly with an actionable message.

__Missing key.__ If the note exists but the key doesn't (a stale template), the key is inserted into the existing frontmatter block, the capture succeeds, and a one-line notice tells you the template needs updating. Capture-first: refusing to log because a template drifted is exactly the friction pour exists to kill.

__A note with no frontmatter block at all__ is an error on both transports. Pour mutates properties; it does not restructure notes.

__Keys rejected on `update` modules__, because they belong to another mode and silently ignoring them would be a trap: `append_under_header`, `append_template`, `append_shallow`, `daily_link`, `frontmatter_date_format`, `[modules.<n>.frontmatter]`, plus any field that is `composite_array`, `list = true`, or targets the body.

### One-shot Capture

```
pour <module> <field> [value]      # no TUI, write, echo, exit 0
```

```
$ pour habit water 16
water: 64/96 oz · ✓ 20260805.md

$ pour habit cannabis
cannabis: true · ✓ 20260805.md
```

`pour <module>` with no field argument opens the TUI form exactly as before. Unknown module, unknown field, or a bad value token exits non-zero with an actionable message *before* the vault is touched. v1 wires the grammar for `toggle`/`counter` fields on `update` modules only; text-bearing one-shots (`pour me "thought"`) are deferred.

## Per-module Root (`base_path`)

By default every module writes under `[vault].base_path`. A module that sets its own `base_path` writes somewhere else entirely — useful when a capture target is genuinely not part of the vault (e.g. an agent inbox kept in a different git repo).

Resolution order, first match wins:

```
[modules.<name>.platform][OS]  →  [modules.<name>].base_path  →  [vault.platform][OS]  →  [vault].base_path
```

```toml
[modules.inbox]
mode = "create"
base_path = "/home/user/notes-repo"    # absolute; `~` is NOT expanded
path = "inbox/%Y%m%d-%H%M%S{{slug}}.md"

# Optional: same logical root, different mount per machine.
[modules.inbox.platform]
windows = "C:\\Users\\user\\notes-repo"
```

Notes and limits:

- __`path` stays root-relative.__ The override moves the root; it does not relax any guard. Absolute paths, drive letters, UNC paths, and `..` traversal are still rejected — now against the module's root.
- __Always filesystem transport.__ The Obsidian Local REST API can only address notes inside the vault it serves, so a root-overriding module bypasses the API even when it is connected. The TUI summary and the `/api/v1/submit` response both report `FileSystem` for these captures — truthfully, not as a fallback.
- __Known limit:__ a `dynamic_select` `source` on a root-overriding module still resolves against the __vault__, not the module root. Reads and auto-creates stay consistent with each other; only the module's own note is redirected.
- Windows-style and Unix-style absolute paths both validate on every OS — one `config.toml` is meant to describe every machine.

## Static Module Frontmatter

`[modules.<name>.frontmatter]` holds keys that are a property of the *module* rather than of the capture:

```toml
[modules.inbox.frontmatter]
tags = ["inbox", "capture"]
cssclasses = ["poured"]
author = "sam"
```

```yaml
---
date: 2026-07-16T14:32
kind: musing
author: sam
cssclasses:
  - poured
tags:
  - inbox
  - capture
---
```

- __Arrays always become block sequences__, even single-element ones. This is *not* the `list = true` path, which only splits a comma-joined string and would render `tags = ["inbox"]` as the scalar `tags: inbox`.
- __Values are literal.__ There is no token interpolation here, deliberately — it is static config, not a template.
- __Emitted after captured fields__, in alphabetical key order (stable across runs).
- __The capture wins on collision.__ A static whose key matches a captured field (or the injected `icon`/`daily`) is skipped — a static is a default, not an override.
- __Create mode only.__ Append mode has no frontmatter block; setting it there is a validation error rather than a silent no-op.
- `date` is rejected as a static key — use `frontmatter_date_format` to change its shape.

> [!warning] TOML ordering
> Every plain module key (`path`, `post_write_shell`, …) must appear __before__ `[modules.<name>.frontmatter]` and `[modules.<name>.platform]`. Once a sub-table header is opened, following bare keys belong to *it* — a `post_write_shell` written after `[modules.inbox.frontmatter]` silently becomes a frontmatter entry instead of a hook, with no error.

## `post_write_shell`

An optional command run after a successful write — the step that turns a local file into something delivered (committed and pushed, synced, indexed).

```toml
[modules.inbox]
post_write_shell = "git add '{{rel_path}}' && git commit -q -m 'capture: {{slug_or_time}}' -- '{{rel_path}}' && git push -q"
# post_write_shell_on_serve = true   # default false
```

__Tokens — this list is exhaustive:__

| Token | Value |
|---|---|
| `{{base_path}}` | the module's resolved root (the vault path when the module sets no `base_path`) |
| `{{rel_path}}` | written file, relative to `base_path` |
| `{{abs_path}}` | written file, absolute: `base_path` and `rel_path` joined with `/` on every OS |
| `{{slug}}` | kebab-cased `title` field, dash-prefixed (`-my-title`); empty when untitled |
| `{{slug_or_time}}` | bare slug (`my-title`), or a `%Y%m%d-%H%M%S` timestamp when untitled |

__Any other token — including `{{field_name}}` and `{{title}}` — is rejected at config-load time__, not silently stripped (contrast `path`, where unknown placeholders *are* stripped). Token spelling is exact: `{{ slug }}` is an error, not a synonym for `{{slug}}`.

Semantics:

- __Working directory is `base_path`__ — so `git add <rel_path>` needs no `git -C`.
- Runs through the OS shell (`sh -c` / `cmd /C`), so `&&` and pipelines work.
- __Best-effort, never fatal.__ The note is on disk before the hook runs. A non-zero exit, a spawn failure, or a 30s timeout surfaces as a warning (TUI summary message, or a `post_write_shell_failed` warning on the 201) — the capture is never lost.
- The child gets __null stdin and piped stdout/stderr__: a command that prompts fails fast instead of hanging behind the TUI, and its output cannot corrupt the terminal.
- __`post_write_shell_on_serve` defaults to `false`.__ A LAN capture does not run commands unless the module opts in. (The wire DTO cannot carry config keys at all, so this is a second gate, not the only one.)
- One-shot capture (`pour <module> <field> [value]`) never runs the hook. Only TUI saves and, when opted in, `pour serve` captures do.

> [!danger] This is arbitrary command execution from config
> It is safe to interpolate without quoting __only because no token can carry raw user text__ — the slug is `[a-z0-9-]` by construction. If a hook ever needs a token that *can* carry user text, that is the trigger to move to argv-style execution, __not__ to extend the token list. Note also that a hook which auto-commits and pushes makes a bad capture public history.

## `{{slug}}` In `path`

`{{slug}}` and `{{slug_or_time}}` are __special__ path tokens (like `{{date}}` and `{{time}}`), derived from the module's `title` field:

```
title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "")
```

- Runs of non-`[a-z0-9]` collapse to a single `-`; leading/trailing dashes are trimmed. __All non-ASCII is dropped__ — `café` → `caf` — matching the Obsidian Templater's JS exactly, so hand-authored and poured notes land on the same name.
- `{{slug}}` is dash-*prefixed* so `%Y%m%d-%H%M%S{{slug}}.md` reads `20260716-143255-my-title.md` when titled and `20260716-143255.md` when not.
- A field literally named `slug` is shadowed by the token (as a field named `date` already is).
- __Use `%S` in an untitled-capable path.__ Two untitled captures in the same minute collide, and a collision is a hard error that discards the entry just typed — not a silent overwrite. This holds on both transports: Pour checks the path before it writes, over the API as over the filesystem.

## Top-Level Config Keys

| Key | Type | Description |
|-----|------|-------------|
| `config_version` | string | Optional semver string declaring the config schema version. Defaults to `"0.1.0"` when absent. Current version: `"0.5.0"`. It must be `major.minor.patch` with numeric segments and no leading zeros. A config newer than the build is rejected at load with an "update Pour" message. While the major is `0`, the minor decides that, so a `0.6.0` config fails on a `0.5.0` build. Older versions always load. The schema version is separate from the app version in `Cargo.toml`. |
| `[vault].base_path` | string | Absolute path to the Obsidian vault root |
| `[vault.platform]` | table | Per-OS overrides for `base_path`, keyed by `std::env::consts::OS` (`linux`, `macos`, `windows`). A key matching the running OS wins; otherwise `base_path` is used. Every value must be absolute, as `base_path` must. |
| `[vault].api_port` | integer | REST API port (default: `27124`) |
| `[vault].api_key` | string | Bearer token for API auth (overridden by `POUR_API_KEY` env var). Prefer `~/.pour/secrets.toml` over storing here. |
| `[vault].date_format` | string | strftime format string used to expand the `{{date}}` placeholder in module `path` values. Also names the `daily_link` target and the file pour generates when a create-mode `path` has no extension. Defaults to `"%Y%m%d"` when absent. Example: `"%Y-%m-%d"` produces `2026-04-21`. It does not apply to `append_template`, where `{{date}}` is always `%Y-%m-%d`. A value chrono can't format, such as `%:x` or a trailing `%`, fails at load. |
| `module_order` | string[] | Optional dashboard display ordering. Modules not listed appear alphabetically after listed ones |
| `[sound].on_save` | boolean | Play one short synthesized tone when a TUI capture saves (the summary reads `▽ saved`). Default `false`, and when off pour opens no audio device. Never plays on `! error`, for one-shot capture, or for `pour serve`. Saves during a tone queue and play in turn. If playback fails (no output device, an SSH session), a one-line status toast says so and the capture is unaffected. That toast shows at most once per session and never replaces another toast. |

### `[sound]` Example

```toml
[sound]
on_save = true
```

It's a table rather than a bare key because of where TOML puts things. A top-level `sound_on_save = true` appended to the end of `config.toml` would land inside whichever table came last and be silently ignored. A `[sound]` table can go anywhere in the file.

### `date_format` Example

`date_format` controls what `{{date}}` resolves to in a module `path`. It does not affect strftime tokens (`%Y`, `%m`, `%d`) — those always expand using the standard strftime rules. In `append_template`, `{{date}}` ignores `date_format` and is always `%Y-%m-%d`; write strftime tokens in the template if you want another shape.

```toml
[vault]
base_path = "/path/to/vault"
date_format = "%Y-%m-%d"   # {{date}} → "2026-04-21" (default: "%Y%m%d" → "20260421")
```

Use `{{date}}` in a path:

```toml
[modules.note]
mode = "create"
path = "Notes/%Y/%m/{{date}}-{{title}}.md"

[modules.journal]
mode = "append"
path = "Daily/{{date}}.md"
append_template = "- {{time}} | {{body}}"   # {{date}} here would be %Y-%m-%d
```

`date_format` is editable from the dashboard via vault settings (`v` → date_format field). The configure screen refuses to save a value chrono can't format. The status line names Date Format and the value, and Pour writes neither `config.toml` nor `secrets.toml`.

## Templates

Templates define the note structure created when a `dynamic_select` field with `create_template` triggers inline creation. Each `[templates.<name>]` block specifies the output path and a set of fields that appear in a sub-form overlay.

### Template Config Keys

| Key | Type | Required | Description |
|-----|------|----------|-------------|
| `path` | string | yes | Vault-relative output path for the created note. Must contain `{{name}}` (replaced with the user's typed value). Any template field's name works as a token too: `Brewers/{{category}}/{{name}}.md` files the note under the `category` the user picked. Supports strftime tokens (`%Y`, `%m`, `%d`), read the way a module `path` reads them. A `%` that starts no specifier, as in `100% off` or `%:x`, stays a literal `%`, and `%%` is a literal `%` too. Must not contain `..` path traversal. See [[#Field Tokens in the Path]]. |
| `fields` | array | yes | At least one field definition (see below) |
| `archive` | table | no | Archive and restock settings for notes this template creates. See [[#Archive Table]]. |

### Template Field Keys

| Key | Type | Required | Description |
|-----|------|----------|-------------|
| `name` | string | yes | Field identifier, used as the YAML frontmatter key. Must not be `date` or `name` (these are auto-generated). |
| `field_type` | string | yes | `text`, `number`, or `static_select` only |
| `prompt` | string | yes | Label shown in the sub-form overlay |
| `options` | string[] | conditional | Required for `static_select` |
| `default` | string | no | Pre-filled value. If the user leaves a field empty and no default exists, the key is omitted from frontmatter. |
| `allow_create` | bool | no | Only valid on `static_select` template fields. Accepts a typed value outside `options` and appends it to the field's `options` in `config.toml` after the note is written. See [[#Template Fields and `allow_create`]]. |
| `format` | string | no | Only valid on `text` template fields, and only value is `"date"`. The field then takes a real calendar date written `YYYY-MM-DD` (`2026-09-11`). Empty still passes and the key is omitted. Surrounding whitespace is trimmed before the value is written. A bad value blocks the note: the TUI sub-form shows an error naming the field's prompt and keeps what you typed; `pour serve` returns 400 `validation_failed` with per-field code `invalid_date`. The restock form (see [[#Archive Table]]) checks the value too, and a bad one keeps the form open with `<prompt>: enter a date as YYYY-MM-DD, e.g. 2026-09-11`. The PWA refuses it when you tap Confirm in the create overlay, with the message under the field, and reopens the overlay if a bad date reaches the server anyway. Not valid on module fields. |

### Archive Table

`[templates.<name>.archive]` sets up option archiving for every `dynamic_select` whose `create_template` names this template. Nothing goes on the field itself. See [[pour-option-archive]].

A note created through the template starts with its log and summary keys (see [[#Template-Driven Creation]]), and a typed value that names a note in the archive folder is never created again (see [[#Auto-create Behavior]]).

In the TUI, the field's dropdown archives and restocks (see [[keyboard-shortcuts#Select Fields]]):

- **Archive.** `Ctrl+D` on the highlighted option opens a date prompt holding today. `Enter` closes the open log row on that date, sets the status, count and `last_removed` keys, and moves the note into the archive folder. The option leaves the dropdown and the cached listing. A date in the future, not written `YYYY-MM-DD`, or before the open row's `added` keeps the prompt open with the reason. When the dropdown's options came from the cache rather than the vault, `Ctrl+D` says the vault is unavailable and does nothing.
- **Shelf order.** The on-shelf options list oldest first. Each sorts by the first key in `archive.order` that holds a `YYYY-MM-DD` date, after a trailing YAML comment is dropped (`roasted: 2026-04-02  # first bag` counts). Options with no such date, such as a legacy `03/05/26`, go last in listing order, and ties keep listing order. Each row shows its age on the right, dimmed: whole days since that date, `60d` when it came from the first key and `154d~` when it came from a later one, or `—` with no date. A date after today shows `0d`. When a row is too narrow for the name, a space and the hint, the hint is left off. The dates are read when the form opens, one on-shelf note at a time over the transport that listed them, up to 500 notes; notes past that, and notes whose read fails, sort last with `—`, and an unreachable Obsidian stops the reads. Archived notes are never read for this. Options from the cache, or none at all, keep the cached order with no hint. The order stays as it was for the rest of the form: an option restocked there goes to the end with no hint until the next form open. The options endpoint returns the same order, without the ages. `order = "listing"` on the field turns this off.
- **Archived options.** `Ctrl+E` with the dropdown open lists the archive folder once per form and shows its notes after the on-shelf options, dimmed, newest `last_removed` first, each with that date on the right or `—` when the key is missing or isn't `YYYY-MM-DD`. The date key is the one `keys.last_removed` names. The first press reads up to 500 archived notes, one at a time, and the UI waits for it; notes past that list last with `—`. A name that is also on the shelf shows once, as on-shelf. With search text, the archived options are filtered the same way. `Up` and `Down` move onto them, but only `Enter` picks one, through the prompt below. Leaving the dropdown any other way puts back the value the field held before. With an empty or missing archive folder the dropdown says `no archived options`. Archived names never enter the cached listing. When the dropdown's options came from the cache, `Ctrl+E` says the vault is unavailable.
- **Restock.** Typing an archived name and pressing `Enter`, or `Enter` on an archived option from `Ctrl+E`, then `r`, opens a form with `added`, holding today, and each `restock` field under its template prompt, holding the note's current value. A `format = "date"` field starts empty. Confirming moves the note back to the shelf, appends a row, sets each restock field's key, and links the name in the capture. A `number` field's key is written bare and normalized, as autocreate writes it, so a hand-written `price: 19` comes back `price: 21` rather than `price: "21"`, while the new row's cell keeps the value as typed. A `text` field that looks like a number stays quoted. A cleared field writes its key empty and its cell blank.
- **When part of it fails.** If Obsidian doesn't confirm the rewrite, or the move fails after the rewrite, the note stays on the shelf and stays in the dropdown, and the status line says it may be, or is, marked archived. If a restock's move works and its rewrite doesn't, the note is back on the shelf without a new row, the name is linked anyway, and the status line says so. Over the API, a 404 right after restock's move is retried for up to 400 ms while Obsidian catches up.

__Shelf screen.__ `pour shelf [<template>]`, or `a` on the dashboard, opens the shelf screen. A shelf is a template with an archive table plus the `source` of a `dynamic_select` whose `create_template` names it, so a template that two fields name with different `source` folders has two shelves, and a field whose `source` is the vault root gives none. With one shelf the screen opens on it. With several, a picker comes first. `pour shelf <template>` opens that template's shelf, or a picker of its shelves when it has more than one. On the dashboard, the `a` key and its footer hint show only on a module with a field on a shelf, and `a` opens that module's shelf, or a picker of its shelves. The screen lists the on-shelf notes in shelf order and the archived ones newest `last_removed` first, shows the highlighted note's log with the days each row lasted, and archives and restocks with `a` and `r` through the dropdown's own prompts. A note that disagrees with itself or its folder has a `!` before its name, and `f` runs its fix where one exists. The keys are in [[keyboard-shortcuts#Shelf Screen]], and what the screen reads, every flag and every fix are in [[pour-option-archive]] §8.3.

__Notes that were there first.__ Adding the table rewrites no note. A note already in the folder has no log and no status key, lists as before, counts as one row, and isn't flagged for the missing key. In shelf order, a date that isn't `YYYY-MM-DD`, such as `03/05/26`, counts as missing, so the note sorts by the next key in `archive.order` that holds a date, and its age shows `~`. Pour never rewrites that value. When the key is a restock field, a restock writes what you enter in its place. A note moved into the archive folder by hand counts as archived, since the folder decides: `Ctrl+E` lists it, with `—` when it has no `last_removed`, and the shelf screen shows its `removed` as `unknown`. The first archive or restock on a note with no log heading writes the log (the lazy seed): the heading, the header row and row 1, with `added` from the note's `date` key, blank without one, and each restock cell copied from the key of the same name, minus any trailing YAML comment. Archive closes row 1 on the removal date. A restock on the shelf closes it on the new `added` and appends a row. A restock from the archive folder leaves row 1's `removed` blank, since Pour doesn't know when that one ran out, and appends a row.

__What they refuse.__ Archive and restock check the note before they change anything, and refuse with nothing written and nothing moved when:

- archive finds a log whose last row is already closed, or a table with no rows. The message says `the log under "## Log" has no open row to close. Clear the last row's "removed" cell, or add a row`. Restock on the shelf appends a row instead.
- the name is in both the folder and its archive folder. The message names the archived copy and says `Keep one of the two notes. Run pour shelf to see both`.
- the log heading is there but Pour can't read the table under it: no table at all, a header row that doesn't match `added`, the restock fields and `removed` under their labels, a row with the wrong number of cells, or an indented table.
- the log heading appears twice, `there is more than one "## Log" heading`.
- the note has no frontmatter block, `note has no frontmatter block`.

Each message starts with the note's path and `nothing changed:`. Pour never repairs a table it can't read. Fix it by hand, and until then the shelf screen flags the note.

__Comments on rewritten keys.__ Both operations rewrite whole frontmatter lines, so a trailing YAML comment on a key they write is dropped: the status key, the count key, the date keys each one sets, and on restock every restock field. Comments on other lines stay. Update mode does the same.

A config that uses the table should declare `config_version = "0.5.0"`. Pour 1.1 and 1.2 then refuse it, since they compare the minor version while the major is 0. Pour 1.0.0 and 0.2.x compare only the major, so they load it and ignore the table without a word, as any older build does with a config that still says `0.4.0`.

Archive and restock write the frontmatter keys below and each `restock` field as a top-level key, so all of those names have to be keys Pour can write and then find again. See the `archive.keys` and `archive.restock` rules under Validation Rules.

```toml
[templates.stock.archive]
folder  = "archive"                      # required
restock = ["roast_date", "price"]        # required; [] allowed
heading = "## Log"                       # optional
labels  = { roast_date = "roast", price = "$" }   # optional
order   = ["roast_date", "last_added", "date"]    # optional shelf order

[templates.stock.archive.keys]           # optional, every entry too
count = "bags"
```

| Key | Type | Required | Default | Description |
|-----|------|----------|---------|-------------|
| `folder` | string | yes | | The child folder archived notes move into, next to the note. One folder name, not a path. |
| `restock` | string[] | yes | | Template fields copied into each log row, in column order. `[]` gives a log with only `added` and `removed`. |
| `heading` | string | no | `"## Log"` | The heading the log table sits under. |
| `labels` | table | no | none | Column headers, keyed by restock field name, `added` or `removed`. A column without a label uses its name. The header row is `added`, each restock field, then `removed`. |
| `order` | string[] | no | `[<keys.last_added>, "date"]` | Shelf order: frontmatter keys holding dates, first choice first. On-shelf options sort oldest first by the first one holding a `YYYY-MM-DD` date. The default sorts by when each option last went on the shelf. |
| `keys.status` | string | no | `"status"` | Frontmatter key mirroring whether the note is on the shelf or archived. |
| `keys.shelf` | string | no | `"shelf"` | Value written into the status key on restock. |
| `keys.archived` | string | no | `"archived"` | Value written into the status key on archive. |
| `keys.count` | string | no | `"stocked"` | Frontmatter key holding the number of log rows. Archive and restock rewrite it from the row count each time, so a number set by hand is replaced. |
| `keys.last_added` | string | no | `"last_added"` | Frontmatter key holding the latest `added` date. |
| `keys.last_removed` | string | no | `"last_removed"` | Frontmatter key holding the latest `removed` date. |

Other keys in the table are ignored, so a config written for a newer Pour still loads.

### Field Tokens in the Path

A `{{field}}` token takes the value entered in the sub-form, or the field's `default` if that's empty. The value becomes one path segment: characters a filename can't hold, `/` included, turn into `-`.

A field the path uses has to have a usable value. An empty one, a Windows device name like `CON` or `con.txt`, or one that starts with `.` blocks the note. The value is cleaned as a stub filename is: control characters become `-`, and a trailing `.`, space or `-` is dropped, so `Pour Over.` files under `Pour Over/`. The TUI sub-form shows an error naming the field's prompt; `pour serve` returns 400 `validation_failed` with per-field code `invalid_path_value`, and the PWA reopens the overlay.

The folder a note lands in can differ from the select's `source`, so the name may already be taken there. Pour never replaces the existing note. In the TUI the sub-form stays open with an error. On `pour serve` the capture still saves, with an `autocreate_failed` warning.

### How Pour Templates Relate to Obsidian Templater

Pour templates and Obsidian's Templater plugin serve __complementary roles__:

- __Pour templates__ define and collect structured frontmatter at capture time (in the terminal, before the file exists).
- __Templater templates__ add body content, dynamic expressions, and formatting after the file is created (inside Obsidian).

The `post_create_command` config key bridges the two: after Pour writes the note with frontmatter, it fires an Obsidian command (e.g. `templater:run`) via the REST API, which triggers Templater to process the file. The Templater template can read Pour's frontmatter with `tp.frontmatter` and use it to build the note body.

__Example coordination:__

1. Pour's `[templates.bean]` collects `roaster`, `origin`, `process`, `roast_level`, `bag_weight_g` and writes them as YAML frontmatter.
2. `post_create_command = "templater:run"` fires Templater.
3. Templater's `(TEMPLATE) Bean.md` reads `tp.frontmatter.roaster` and `tp.frontmatter.origin` to build a wikilinked header, brew log table, and metadata block.

This means Pour handles *data capture* and Templater handles *presentation* — each doing what it's best at. Users who don't use Templater still get a fully functional note with clean frontmatter.

When the template has an [[#Archive Table|archive table]], the note Pour writes already holds the log heading and its first row when the command fires. The Templater template must not write that heading itself. With two copies of it, archive and restock refuse the note with `there is more than one "## Log" heading`.

### Validation Rules

- Template `path` must contain `{{name}}`
- Any other `{{token}}` in the `path` must be the name of one of the template's fields, spelled exactly, with no spaces inside the braces
- Template `path` must be vault-relative: no absolute, drive-qualified, or UNC paths, and no `..` segments
- A template must have at least one field
- `static_select` template fields require non-empty `options`
- Template field names must be unique within a template
- Field names `date` and `name` are reserved (auto-generated in frontmatter)
- `create_template` is only valid on `dynamic_select` fields with `allow_create = true`
- `post_create_command` requires `create_template` to be set on the same field
- Referenced template names must exist in `[templates]`
- `format` is only valid on `text` template fields; `number` and `static_select` template fields reject it
- `format` accepts only `"date"`; any other value is a parse error
- A `default` on a `format = "date"` field must itself be a valid `YYYY-MM-DD` date, with no surrounding whitespace and not empty. The note writes a default as configured, so ` 2026-09-11 ` or `""` would otherwise reach frontmatter. Leave `default` out to mean unknown
- `format` on a module field (`[[modules.<name>.fields]]`) is rejected as template-only
- `archive.folder` is required and names one child folder: not empty, no `/` or `\`, not starting with `.`, which rules out `.`, `..` and the dot-folders Obsidian doesn't index, and nothing the `{{field}}` path-value rule would refuse or change, such as `CON` or `con.old`, a `:`, a control character such as a tab, a trailing `.`, surrounding spaces or `--`
- `archive.restock` is required. `[]` is allowed. Each entry must be a field of the same template, listed once, whose name passes the key rule below. Template fields left out of `restock` aren't checked
- `archive.heading` must be one line that starts with `#` and reads as a Markdown heading: 1 to 6 `#`, then a space, a tab or nothing. `#Log` is a tag and `####### Log` isn't a heading, so both fail
- `archive.labels` keys must be restock field names, `added` or `removed`. A label can't be empty after trimming. The header row can't hold the same header twice, compared after trimming, with newlines read as spaces, so `"g"` and `"g "` collide
- Every `archive.keys` entry must be non-empty, with no whitespace at either end. Pour matches a frontmatter line on its trimmed key, so `"status "` would never find `status:` and would write a second `status` key. The four key names, `status`, `count`, `last_added` and `last_removed`, must differ from each other, from the template's field names, and from `date` and `name`. `shelf` and `archived` must differ from each other, and nothing else checks them
- **The key rule.** The four `archive.keys` key names (`status`, `count`, `last_added`, `last_removed`) and every `archive.restock` field name are frontmatter keys archive and restock write. Each must be a key Pour can write and find again on the next write: no whitespace at either end, no `:`, no line break, and no leading `#` or `-`. Pour splits a frontmatter line at its first `:`, so `a:b: 1` reads as the key `a`, and YAML reads a line starting with `#` as a comment and one starting with `-` as a list item. Each of these would add another line on every write. `shelf` and `archived` are values, not keys, and may hold any of them
- `archive.order`, if present, must be non-empty, with each entry listed once
- **Warning, not an error.** An `archive.order` entry other than `date`, the `keys.last_added` or `keys.last_removed` key, or a `format = "date"` field of the template gets a warning naming the template and the entry, since Pour only sorts by `YYYY-MM-DD` values. It shows where the `source` warning below shows
- An archive-enabled field always has a `source`, because `create_template` requires `dynamic_select` and `dynamic_select` requires `source`
- **Warning, not an error.** An archive-enabled field whose `source` isn't the folder of its template's `path` gets a warning naming the module, the field, the `source` and the folder. It shows in the dashboard's startup overlay and in the configure screen's status line after a save. Pour compares the two after trimming trailing slashes and reading `\` as `/`, and skips a template whose folder holds a `{{token}}` or a strftime `%`

### Module Validation Rules (Root, Frontmatter, Hooks)

- Every module must have at least one field, and field names must be unique within a module
- `module.path` must be vault-relative (no absolute, drive-qualified, UNC, or `..` paths)
- `module.path` must not start a folder with `%.f`, `%.3f`, `%.6f` or `%.9f`, at the start of the path or right after a `/` or `\`. They write a folder name starting with `.`, which Obsidian hides. After other text (`t%.3f`) or as `%%.3f` they load
- `append` modules require `append_under_header`
- `update` modules reject `append_under_header`, `append_template`, `append_shallow`, `daily_link`, and any field that is `composite_array`, `list = true`, or targets the body
- `list = true` is only valid on `text`, `static_select`, and `dynamic_select`
- `unit` and `goal` are only valid on `counter` fields
- `order` is only valid on `static_select` and `dynamic_select`, and only as `"shelf"`, `"recent"` or `"listing"`. `"shelf"` needs a `create_template` whose template has an archive table, which a `static_select` never has. Each error names the module and the field

- `base_path` and every `[modules.<name>.platform]` value must be __absolute__, must not start with `~`, and must not start or end with whitespace. Pour writes to the value as typed, so `" /home/me/notes"` would be a relative path
- `[vault].base_path` and every `[vault.platform]` value must be __absolute__ by the same rule: `/…`, `C:\…`, `C:/…` or `\\server\share`, each accepted on any OS. `~`, an empty path, a relative path such as `vault`, and a path with leading or trailing whitespace fail the config at load. Every `[vault.platform]` key is checked, not only the running OS's, so a shared config fails the same way on every machine (#87)
- `module.path` must stay root-relative even when `base_path` is set (no absolute, drive-qualified, UNC, or `..` paths)
- `[modules.<name>.frontmatter]` values must be a string, number, boolean, or a flat array of those — nested tables and TOML datetimes are rejected
- `date` is not a permitted `[modules.<name>.frontmatter]` key (auto-injected; use `frontmatter_date_format`)
- `[modules.<name>.frontmatter]` and `frontmatter_date_format` are `create`-mode only
- `frontmatter_date_format` must be a strftime string chrono can format (each `%` starts a specifier or is written `%%`); a bad one fails the whole config, not just its module
- `[vault].date_format` must be a strftime string chrono can format, by the same rule
- `post_write_shell` may only interpolate `{{base_path}}`, `{{rel_path}}`, `{{abs_path}}`, `{{slug}}`, `{{slug_or_time}}`; any other token is a load error
- `post_write_shell` must not be empty
- `post_write_shell_on_serve` requires `post_write_shell`

