---
tags: [spec, fields, dynamic_select, templates]
aliases:
  - option archive
  - archived options
  - shelf
  - bag log
date created: Tuesday, November 10th 2026, 4:29:24 pm
status: draft — §12 steps 1 to 9 done, 8a to 8c included
date modified: Friday, December 11th 2026
---

# Pour Option Archive

> Draft. Requirements settled in an interview on 2026-11-10, recorded in §3. Tracking issue: [#39](https://github.com/mads-jm/pour/issues/39). Prerequisite: [#40](https://github.com/mads-jm/pour/issues/40).

## 1. Problem

A `dynamic_select` lists every `.md` note directly inside its `source` folder. Once an option stops being current, like a finished bag of beans, a retired brewer or a closed project, its note stays in the folder and stays in the dropdown. The list grows forever, and the options you want get buried under ones you'll never pick again.

The note itself should stay. Old captures link to it, priors read it, and it's the record of what that bag was. What should change is whether it's offered at capture time.

There's a second problem behind the first. Some options come back. `YesPlz - Homestar` is a repeat-purchase blend: brews in early April 2026, then one on 2026-09-19 logged at `days_off_roast: 60`. That's at least two bags on one note, and the vault records neither the second bag nor when the first ran out. The note's body says so by hand: "date is first received - repeat purchasable blend". Archiving has to be easy to undo, and every round trip should leave a record, so the note can answer "every time I put this on the shelf, and when it came off".

## 2. What exists today

- Options come from a non-recursive directory listing (`src/transport/fs.rs:338`, `src/transport/api.rs:237`), normalized to stems with subfolders dropped (`src/data/mod.rs:59`). The same listing runs in three places: the TUI (`src/data/mod.rs:28`), `GET /api/v1/options/:module/:field` (`src/server/handlers/options.rs:99`), and submit autocreate (`src/server/handlers/submit/autocreate_step.rs:61`).
- There's no filter key on `dynamic_select`. See `source`, `allow_create`, `create_template` in [[field-types]].
- **Workaround in use.** The vault's `Coffee/Beans/` has four notes on the shelf and four in `Beans/archive/`, moved by hand. The listing skips the subfolder, and wikilinks resolve by name, so old captures keep linking. It breaks in two ways:
  - Archiving the last note leaves an empty listing, which falls back to the stale cache and brings everything back ([#40](https://github.com/mads-jm/pour/issues/40)).
  - Typing an archived name again with `allow_create = true` counts as novel and creates a second `Beans/<name>.md`, so `[[<name>]]` now matches two notes.
- `roast_date` on bean notes is free text in at least four shapes: `07.15.2026`, `03/05/26`, `9/11/2026`, `04/16`. Some notes have none. The bean template prompts "Roast date (YYYY-MM-DD)" but doesn't check it.
- Transports can list, read, create, append under a heading, and patch one frontmatter key (`patch_frontmatter`, which replaces or inserts). Neither transport can move or delete a note.
- `append_under_heading` puts a blank line before what it inserts (`src/transport/fs.rs:147`). A blank line ends a Markdown table, so it can't add a table row.
- `~/.pour/cache/history.jsonl` records each capture's module, path and first field value. It doesn't record which option a given field picked.

## 3. Decisions

| # | Question | Decision |
|---|---|---|
| D1 | How to model repeat bags | One note per option (the blend), with a bag log on that note. Brews keep linking `[[YesPlz - Homestar]]`. |
| D2 | Where archive state lives | The folder decides. Archived notes live in `<source>/archive/`. Pour also writes a `status` key as a mirror for Dataview and Bases, and never reads it. |
| D3 | Bag log format | A Markdown table under `## Bags` in the note body, plus scalar summary keys in frontmatter. |
| D4 | Archive friction | One key, then a one-line date prompt prefilled with today. Enter confirms. |
| D5 | Where the config lives | On the template (`[templates.<name>.archive]`). The template owns the notes, so it owns their lifecycle. |
| D6 | Existing notes with no log | Lazy migration: the first archive or restock on a note without `## Bags` creates it and seeds row 1. |
| D7 | Picking an archived option mid-capture | Ask: restock (then continue the capture) or use once (nothing moves). Retyping an archived name with `allow_create` asks the same. |
| D8 | Shelf screen contents | On-shelf and archived lists, per-option bag history, rollups. No join against capture notes. |
| D9 | Surfaces in v1 | TUI dropdown and TUI shelf screen. PWA deferred to v2, but the server must already stop creating duplicates (§9). |
| D10 | New option = bag 1 | Yes. Autocreate through an archive-enabled template seeds the log. |
| D11 | Roast date | A new `format = "date"` rule on `text` fields enforces `YYYY-MM-DD`, at create and at restock. |
| D12 | Dropdown order | FIFO off the shelf: oldest first by a list of date keys on the option notes (`roast_date`, then `last_added`, then `date`), set on the template. Most recently used stays available as a per-field override. Revised after review: you pick off the shelf by days off roast, not by what you brewed last. |

**Why the folder and not frontmatter alone.** The Obsidian REST API listing returns names only, with no mtime, so hiding options by frontmatter means reading every note on every form open, archived ones included. With a subfolder, the non-recursive listing never sees archived notes. Form-open cost then tracks what's on the shelf. Filtering needs no frontmatter reads. Shelf order (D12) does read frontmatter, but only for the handful of on-shelf notes, which is the cost the folder keeps small. `status` is there so Obsidian can show and query the state. Pour doesn't depend on it.

**Why a table and summary keys.** Neither Bases nor Dataview can query a Markdown table in a note body. Bases works on properties, one row per note. A frontmatter list of bags would be Dataview-queryable with `FLATTEN`, but it costs the readable table and needs a multi-line YAML writer that update mode deliberately refuses to have. The table is the history people read. The summary keys are scalars that `patch_frontmatter` can already write, and they give Bases a per-option rollup ("blends I've bought three or more times").

## 4. Vault model

### 4.1 Folders

```
Coffee/Beans/                      ← dynamic_select source; listed at form open
  Frukt - Benjamin Paz.md
  YesPlz - Homestar.md
  archive/                         ← archived; listed only on demand
    bluebird - Cyesha Honey.md
    CC - Cinco de Junio.md
```

The archive folder is a child of the folder the note lives in. A template whose path routes into subfolders (`Brewers/{{category}}/{{name}}.md`) gets one archive per subfolder: `Brewers/Pour Over/archive/`. One level only. Pour never archives inside an archive.

Names are unique across a folder and its archive. A note can be on the shelf or archived, never both (§10 covers what happens if hand edits break this).

### 4.2 Note shape

```markdown
---
date: 2026-04-02                  # first received; never rewritten
name: YesPlz - Homestar
roaster: "[[YesPlz]]"
origin: Blend
process: Washed
roast_level: Medium
status: shelf                     # mirror of the folder: shelf | archived
roast_date: 2026-09-11            # current bag
bag_weight_g: 340                 # current bag
price: 22                         # current bag
source: YesPlz web                # current bag
bags: 2                           # rows in the log
last_added: 2026-09-12
last_removed: 2026-04-20
---

## Bags

| added      | roast_date | bag_weight_g | price | source     | removed    |
|------------|------------|--------------|-------|------------|------------|
| 2026-04-02 |            | 340          |       |            | 2026-04-20 |
| 2026-09-12 | 2026-09-11 | 340          | 22    | YesPlz web |            |
```

- **Columns.** `added`, then one column per `restock` field in config order, then `removed`. Headers are field names unless `labels` overrides them (§5).
- **Open row.** A row with an empty `removed` cell. An option on the shelf has exactly one open row, the last one. An archived option has none.
- **Current-bag keys.** Each `restock` field also exists as a top-level frontmatter key holding the open (or most recent) bag's value. Restock overwrites them. That's what lets `days_off_roast`, priors and future [[pour-lookup-fields]] read `roast_date` without parsing the table.
- **Summary keys.** `bags` (row count), `last_added` and `last_removed`. Names can be changed in config. *[Note: `bags` is the bean config's name for the `count` key, which defaults to `stocked` (§5).]* *[As built: archive and restock both rewrite the count key from the log's row count after the edit, every time, so a count set or changed by hand is replaced.]*
- **Cell values.** Pour escapes `|` in cell values as `\|` and replaces newlines with spaces. Empty means unknown.
- **Placement.** Pour reads the first table under the log heading. Text before or after the table in that section is left alone. Templater content elsewhere in the body is never touched.

## 5. Config

```toml
[templates.bean]
path = "02 - Areas/204 - Cooking/Coffee/Beans/{{name}}.md"

[templates.bean.archive]
folder  = "archive"                                          # required
restock = ["roast_date", "bag_weight_g", "price", "source"]  # template field names
heading = "## Bags"                                          # optional, default "## Log"
labels  = { roast_date = "roast", bag_weight_g = "g", price = "$" }  # optional table headers
order   = ["roast_date", "last_added", "date"]               # optional shelf order (D12)

[templates.bean.archive.keys]   # optional; set a key to "" to stop writing it
status       = "status"         # default "status"
shelf        = "shelf"          # default value written on restock
archived     = "archived"       # default value written on archive
count        = "bags"           # default "stocked"
last_added   = "last_added"     # default "last_added"
last_removed = "last_removed"   # default "last_removed"

[[templates.bean.fields]]
name = "roast_date"
field_type = "text"
format = "date"                 # new: value must be YYYY-MM-DD (D11)
prompt = "Roast date"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[[templates.bean.fields]]
name = "source"
field_type = "text"
prompt = "Bought from"
```

*[As built (step 7a): `archive.order` and the field-level `order` key load, with the rules noted below. The keys comment is out of date: no entry can be `""`, per the `keys` rule below.]*

A `dynamic_select` gets archive behavior when its `create_template` names a template that has an `archive` table. No key goes on the field. Every field that shares the template agrees.

*[As built: step 5b, where the table first changes what Pour writes, moved the schema to `config_version` `0.5.0` (`Config::CURRENT_CONFIG_VERSION`), and both shipped configs declare it. The guard only protects a config that declares `0.5.0`. An older Pour reading a config that still says `0.4.0` ignores the archive table without a word.]*

`archive.order` is the shelf order. It lists frontmatter date keys, and an option sorts by the first one that holds a parseable `YYYY-MM-DD` date, oldest first. Options with none of them go last, in listing order. Absent, it defaults to `[<last_added key>, "date"]`, which is FIFO by when the option went on the shelf. For beans, `roast_date` first means the bag with the most days off roast sits at the top.

The only field-level addition is an override (D12):

```toml
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
# order = "recent"   # new: "shelf" | "recent" | "listing"; bean keeps the "shelf" default
```

Absent, `order` is `"shelf"` on an archive-enabled field and `"listing"` everywhere else.

**Validation at config load:**

- `folder` is a single path segment. No `/`, `\`, `..`, or empty string. *[Deviation: `folder` is required, and it must name one child folder. Load also rejects `.`, which is the note's own folder, and any name starting with `.`, because Obsidian doesn't index dot-folders, so links to archived notes would stop resolving and a restock's API read would 404. And it rejects anything the `{{field}}` path-value rule would refuse or change, such as `CON`, a `:`, surrounding spaces or `--`, since one `config.toml` serves every OS.]*
- Every `restock` name is a field on the same template. `restock` may be empty, in which case the log has only `added` and `removed`. *[Deviation: `restock` is required. A typo like `restok = [...]` would otherwise load with an empty log. `[]` still loads. A name listed twice is rejected.]*
- `restock` fields must be frontmatter-shaped: `text`, `number`, `static_select`, `toggle`. `textarea` and `composite_array` are rejected, since a table cell can't hold them. *[Deviation: no code checks this. Template fields can only be `text`, `number` or `static_select`, so every restock field already qualifies. Templates have no `toggle`.]*
- `heading` starts with `#`. *[Deviation: defaults to `"## Log"`, not `"## Bags"`, so no `src` file names a coffee word. It must also be one line that `rewrite_note` reads as a heading: 1 to 6 `#`, then a space, a tab or nothing. `#Bags` is an Obsidian tag and `####### Bags` isn't a heading, so both fail load instead of failing every archive.]*
- `labels` keys must be `restock` names, `added` or `removed`. Rendered headers must be unique. *[Deviation: headers are compared after the trimming and escaping `rewrite_note` applies, so `"g"` and `"g "` collide. A label that is empty after trimming is rejected.]*
- `keys` values must be unique and must not collide with a template field name or with `date`/`name`. *[Deviation: every entry must be non-empty and must not start or end with whitespace, so `""` and `"status "` fail load, and "set a key to `""` to stop writing it" is dropped. Steps 7 and 8 read these keys, and optional keys would need a fallback in each. Allowing `""` later can't break a config that loads. Padding is refused because the frontmatter patcher matches a line on its trimmed key, so `"status "` would slip past the exact-string uniqueness check and then write a second `status` key. Step 5a added the rest of that rule: the four key names, and every `restock` field name, can't hold a `:` or a line break or start with `#` or `-`, since the patcher couldn't find any of those again after writing it. The uniqueness and collision rules apply to the four key names: `status`, `count`, `last_added` and `last_removed`. `shelf` and `archived` are values written into the status key, so they are checked only against each other.]*
- `format = "date"` is valid only on `text` fields. *[As built: template `text` fields only. A module field with `format` fails to load as template-only, because D11 applies the rule at create and restock, both template contexts. A `default` on the field must itself be a valid date, with no surrounding spaces.]*
- `archive.order` is non-empty if present, with unique entries. Entries should be `format = "date"` fields, `date`, or the `last_added`/`last_removed` keys. Any other key warns, since Pour can only sort on values that parse as dates. *[As built (step 7a): the two errors name the template and `archive.order`. The `last_added` and `last_removed` keys are the names `archive.keys` gives them, so with `last_added = "in_on"` the entry `last_added` warns. The warning names the template and the entry, and goes where the `source` mismatch warning goes: the dashboard's startup overlay and the configure screen's status line after a save (`Config::check_paths`). A value counts as a date when it reads `YYYY-MM-DD` after a trailing YAML comment and surrounding quotes are dropped, so `roast_date: 2026-04-02  # first bag` is 2026-04-02. 6b's archived `last_removed` reads through the same rule.]*
- `order` is valid only on `static_select` and `dynamic_select`. `"recent"` works on both. `"shelf"` requires an archive-enabled `create_template`. *[As built (step 7b): `"recent"` loads on a module `static_select` and a module `dynamic_select`, with or without an archive table, and on an archive-enabled field it replaces the `"shelf"` default. `"listing"` also loads on a `static_select`, where it means the order of the field's `options`, the same as no `order`. `"shelf"` on a `static_select` fails with the message it gives on any field without an archive table, since only a `dynamic_select` takes `create_template`. Any other value, and `order` on any other field type, fails load. Each error names the module and the field. Template fields and `composite_array` sub-fields have no `order` key, so one written there is ignored like any unknown key. Every config that loaded under step 7a still loads. Neither key moved `config_version` off `0.5.0`: both are hand-written checks in config validation (`Config::field_order_error`).]*
- A field with a `create_template` that has `archive` must also have a `source`. Its source should be the template's folder (a mismatch warns but doesn't fail, since a templated path can route elsewhere). *[Deviation: the `source` requirement needed no new rule, since `create_template` is valid only on `dynamic_select`, which already requires `source`. The mismatch warning names the module, field, `source` and template folder. It shows only in the dashboard's startup overlay, and in the configure screen's status line after a save. `pour <module>` and `pour serve` print nothing new. Pour compares the two after trimming trailing slashes and reading `\` as `/`. It skips a template whose folder holds a `{{token}}` or a strftime `%`, as `check_paths` skips templated paths.]*

## 6. Operations

All of these are shared code in `src/data/` (or a new `src/shelf/`), called the same way by the TUI and, in v2, the server. Each one is at most **one note rewrite plus one move**.

*[As built: `src/shelf/`. `archive` and `restock` take today's date as an argument and use no TUI or server types. The TUI dropdown calls them (step 6a, §8.1), from `src/tui/shelf.rs`. `shelf::find` reads a note's log and returns the earliest date each operation accepts and restock's prompt defaults, so the TUI only draws the prompts. Both operations refuse, writing nothing, when the folder the option is listed in is itself named `archive.folder` (§4.1), and when the name is in both folders (§10).]*

### 6.1 Archive

1. The user confirms a removal date (default today, `YYYY-MM-DD`, not in the future, not before the open row's `added`).
2. Rewrite the note (§7.2): put the date in the open row's `removed` cell. Set `status = archived` and `last_removed = <date>`.
3. Move `<dir>/<name>.md` to `<dir>/archive/<name>.md` (§7.1).

*[As built: a blank or unparseable `added` sets no lower bound. Step 2 also writes the count key, as the row count. Before step 2, archive calls `Transport::check_move`, which runs every check the move makes without moving. In API mode that's the same-vault check, then on disk a regular file at the source and nothing at the destination. A wrong `base_path` or a taken archive name stops archive there, with nothing written.]*

*[Deviation: a note whose log exists but has no open row, because its last row has a `removed` date or the table has no rows, is refused with nothing written or moved. The message names the note and says to clear the last row's `removed` cell or add a row. Only a note with no log heading at all takes the seed below.]*

With no `## Bags` section (D6), step 2 first seeds one: the heading, a header row and row 1, with `added` from the note's `date` key (blank if none) and each restock column copied from the matching top-level key. That row is then closed with the removal date. `bags = 1`.

*[As built: the seed's row 1 is written closed in one edit. The `date` key bounds the removal date, when it is a `YYYY-MM-DD` date, since it becomes row 1's `added`.]*

If step 2 fails, nothing has changed and the user sees the error. If step 3 fails, the note says archived but sits on the shelf. The user sees a warning, and the shelf screen shows the mismatch with a one-key fix (§8.3).

*[As built (step 8b): the shelf screen flags that note's status and its log with no open row, and `f` finishes the move (`shelf::finish_move`): it reads the note again, checks it is still on the shelf, marked `archived`, with its last row closed, and moves it through `Transport::move_note`'s checks, writing nothing else. A move that fails leaves the note where it was. After `MaybeWritten`, where the rewrite may not have landed, the note shows whatever was written, and its flags follow from that.]*

*[As built: if Obsidian doesn't confirm the rewrite (`RewriteError::MaybeWritten`), archive doesn't move the note, and the result says it may be marked archived while still on the shelf. `ArchiveError`'s variants tell success, a refusal, this case and a failed move apart.]*

### 6.2 Restock

1. Prompt:
   - `added`: default today.
   - Each `restock` field, using the template field's own widget and validation. Defaults are the current top-level values (the last bag), except `format = "date"` fields, which start empty. A new bag has a new roast date.
2. Move `<dir>/archive/<name>.md` back to `<dir>/<name>.md`.
3. Rewrite the note: append a row (`added`, restock values, empty `removed`). Set each restock field's top-level key to the new value. Set `status = shelf`, `count += 1`, `last_added = <added>`.

*[Deviation: `added` must be `YYYY-MM-DD` and not after today. When restock closes a row (on the shelf), `added` can't be before that row's `added`, so the closed row never ends before it began. With no log, that's the seeded row 1, whose `added` is the `date` key. When it closes nothing (from the archive, or on the shelf with no open row), `added` can't be before the last row's `removed`. A blank or unparseable cell sets no bound. Each value passes its template field's `format` check, as at create.]*

*[As built (#83): a `number` field's key is written as a bare YAML number, normalized as create and autocreate write it, so `18.0` becomes `18`, while its cell in the new row keeps the value as typed. A value that isn't a finite number is written as text. See [[Data-and-Text]].]*

*[Deviation: `count += 1` is the log's row count after the edit, as §4.2 defines it, so a count that drifted from the table is corrected rather than carried forward.]*

*[Deviation: an empty restock value writes its key with an empty value and leaves its cell blank. It neither keeps the last bag's value, since a stale `roast_date` would make `days_off_roast` and shelf order count from the previous bag, nor deletes the key. Create omits a field with no value, so this is the one place the two differ. A non-empty value is written exactly as create writes it. Only a value passed in as empty blanks a key: a restock field missing from the values passed in is refused (`Refusal::MissingValue`), with nothing written or moved.]*

The move goes first because it's what the user asked for. If the rewrite fails, the option is back on the shelf without a row, and the warning says so. With no `## Bags` section, step 3 seeds it with the old bag as row 1 (`added` from `date`, `removed` blank) before appending. That leaves two rows, the first with an empty `removed`. The shelf screen shows a first row like that as "removed: unknown", not as a second open bag, because only the last row can be open.

*[As built: before the move, restock applies its edits to the note in memory, so a note the rewrite would refuse stays in the archive. If the rewrite fails with nothing written, `RestockError::NoRow` says the note is back on the shelf without a new row. If Obsidian doesn't confirm it, `RestockError::MaybeWritten` says the row may have been written. The seeded row 1 copies each restock cell from its top-level key, as archive's seed does. A trailing YAML comment on that key (`bag_weight_g: 340  # this bag`) isn't copied, in either operation's seed or in restock's prompt defaults, and a commented `date` still bounds the date.]*

*[As built: over the API, Obsidian learns of the move from its file watcher, and until it has, a GET of the note at its new path can 404. Restock retries its rewrite on that 404 only, and only right after its own move: up to five attempts in all, after waits of 40, 80, 120 and 160 ms, so 400 ms of waiting at most. After the last 404 the result is `RestockError::NoRow`. No other error is retried, nothing is retried over the filesystem, and restock on the shelf has no move to wait for. Archive needs no retry, since it rewrites the note before it moves it and doesn't read it afterwards.]*

*[Deviation: restocking an archived note whose last row is still open, as a hand move into `archive/` leaves it, appends the new row and leaves the old row's `removed` blank. Pour doesn't know when that one ran out, so it writes no date and refuses nothing. It's the same blank `removed` above the last row that the seed produces.]*

Restocking an option that's already on the shelf is allowed from the shelf screen, for buying the next bag before the last one runs out. It closes the open row with `removed = added` of the new row, then appends. No move.

*[Deviation: an on-shelf note whose log has no open row, because its last row is closed or the table has no rows, gets the new row appended and nothing closed. An on-shelf note with no log gets the seed above, and row 1 is then closed with the new `added`, since that bag is the one on the shelf. It ends the same as a note whose one-row log was open. From the archive, the seeded row 1 keeps its blank `removed`.]*

*[As built: when restock closes a row, it also sets `last_removed` to the new `added`.]*

### 6.3 Use once

Pick an archived option for this capture only. Nothing in the vault changes. The capture writes `[[<name>]]` as usual, and it resolves because the name is unique (§4.1). This covers backfilling a brew from a finished bag.

*[As built: in the TUI, a typed name that matches an archived option opens the D7 prompt, and `o` there is a use once. The field takes the archived note's name as the folder lists it, the dropdown closes, and no status message appears, since the user chose it. A use once without asking happens only at submit, for a value that never went through the dropdown, such as one a preset filled in, and the summary says so (§6.4). Picking an archived option from the dropdown's archived list (`Ctrl+E`, §8.1) opens the same prompt, and `o` there is the same use once.]*

### 6.4 Create (bag 1)

When autocreate runs through an archive-enabled template, it builds the note as today, then adds `status = shelf`, `count = 1`, `last_added = <today>`, and a `## Bags` section with row 1 from the values it just collected. The restock fields are template fields, so autocreate already asks for them. Nothing new is prompted.

*[As built: `autocreate::new_note_content`, which the TUI sub-form and server autocreate both call, so the two write the same bytes. The keys and the table go through `shelf::seed_new_note` and the same `apply_edits` that `rewrite_note` uses, so the log is the table a `Seed` edit writes for that row. The keys go after the template fields, in the order status, count, `last_added`. Row 1's `added` is the date the `date` key gets, and `removed` is blank. A restock field whose submitted value is empty takes its `default` in its cell, as its frontmatter key does. With neither, the cell is blank and the key is left out, as create already leaves it out. The bare-stub path (no `create_template`, or the small-terminal fallback) still writes a stub with no log, and the lazy seed (D6) gives that note one on its first archive or restock.]*

Before autocreate decides a value is novel, it also checks the archive folder. A match there isn't novel. In the TUI that triggers the D7 prompt. On the server it links the existing note (§9).

*[As built: in the TUI, `Enter` on a typed archived name opens the D7 prompt (§8.1) on the sub-form path and in a terminal too small for the sub-form alike. In the small terminal, `r` says the terminal is too small and writes nothing, and `o` and `Esc` still work. At submit, a value that never went through the dropdown is still linked as a use once without asking, and the summary reads `'<name>' is archived; linked without restocking`. A name linked with `o` is checked again at submit, so the summary says the same thing for it.]*

*[Deviation: the check reads `<source>/<archive.folder>/` only, the folder `shelf::find` reads when given the listing folder. The TUI decides novelty before the sub-form collects the path's values, so the folder the template's `path` would resolve to isn't known yet, and the server follows the same rule so the two agree. A template that routes into subfolders keeps one archive per subfolder (§4.1), such as `Brewers/Pour Over/archive/`, and the check doesn't see those. Retyping a name archived there still creates a new note.]*

*[Deviation: a missing archive folder, or a 404 over the API, means nothing is archived. The Local REST API also answers 404 for a folder with no files under it. Any other failure to read the folder means Pour can't rule out a duplicate, so it creates nothing. The server saves the capture with an `autocreate_failed` warning. The TUI shows the error and opens nothing, or at submit saves the capture and puts the error in the summary. The folder is read only when a value would otherwise be novel, never at form open, and a field without an archive table sends no extra request.]*

Ordering with `post_create_command = "templater:run"` matters. Pour writes the `## Bags` section into the initial file content, so Templater runs on a note that already has it. The bean Templater template must not emit its own `## Bags` heading. The existing `## Brew Log` table is unrelated and stays.

*[As built: the first PUT carries the log, and the command is sent after it. `tests/server_archived.rs` checks the order over the stand-in.]*

## 7. Transport additions

### 7.1 Move

New `Transport::move_note(from, to)`:

- **Filesystem.** Fail if `to` exists, or if `from` is missing or isn't a regular file. Create the archive folder if it's missing. Then `std::fs::rename`, which is atomic on the same volume. Across volumes it fails, and Pour doesn't copy instead.
- **API.** The same rename, under `VaultConfig::effective_base_path()`. The Local REST API has no move endpoint, and Pour sends no write for a move. *[Changed 2026-12-08: this was GET, PUT, compare and DELETE, which could leave two copies.]*
- **Same-vault check.** In API mode, `base_path` might not be the vault Obsidian has open. So the move first GETs `from` and refuses unless the bytes match the file under `base_path`. It also refuses if Obsidian has closed since Pour started. `Transport::check_same_vault` runs the check alone. Archive should call it before its rewrite, or a wrong `base_path` would mark the note archived on every attempt and never move it. A wrong `base_path` usually gives `SourceMissing`, not `SameVaultCheckFailed`, because the check looks on disk before it asks Obsidian. Either one should stop the archive. *[As built: archive calls `Transport::check_move`, which runs this check and then the move's own disk checks, without moving.]*
- **Module `base_path` roots.** These already write over the filesystem (`Transport::for_module`). No change.

Wikilinks resolve by name, so moving doesn't break links and Pour doesn't rewrite any.

### 7.2 Note rewrite

New `Transport::rewrite_note(path, edits)`, which applies several frontmatter key sets and an ordered list of edits to one table as a single write. *[Changed 2026-12-08: this was one table edit, but restocking an on-shelf option (§6.2) closes one row and appends another.]*

- **Filesystem.** Same discipline as `patch_frontmatter`: stat, read, line-level frontmatter edits (never re-emit YAML), splice the table, re-stat, atomic replace. A changed mtime aborts with `Conflict`.
- **API.** GET, splice, PUT, the same path append mode takes. No conditional write is available, so the race window is the GET→PUT gap. That matches append mode today. If Obsidian doesn't confirm the PUT, the error is `RewriteError::MaybeWritten`. Every other error means nothing was written.

Table edits:

- `append_row(cells)`: insert the line directly after the table's last row, with no blank line.
- `set_cell(row = last, column, value)`
- `seed(header, rows)`: insert the heading and table at the end of the body, or after the last frontmatter line if the body is empty.

A table Pour can't parse fails the operation with a message naming the note. Examples: a header that doesn't match the configured columns, rows with the wrong cell count, or an indented table, which may belong to a list. The same goes for a log heading that's there twice. Pour never "repairs" a table it doesn't understand.

## 8. TUI

### 8.1 Dropdown

On any `dynamic_select` backed by an archive-enabled template. The keys below are proposed. Confirm them against the form keymap during build, since printable characters go to type-to-filter.

| Key | Action |
|---|---|
| `Ctrl+D` | Archive the highlighted on-shelf option. Opens the date prompt (§6.1). On success the option leaves the list and the cursor moves to the next one. |
| `Ctrl+O` | Show or hide archived options. They appear after the on-shelf options, dimmed, with `last_removed` on the right. The archive folder is listed only when this is first pressed for the field. |
| `Enter` on an archived option | The D7 prompt: `[r] restock  [o] use once  [esc] cancel`. `r` runs the restock form (§6.2) as an overlay, then returns to the capture with the option selected. |

Typing an exact archived name into an `allow_create` select and confirming opens the same prompt instead of the inline create flow.

*[As built (step 6a): `Ctrl+D` works only while an archive-enabled select's dropdown is open. "Highlighted" means the field's value, when the list on screen holds it, since `Up` and `Down` write the option into the field. With nothing highlighted or an empty list it does nothing, and on any other field, or a select whose template has no archive table, it does nothing either. It never types a `d` into a field or a search buffer. The footer shows `^D archive` only where it acts. The date prompt names the option, holds today, and takes every key. `Enter` calls archive once, and `Esc` writes nothing. A refused date keeps the prompt open with the reason. Success removes the option from the list and from the `state.json` cache entry for `source`, and highlights the option below it, or above it if it was last. Any other refusal, or a partial outcome, closes the prompt, leaves the list as it was, and shows the operation's message on the status line.]*

*[As built (step 6a): confirming a typed archived name opens the D7 prompt as described. The match ignores case and surrounding spaces, and also matches on the sanitized filename, as the on-shelf check does. `r` reads the note with `shelf::find` and opens the restock overlay: `added` first, holding today, then each restock field labelled with its template prompt and holding its `restock_defaults` value. Each row takes input as the sub-form takes that field type, except that a `Ctrl` letter types nothing. `Enter` on `[ restock ]` calls restock once with every restock field, a cleared one as `""`. After a restock that writes its row, a new value in an `allow_create` `static_select` row joins the template field's `options` in `config.toml`, through the step the sub-form runs after a create. A refused date or value keeps the overlay open. Success, `NoRow` and `MaybeWritten` all leave the note on the shelf, so the field takes the name and the name joins the options and the cache; the last two also put the message on the status line. Any other refusal closes the overlay and leaves the field alone. `Esc` on the prompt or the overlay leaves the field and the typed search text as they were before `Enter`. The date prompt, the D7 prompt and the overlay each take every key, so each is drawn at any terminal size, shrunk to fit with its key hints kept.]*

*[Deviation: the key is `Ctrl+E`, not `Ctrl+O`. Stock zellij takes `Ctrl+O` for its session mode, and Pour already works around zellij taking `Ctrl+S` and `Ctrl+P`. `Ctrl+E` is free in zellij, tmux and GNU screen, and nothing in Pour used it. Every footer hint, doc and test says `Ctrl+E`.]*

*[As built (step 6b): `Ctrl+E` works only while an archive-enabled select's dropdown is open, where the footer shows `^E show archived` or `^E hide archived`. In that one state the footer leaves out the `s save` and `d delete` hints, which don't act with a dropdown open, so `^D` and `^E` both fit at 80 columns. Everywhere else `Ctrl+E` does nothing and types no `e`, as `Ctrl+D` does. The first press in a form lists `<source>/<archive.folder>/` over the active transport, the folder `data::find_archived` reads, and reads the frontmatter of at most 500 listed notes, the cap the priors corpus uses, one request at a time. Over the API that is one listing GET plus one GET per note read, so N archived notes cost 1 + min(N, 500) requests, sent one after another, and the UI waits for them (ADR-003). A read that fails leaves that note undated, and when the API is unreachable the notes after it aren't read. Notes past the cap list last, undated. The list is kept for the rest of the form, so later presses send nothing, and each new dropdown opens with on-shelf options only. The date is the key `archive.keys` names for `last_removed`, and only a `YYYY-MM-DD` value counts; otherwise the row shows `—`. When the row is too narrow for the name and the date, the date is left off. An empty or missing archive folder shows one row, `no archived options`, and any other listing failure goes on the status line and shows nothing. On options from the cache tier or from nothing, the status line says the vault is unavailable. `Up` and `Down` move through the on-shelf options and then the archived ones and write the name into the field, but only `Enter` picks an archived option, through the D7 prompt, with no further request. Leaving the dropdown any other way puts back the value the field held before the highlight moved onto an archived option: `Esc`, `Tab`, `Shift+Tab`, `Ctrl+E`, a preset that skips a `preset_exclude` field, or a new name that opens the sub-form, if the sub-form is then cancelled. A preset saved with `Ctrl+S` meanwhile saves that earlier value. A name already in the field from an earlier `o` stays. `Ctrl+D` does nothing on an archived option and its hint hides. After a restock from the list the name is on the shelf and out of the archived part. After an archive with the list loaded, the option joins the archived part, dated with the removal date just confirmed.]*

### 8.2 Ordering

**Shelf order (the default on archive-enabled fields).** On-shelf options sort oldest first by `archive.order` (§5). Each option shows its age in days on the right, dimmed: `60d` when the value came from the first key (days off roast, for beans), and `154d~` when it came from a fallback key. The `~` means "not a roast date", so a bag with a missing or legacy-format `roast_date` doesn't pass for freshly roasted. The top of the list is the bag to finish first.

This reads frontmatter at form open, but only for on-shelf notes. Archived notes are never read for ordering. Over the API that's one `read_note_json` per on-shelf note, issued concurrently. On the filesystem it's one read per note through the [[ADR-007-Frontmatter-Reader]] parser. If any read fails, those options fall back to the end in listing order, and the form still opens. A shelf of 4 to 10 bags makes this a handful of reads. If it ever shows up in form-open latency, cache the parsed keys in `state.json` beside the listing, invalidated by mtime on disk and by the archive/restock operations themselves.

*[As built (step 7a): on-shelf shelf order is built, in `data::fetch_field_options`, which the TUI dropdown and the options endpoint share. The order is worked out once, at form open, and stays for the rest of the form. A `Ctrl+D` archive removes the option and leaves the rest where they were. An option restocked in the open form goes to the end of the on-shelf list with no age hint until the next form open. The age is whole days from that date to today. An option with no usable date shows `—`, the marker archived rows use. A date after today sorts by its value and shows `0d` (or `0d~`), never a negative number. The hint shares the right-hand column with the archived dates, and a row too narrow for the name, a space and the hint drops the hint. Options from the cache or empty tier are never read, show no hint, and keep the cached order, which is the listing order of the last successful listing. The cache entry keeps holding names only, in listing order.]*

*[Deviation (step 7a): the reads run one at a time with `read_file`, not concurrently with `read_note_json`, as 6b's archived-date reads do, so both transports parse with Pour's own reader. Over the API, N on-shelf notes cost 1 + min(N, 500) requests, one after another. At most 500 notes are read, the cap 6b and the priors corpus use; notes past it sort last, undated. When a read finds the API unreachable, the notes after it aren't read, so an Obsidian that went away costs one timeout rather than one per note.]*

**Recent order (`order = "recent"`).** On-shelf options sort by the last time this field picked them, newest first. Options never picked follow in listing order.

*[As built (step 7b): the order comes from `recent_options.json` as it is when the form opens, and stays for the rest of the form, as shelf order does; a pick saved in the form shows at the next form open. Timestamps are compared as instants. Options with no entry, or one whose timestamp doesn't parse, follow in the order they came, listing order on a `dynamic_select` and config order on a `static_select`, and ties keep that order. A `dynamic_select` sorts in `data::fetch_field_options`, on the transport tier and on the cache tier too, since the sort needs no vault request; a recent field sends its listing and nothing else. A `static_select` sorts in `App::init_form`, so its dropdown and `Left`/`Right` cycling both follow it. On an archive-enabled field, recent order shows no age hint and reads no note frontmatter. `Ctrl+D`, `Ctrl+E`, the D7 prompt and the restock overlay work as on a shelf field, and the archived part still sorts by `last_removed`. A restocked option goes to the end of the open form's list, and a `Ctrl+D` archive removes the option and moves nothing else.]*

**Archived options**, when shown, always sort by `last_removed` descending, whatever `order` says. *[As built (step 6b): archived order is built. Options without a usable date follow in listing order. Step 7a added on-shelf order and left this one as it was.]*

Recent picks go in a new `~/.pour/cache/recent_options.json`, keyed `"<module>.<field>"` → `{ "<option>": "<RFC 3339 timestamp>" }`, and are written after a successful save. It's per machine. Captures submitted through `pour serve` record on the server host. Entries for options that no longer exist are pruned on write.

*[As built (step 7b): the file goes through `JsonStore`, so a write is atomic and a missing or unparseable file reads as empty; the next save after an unparseable read replaces the file with only what that save recorded. A save reads the file at save time, changes only the entries of the fields it records, and writes it back, so a pick another process recorded since the form opened survives, unless the pruning below drops it. Two writers on one host (the TUI and `pour serve`) can still race, and the last write wins. A failed write never fails or undoes the save: the TUI adds a warning to the summary, and the server logs it.*

*What counts as a pick: every visible field in recent order with a non-empty saved value, all stamped with one instant, the TUI's submit time or the server's resolved `captured_at`. A stored timestamp later than that instant stays, so a capture synced late from the PWA's offline queue never pushes down a pick made since. In the TUI, a value counts when it names an option in the field's list at save time the way autocreate decides a value exists (the value or its sanitized filename stem equals a listed option, ignoring case), and it is recorded under the list's spelling. That list includes options restocked or created through the sub-form in this form. A note autocreate created in this submit is recorded under its file stem. A use once records nothing. On the server, a `static_select` records a value that is one of its `options`, and a `dynamic_select` records the note the autocreate step created under its file stem, or else the submitted value, unless it was linked as a use once. A `list = true` value is not split: it counts only when the whole value names an option or a note autocreate created, except that the server records a `dynamic_select`'s whole submitted value. The one-shot never saves a select, so it records nothing.*

*Pruning uses only a list known to be current, for the recorded field only, and the name just recorded always stays. The TUI prunes a `static_select` entry against its config `options`, and a `dynamic_select` entry against the field's options plus the notes this submit created, but only when those options came from a listing that answered. That listing is the one taken when the form opened. So a save can drop the entry for an option created elsewhere since, such as a note `pour serve` autocreated and recorded for the same field while the form was open. Until it is picked again, that option sorts with the never-picked ones. The server prunes a `static_select` entry against its `options` and never prunes a `dynamic_select` entry, since submit lists a source only for autocreate. An archived option is off the shelf, so the next TUI save of that field from a listing that answered drops its entry; restocked later, it sorts with the never-picked options. If no such save falls between the archive and the restock, the old entry survives and the option sorts by it. Entries for other fields, and keys for modules or fields no longer in config, are left alone.]*

### 8.3 Shelf screen

Entry: `pour shelf [<template>]`. With one archive-enabled template it opens that one directly. With several and no argument, it shows a picker. A dashboard key is TBD, since `s` is taken by serve. *[Answered (step 8a): the dashboard key is `a`.]*

*[Deviation (step 8a): a shelf is a template and a folder, not a template. The shelves are every distinct pair of an archive-enabled template and the `source` of a `dynamic_select` whose `create_template` names it, folders compared as `archive_source_warnings` compares them (`\` read as `/`, trailing `/` trimmed). A shelf lists `<source>/` and `<source>/<archive.folder>/`, the folders the dropdown, `data::find_archived` and the 6a prompts use. A template no field names isn't a shelf, and nor is a field whose `source` normalizes to the vault root (validation refuses `/`, so only a lone `\` does). The picker and the header label a shelf with its template name, and with the template name and folder (`bean · Beans`) when the template has more than one shelf.]*

*[As built (step 8a): `pour shelf` with one shelf in the config opens it, and with several shows the picker, sorted by template then folder. `pour shelf <template>` opens that template's shelf when it has one and shows the picker narrowed to its shelves when it has several. A name that isn't a template with a shelf exits 1 and lists the templates that have one. A second argument exits 1 and points at `pour --help`. A config with no shelf exits 1 and says no template with an archive table is named by a field. These checks run after config load and before the transport connects. A config that fails to load exits 1 with the load error, as `pour <module>` does. A module keyed `shelf` no longer opens as `pour shelf`, only from the dashboard. On the dashboard, `a` opens the picker, or the one shelf, and its footer hint (`a shelf`) and help line show only when the config has a shelf. `q` or `Esc` on a shelf goes back to the picker when there is one, and otherwise, like `q` on the picker, to the dashboard or out of Pour, wherever the screen started. The picker sends no vault request.]*

*[Changed 2026-12-28 (#89): the dashboard's `a` follows the highlighted module, not the config. It acts, and its footer hint and help line show, only when the highlighted module has a field on a shelf as the deviation note above defines one (a top-level `dynamic_select` whose template has an archive table and whose `source` isn't the vault root). It opens that module's one shelf directly, or the picker narrowed to that module's shelves, in the same template-then-folder order and with the same labels `pour shelf` gives them. A shelf two modules share opens from either. On any other module, or with no module, `a` does nothing.]*

```
 Shelf · bean                                        4 on shelf · 4 archived
 ─────────────────────────────────────────────────────────────────────────────
 ON SHELF                      bags  added       age
   Nigussie Nare                 1   2026-06-09  154d~
   Frukt - Benjamin Paz          1   2026-08-25   77d~
 ▸ YesPlz - Homestar             2   2026-09-12   60d
   YesPlz - SOE Yirgacheffe      1   2026-09-22   49d~
 ARCHIVED                      bags  removed
   bluebird - Cyesha Honey       1   —
   CC - Cinco de Junio           1   —
   FRUKT - Echemo                1   —
   ShoeBox - JKT Itende Youth    1   —
 ─────────────────────────────────────────────────────────────────────────────
 YesPlz - Homestar · 2 bags · 680 g · $22 · avg 18 days/bag
   added       roast       g    $    source       removed     days
   2026-04-02              340                    2026-04-20   18
   2026-09-12  2026-09-11  340  22   YesPlz web                59
 ─────────────────────────────────────────────────────────────────────────────
 a archive · r restock · enter history · / filter · q back
```

The mockup uses your real shelf as of 2026-11-10, assuming Homestar has been restocked with roast date 2026-09-11. The other three have legacy `roast_date` values (`03/05/26`, `07.15.2026`, `9/11/2026`) that don't parse, so they fall back to `date` and carry the `~`. The archived notes predate the log, so `removed` is unknown until you fill it in.

- **Lists.** On shelf in shelf order (§8.2), then archived. Same archive and restock actions as the dropdown, also as plain `a`/`r` here since there's no text input.
- **History.** The selected option's table rows, with `days` computed (`removed − added`, or `today − added` for the open row).
- **Per-option rollups.** Bag count, sum of every `number` restock column, and average days per closed bag.
- **Footer rollups for the whole template.** Bags this year, totals of `number` columns, and the current shelf count.
- **Flags** on any row where the vault disagrees with itself:
  - a `status` mirror that doesn't match the folder
  - an open row on an archived note, or no open row on an on-shelf note
  - the same name in both folders
  - an unparseable table

  Each flag offers one fix where one exists, such as "set status to match folder" or "close row with date…". The same name in both folders has no automatic fix.

Cost: one listing per folder plus one read per note, capped at 500 like priors. That's fine for an explicit screen and would not be fine at form open.

*[As built (step 8a): opening a shelf lists its folder and its archive folder over the active transport, then reads each listed note with `read_file`, one at a time, before the screen draws (ADR-003). Over the API that is 2 + min(N, 500) + min(M, 500) requests for N on-shelf and M archived notes. At most 500 notes are read per folder. A note past that, or after a read that found the API unreachable (in that folder in 8a, in either folder since 8b), shows `—` in every column its content would fill. A missing folder, or a 404, is an empty list. Any other listing failure shows its message in place of the lists. A note whose read fails shows its name with `—`, and the pane says the read failed. The screen never reads the `state.json` cache, and viewing writes nothing.]*

*[As built (step 8a): the on-shelf list is in shelf order (`data::shelf_order`), whatever `order` a field sets, each row with its bag count, the last row's `added` and the age hint as the dropdown draws it. The archived list is by `last_removed`, newest first, as `Ctrl+E` sorts them, each with its bag count and that key's date or `—`. The archived date comes from the key, not the log, so the screen and the dropdown agree. A name in both folders shows in both lists. `Up`/`Down` move one highlight through both. Lists longer than the screen scroll with `▲`/`▼`, and a narrow terminal drops the right-hand columns before it cuts a name.*

*The bag count is the log's row count, 1 for a note with no log, and `—` for a log `read_log` can't read.*

*The history pane follows the highlight, so the mockup's `enter history` is gone. It shows the log's rows oldest first under the log's header row (so `labels` apply) plus `days`: `removed − added`, or `today − added` for the open last row of an on-shelf note. A blank `removed` above the last row, or on an archived note's last row, shows `unknown` and its `days` is `—` (§6.2). A blank or non-`YYYY-MM-DD` `added` gives `—`. A note with no log shows the row the lazy seed would write and says the first archive or restock writes it. An unparseable log shows `read_log`'s message, with the note's path, in place of the rows. When the pane is short, the newest rows show.*

*The pane's first line: the bag count under the template's count key, the sum of each `number` restock column's numeric cells under the column header, and the average `days` of the closed rows with both dates, rounded to whole days and left out when no row has them. The footer: the rows across both lists whose `added` falls in today's calendar year (a note with no log counts its seed row), the same `number` totals over those rows, and the on-shelf count. Each shelf has its own footer, never a sum across a template's shelves.*

*Keys: `a` on an on-shelf note that was read opens the 6a date prompt, and `r` on any note runs `shelf::find` and opens the 6a restock overlay. Both are the dropdown's own prompts, handled and drawn by the same code (`tui::form::shelf::edit_prompt`, `render_prompt`), so they refuse the same inputs with the same messages. `r` on an on-shelf note closes its open row and appends one, with no move (§6.2). After an operation the note is read again where it now is, over the API with restock's waits for a 404, and shown in that folder's list, highlighted, with the row just written. It leaves the other list, so a listing that lags a move never shows it twice. Partial outcomes follow 6a: after `MaybeWritten` or `NotMoved` an archived note stays on the shelf, and after `NoRow` or `MaybeWritten` a restocked one shows there, each with the operation's message on the status line. An archive drops the name from the `state.json` entry for each spelling of the shelf's `source`, and a restock from the archive adds it to each entry that exists. It makes no entry, since the screen can open before any form has listed the folder, and an entry holding one name would be offered as the whole shelf when a later listing fails. `r` in a terminal smaller than 30 by 10 opens nothing and says so on the status line, as the dropdown's prompt does. The footer lists the keys that act on the highlighted row: `a archive` (on-shelf notes that were read), `r restock`, `q back`. The mockup's `/ filter` was built in step 8c, below.*

*No `src` text names a domain: the title, columns, keys and folders come from the template, the field's `source` and the archive table. "bags" in the mockup is the bean config's `count` key.]*

*[Deviation (step 8a, amended in 8b and 8c): the mockup's `/ filter` was left out of 8a and 8b. Step 8c, scoped after 8b, built it.]*

*[As built (step 8b): flags. A flag is judged from what opening the shelf, or the last operation, read, so flags add no request. A note that wasn't read, or whose read failed, has none. The flags: the status key holds something other than its folder's value (`shelf` value on the shelf, `archived` value in the archive folder; a missing or blank key isn't flagged, since legacy notes have none and the first archive or restock writes it); an archived note whose log's last row has a blank `removed`; an on-shelf note whose log exists with no open row, its last row closed or the table empty; a name in both folders, on both rows; a log `read_log` refuses; a row with both dates whose `removed` is before its `added`; and an archived note whose last row has a `removed` date that the `last_removed` key doesn't hold, missing or different. A note with no log heading can only be flagged for its status or both folders, since the seed row reads as open on the shelf and unknown in the archive. A flagged note has a `!` before its name in its list, in a column that's there only when some note is flagged, so it stays when narrow terminals drop the right-hand columns. The pane names each flag on the highlighted note in words from the archive table and the folders, and for a flag with no fix says what to change by hand. A row that ends before it starts has a `!` before it in the pane, keeps its negative `days`, and is left out of the option's average.*

*Fixes. `f` runs the highlighted note's one fix, and the footer shows `f` and the fix's name only where one applies. Close the row (`f close the last row`): for an archived note with an open row, with or without a status flag, the 6a date prompt opens with today and archive's bounds, titled `Close the last row of '<name>'` with `Enter close`, and a refused date keeps it open with the reason. Confirming writes what archive's rewrite writes, the `removed` cell, the status key's `archived` value, the count key and `last_removed`, and moves nothing (`shelf::close_row`). Finish the move (`f move into <folder>/`): an on-shelf note marked `archived` with its last row closed, §6.1's failed move. A hand restore looks the same, so the pane also offers `r` to keep the note on the shelf. Set the status (`f set <status key> to <value>`): any other status flag. It writes that key and nothing else, and like every rewritten key it loses a trailing comment (§10). An on-shelf note with no open row and no status flag has `r` as its fix, and the pane says so. A name in both folders, an unreadable log, a row that ends before it starts and a `last_removed` that disagrees have no fix, and a note in both folders or with an unreadable log offers none for its other flags either, since `shelf::find` refuses it. When one of its other flags would have a fix, the pane says the key that fixes the rest once that's done by hand. Each fix finds the note again before it writes, and when the state it fixes is gone, because the note changed in Obsidian after the shelf opened, it writes nothing and the status line says what changed. The fixes are in `src/shelf/fix.rs`, each at most one rewrite or one move, and only `close_row` takes today. After a fix the note is read again where it now is and highlighted. Finishing the move drops the name from the `state.json` entry for each spelling of the shelf's `source`, as archive does. A rewrite Obsidian didn't confirm reads the note again and says it may have been written.*

*Also in 8b: on a shelf `pour shelf` opened with no picker, the footer reads `q quit`, since `q` leaves Pour there; elsewhere it stays `q back`. Once a read in either folder finds the API unreachable, no read goes out in either folder, so an Obsidian that went away while the shelf opened costs one timeout, not one per folder. And `pour shelf` explains a `dynamic_select` field left without a shelf because its `source` is the vault root (a lone `\`), naming the module, the field and its `source`. It does so when no shelf remains, in place of "no template with an archive table is named by a dynamic_select field's create_template", and for `pour shelf <template>` when that template has no other field. Config validation is unchanged: `source = '\'` still loads. Refusing it at load is left for the user to decide.]*

*[As built (step 8c): the filter line. `/` on a shelf whose folders were listed, with no prompt open, opens a line in the row above the key hints. While it is open, every printable key types into it, `a`, `r`, `f`, `q` and `/` included. `Backspace` removes the last character. The line holds at most 100 characters, the dropdown search buffer's cap, counted in characters where the dropdown counts bytes. A `Ctrl` letter types nothing, `Ctrl` with `Alt` types its character, which is how Windows reports AltGr, and `Ctrl+C` still quits. `Up`/`Down` move the highlight through the matching rows. `Enter` keeps the filter and closes the line, `Esc` clears it and closes the line, and `/` with a filter kept opens the line holding it.*

*A note shows when its name contains the text, ignoring case, which is the dropdown's test for its options. The text isn't trimmed, and only the name is matched. Both lists narrow with each key. A list with notes and no match says `no match`. An empty list still says `nothing on the shelf` or `nothing archived`, which stays true under a filter. Column widths, the right-hand columns a narrow terminal drops, and the `!` column are worked out from every note, so typing never moves a column. The line takes its row from the pane, or from the lists when the pane has no rows, and the pane keeps the highlighted note's height even when the filter hides that note. So the lists stay the same height when the line opens or nothing matches, and a short terminal drops the same columns either way.*

*The highlight stays on its note while the note matches, and otherwise moves to the first match, on-shelf list first. With no match nothing is highlighted. The pane is empty, and `a`, `r` and `f` do nothing and drop out of the footer. Clearing the filter leaves the highlighted note highlighted, or highlights the first row when nothing was. Under a kept filter, `Up`/`Down` move through matching rows only, a long list scrolls through them, and its `▲`/`▼` count only them. `a`, `r` and `f` act as they do with no filter, and after an operation the filter stays and the note is highlighted in its new place.*

*With the line closed and a filter kept, the first `Esc` clears the filter and the shelf stays open. A second `Esc` goes back to the picker, the dashboard or out of Pour, as `Esc` did before. `q` goes back with or without a filter. The filter belongs to the open shelf. Leaving it drops the filter, and a shelf opened again starts with none. Nothing is saved. The header's counts and the shelf's rollup line ignore the filter, and there is no match count. Filtering sends no request.*

*The footer shows `/ filter` on every shelf whose folders were listed, where `q` still fits after it. Narrower than that, `/ filter` is left out so the key that leaves stays on screen. It shows `↑↓ move`, `Enter keep` and `Esc clear` while the line is open. A kept filter stays on screen in its row with the line closed, so a short list explains itself. The status line's warning covers the last row only, so it never hides the filter. A filter wider than its row shows its end after `…`. The line is in `src/tui/shelf_screen/filter.rs`.]*

## 9. Server and parity

The PWA gets no archive UI in v1 (D9), but the server shares the vault, so it must not undo the TUI's work:

- `GET /api/v1/options/:module/:field` already excludes archived notes (non-recursive listing). It applies the same `order` as the TUI, through the same helper. The per-option age hint is v2, since the response is a list of strings today. *[As built (step 7a): the handler calls `data::fetch_field_options`, so a field in shelf order comes back oldest first, with the same reads the TUI sends. The response shape is unchanged, with no ages. Server autocreate only checks membership, so it lists and sends no ordering reads.]* *[As built (step 7b): a field in recent order comes back sorted by the server host's `recent_options.json`, the order the TUI on that host shows, with the listing as its only vault request. A submit records its recent picks after the write lands. A failed write of the file is logged with the module and the error, and the 201 is what it would have been, with no new warning and no new warning code. The `static_select` lists in `GET /api/v1/config` still keep config order.]*
- Submit autocreate checks the archive folder before treating a value as novel. An archived match links `[[<name>]]` and creates nothing. It's recorded as a use once and reported in the response's warnings (`code: "option_archived"`) so the PWA can say so later.
- The listing and the archived-match check live in one helper, which the TUI, the options handler and the autocreate step all call. The #40 fix goes in the same place.

*[As built: the check is `data::find_archived`, next to `fetch_options_with_tier` in `src/data/mod.rs`. §6.4's notes cover the folder it reads, its subfolder limit, and what happens when the archive folder can't be read. It is a separate function, since the options handler lists on-shelf names only and never reads the archive folder. The TUI dropdown, `autocreate::run` and the server's autocreate step call it. It never reads or writes the `state.json` cache.]*

*[Deviation: the server decides an archived match before it requires `auto_create_inputs`, so a submit naming an archived option links it with or without them. Inputs that are sent are still validated. "Recorded as a use once" means the response warning and nothing stored: no history entry, cache entry or file. The capture writes the value as submitted, as it does for an on-shelf match, and `auto_created` gets no entry for the field. The warning's message holds no typed value and no path. The PWA shows nothing for `option_archived` yet, and still opens its create overlay for an archived name.]*

**v2 sketch, not part of this spec's scope:** `GET /api/v1/options/:module/:field?archived=true`, plus `POST .../archive` and `POST .../restock` wrapping §6.1 and §6.2, and PWA long-press on an option. Keep the §6 functions transport-agnostic and free of TUI types so these are thin.

## 10. Edge cases

- **Hand moves in Obsidian.** Moving a note into or out of `archive/` by hand works. Pour trusts the folder, and the shelf screen flags the stale `status` and the missing log entry. *[As built (step 8b): a note moved into the archive with its row open gets `f close the last row`, which clears both flags. A note moved back to the shelf by hand still says `archived` and has its last row closed, which on disk is exactly what a failed move leaves (§6.1), so `f` offers `move into archive/`. The pane adds that `r` keeps it on the shelf instead: restock writes the status and appends a row. Here the fix reads the status key to pick a direction, which D2 doesn't otherwise do. See §8.3.]*
- **Same name in both folders.** From a hand copy or a sync conflict. The dropdown shows the on-shelf copy. Archive and restock refuse to act on that name and point at the shelf screen. *[As built: the refusal says the name is in both folders, to keep one of the two notes, and to run `pour shelf` to see both. The shelf screen flags both rows and offers no fix for them (§8.3).]*
- **Empty shelf.** Archiving the last on-shelf option leaves an empty list. That is a valid answer, not a cue to serve the cache. Depends on #40.
- **Offline / cache tier.** The cache stores the on-shelf listing only. Archive and restock need a live transport. With none, the keys show "vault unavailable". *[As built: when a field's options came from the cache tier or from nothing, `Ctrl+D` opens no prompt, writes nothing, and the status line says the vault is unavailable. The D7 prompt only opens after the archive folder was read, so it always has a live transport.]*
- **Listing lag after a move.** *[Known limit: over the API, a form opened right after an archive or restock may still list the note where it was, until Obsidian's index catches up with the rename. The dropdown open at the time is updated from the operation's result, not from a new listing. The same goes for `Ctrl+E`: an option archived in this form before its first `Ctrl+E` may be missing from the archive listing until Obsidian catches up. Once the list is loaded, an archive or restock in the same form updates it from the result, and a name on the shelf never shows in the archived part, even if a lagging listing still holds it.]*
- **No `date` key.** Lazy seed leaves `added` blank.
- **Legacy `roast_date` values.** Anything that isn't `YYYY-MM-DD` counts as missing for shelf order, so the option sorts by its fallback key and shows `~`. The next restock writes a valid date. Pour never rewrites the old value on its own.
- **Restock fields missing at top level** (old notes). The seed row leaves those cells blank, and restock defaults are empty.
- **Removal before added.** Rejected at the date prompt.
- **Template without `archive`.** Dropdown behavior is unchanged, and the archive keys do nothing (hidden from the help line).
- **The status line.** *[As built: the TUI has one status style, a yellow `⚠` toast. Archive and restock show nothing there on success, so the toast means something went wrong or only part of the operation happened. A use once chosen with `o` shows nothing either.]*
- **Comments on rewritten keys.** Archive and restock drop a trailing YAML comment from every frontmatter key they rewrite: the status key, the count key, the date key each operation sets, and every restock field. Comments on other lines survive. Update mode has always done the same, since the patcher writes the whole `key: value` line. The comments in §4.2's example on `status`, `roast_date`, `bag_weight_g`, `price`, `source` and `bags` won't survive the first archive or restock.
- **Priors and lookups.** Unaffected. Priors match on capture frontmatter, not on the option's folder. Lookups (not built) must resolve `[[name]]` across a source and its archive, which [[pour-lookup-fields]] should note.
- **Multiple machines.** Archive state lives in the vault, so it syncs with the vault. Recent order is per machine by design. Shelf order comes from the vault, so it matches everywhere.

## 11. Out of scope

- PWA archive UI and endpoints (v2, §9).
- Counting captures per bag by date range. The shelf screen doesn't read capture notes.
- Parsing and normalizing legacy `roast_date` values. Old notes stay as written until their next restock.
- Archiving non-templated `dynamic_select` sources (no template, no config home). Revisit if a real case shows up.
- Multiple open bags of the same option at once.
- A general predicate filter on `dynamic_select`.

## 12. Build order

1. ~~#40: an empty listing is a valid answer. A shared options helper used by all three callers.~~ Done: `data::fetch_options_with_tier`.
2. ~~`format = "date"` on `text` fields (TUI and server validation, `invalid_date` error code).~~ Done, on template `text` fields only (see §5).
3. ~~`move_note` and `rewrite_note` on both transports, with tests for the mtime guard, the API move, and table edits on fixtures shaped like real bean notes.~~ Done, with the changes noted in §7. Nothing calls them yet.
4. ~~Config schema for `[templates.<n>.archive]` and validation.~~ Done, with the deviations noted in §5. Nothing acts on the table yet.
5. Split in two:
   - 5a. ~~§6 operations, including the lazy seed.~~ Done in `src/shelf/`, with the changes noted in §6, and a config rule that the archive key names and `restock` fields are keys Pour can write and find again (§5). Nothing calls them yet.
   - 5b. ~~§6.4's bag-1 seed in autocreate (TUI and server), the archived-match check sharing one helper with the listing (§9), the server's `option_archived` warning, and the `config_version` question. The CHANGELOG entry for the archive table goes here, where the table first changes what Pour writes.~~ Done, with the changes noted in §5, §6.4, §8.1 and §9. The TUI's use once stands in for the D7 prompt until step 6, and the schema is at `config_version` `0.5.0`.
6. Split in two:
   - 6a. ~~`Ctrl+D` and its date prompt, the D7 prompt for a typed archived name, the restock overlay, and a bounded retry on a 404 after restock's move.~~ Done, with the changes noted in §6.2, §6.3, §6.4, §8.1 and §10.
   - 6b. ~~`Ctrl+O` to show archived options, `Enter` on one opening the D7 prompt, and the `last_removed` hint and sort.~~ Done, on `Ctrl+E`, with the changes noted in §6.3, §8.1, §8.2 and §10.
7. Split in two:
   - 7a. ~~Shelf order (`archive.order`, the age hint, the `order` key with `"shelf"` and `"listing"`), with #63's overflow-hint fix.~~ Done, with the changes noted in §5, §8.2 and §9.
   - 7b. ~~`order = "recent"` on `static_select` and `dynamic_select`, and `recent_options.json`.~~ Done, with the changes noted in §5, §8.2 and §9.
8. Split in two:
   - 8a. ~~The shelf screen: `pour shelf [<template>]`, the picker, the dashboard's `a`, the lists, the history pane with `days`, the rollups, and `a`/`r` there.~~ Done, with the changes noted in §8.3.
   - 8b. ~~The flags and their one-key fixes.~~ Done, with the changes noted in §6.1, §8.3 and §10.
   - 8c. ~~`/ filter`, scoped after 8b.~~ Done, with the changes noted in §8.3.
9. ~~Docs: [[field-types]], [[Inline-Note-Creation]], [[The-3-Tier-Data-Fallback]], [[System-Architecture-Overview]], README, and the bean Templater template note in §6.4.~~ Done. [[Guide-Config-to-Vault]] has a section that walks one shelf from config to daily use, including notes that predate the table, with notes copied from a filesystem run. README has an archive config example. [[field-types]] gained the shelf screen, the lazy seed, what archive and restock refuse, and dropped comments under Archive Table, plus the restock check on `format` and the Templater heading rule. [[The-3-Tier-Data-Fallback]] says how the archive folder and the `state.json` cache relate. `resources/POUR.md` has the `order` key, `format = "date"` and the archive table. [[Inline-Note-Creation]] and [[keyboard-shortcuts]] were checked against `src`, and [[keyboard-shortcuts]]'s dashboard `a` row now leaves out a field whose `source` is the vault root. The Templater note in §6.4 is met by the guide's Templater section and the rule in [[field-types#How Pour Templates Relate to Obsidian Templater]]. [[System-Architecture-Overview]] was kept current by steps 3 to 8b, and the release docs pass checks it.

## 13. Open questions

1. Final key choices for §8.1 and the dashboard shelf entry, checked against the keymap. *[Answered for `Ctrl+D` in step 6a. It had no binding of its own in the form. Before, it reached the `d` delete-preset key on the preset row and typed a `d` into fields and search buffers. Now the form catches it first, so it does neither. The shelf entry is still open.]* *[Answered for archived options in step 6b: `Ctrl+E`, not the proposed `Ctrl+O`. See the deviation note in §8.1.]* *[Answered for the shelf entry in step 8a: `a` on the dashboard.]*
2. Should `labels` default to something shorter than field names, or is naming them in config enough? *[Answered (step 8a): naming them in config is enough. A shorter default would change `header_row` for every config that leaves `labels` out, and every log already written would stop matching its columns, which `rewrite_note` refuses.]*
3. Does archiving want an optional undo toast, given that restock already reverses it but adds a row? Current answer: no, fix it in the shelf screen. *[Answered: no toast. The shelf screen's `r` restocks from the archive (step 8a).]*
4. Should config load refuse a `source` that starts with `\`? Validation refuses a leading `/` but accepts `\` and `\Beans`, and a lone `\` normalizes to the vault root, which `pour shelf` leaves out and explains (§8.3, step 8b). Refusing it at load is a one-way door: a config that loads today would stop loading on upgrade. Left for the user (8b's Q3). *[Answered (2026-12-11): no. Validation keeps accepting it, and `pour shelf` explains it.]*
5. Should `f move into <folder>/` stay? Step 8b gives an on-shelf note marked `archived` with its last row closed that fix, which reads the status key to choose a direction, where D2 says the folder decides and Pour never reads `status` (§10). A note moved back to the shelf by hand looks the same on disk, and the pane offers `r` for it. The main session answered 8b's Q1 this way overnight, and it is for the user to confirm. *[Answered (2026-12-11): yes, it stays. The user confirmed 8b's Q1.]*
6. Step 8c, `/ filter` on the shelf screen, isn't scoped. Two calls from 8b carry over to its scoping: in the filter line, `Enter` keeps the filter and `Esc` clears it, and the header counts and the rollup line ignore the filter. *[Answered (2026-12-11), with the user: 8b's two calls stand. With the line closed and a filter kept, the first `Esc` clears the filter and a second goes back, and `q` always goes back. `Up`/`Down` inside the line move the highlight through the matches. Columns are sized from every note, so typing never moves them. The filter belongs to the open shelf, and leaving it clears the filter. Built in step 8c (§8.3).]*

## 14. Cross-references

- [[field-types]]: `dynamic_select`, `allow_create`, autocreate behavior, new `format` and `order` keys
- [[The-3-Tier-Data-Fallback]]: listing, cache, freetext
- [[Inline-Note-Creation]]: autocreate and `create_template`
- [[ADR-007-Frontmatter-Reader]]
- [[pour-habit-capture]]: the guarded frontmatter edit that `rewrite_note` extends
- [[pour-lookup-fields]]: `days_off_roast` from the current-bag `roast_date`
- [[pour-review-priors]]
- Issues: [#39](https://github.com/mads-jm/pour/issues/39) (this feature), [#40](https://github.com/mads-jm/pour/issues/40) (empty listing serves stale cache)
