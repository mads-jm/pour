---
tags:
  - guide
  - config
  - vault
  - onboarding
date created: Sunday, April 5th 2026, 9:34:22 pm
date modified: Saturday, October 3rd 2026, 6:47:17 am
---

# Guide: Adapting Pour to Your Vault

Pour is config-driven — every module, field, path, and template is defined in `~/.pour/config.toml`. This guide walks through mapping that config to __your__ Obsidian vault structure, starting from the default config and building up to fully customized modules.

For the complete field reference, see [[field-types]]. For module patterns, see [[pour-design-spec]].

---

## 1. Establish the Vault Connection

```toml
[vault]
base_path = "/absolute/path/to/your/vault"
```

This is the root — every `path`, `source`, and template path is relative to this. Find it by looking at where your `.obsidian/` folder lives.

__Windows__: Use escaped backslashes or forward slashes.

```toml
base_path = "C:\\Users\\You\\Documents\\MyVault"
base_path = "C:/Users/You/Documents/MyVault"
```

__API (optional)__: If you run the [Obsidian Local REST API](https://github.com/coddingtonbear/obsidian-local-rest-api) plugin, Pour can write via API and fall back to filesystem when Obsidian is closed.

```toml
api_port = 27124
api_key = "your-key"   # or put it in ~/.pour/secrets.toml, or set POUR_API_KEY
```

__Several machines__: If the vault mounts at a different path on each machine, keep `base_path` as the default and add per-OS overrides under `[vault.platform]`. The key is the OS name (`linux`, `macos`, `windows`), and a matching key wins over `base_path`.

```toml
[vault]
base_path = "/home/you/Vault"

[vault.platform]
windows = "D:/Vault"
```

---

## 2. Understand Write Modes

Every module is __append__, __create__, or __update__. This is the most important design decision per module. [[Pour-Types]] explains which kind of signal belongs in which mode.

### Append Mode

Adds content under a heading in an existing note. Best for:
- Daily journals — append thoughts to today's note
- Running logs — add entries to a single note over time
- Task capture — add checkboxes under a heading

```toml
[modules.me]
mode = "append"
path = "Journal/%Y/%Y-%m-%d.md"           # strftime tokens resolve at runtime
append_under_header = "## Log"             # must match an existing heading
append_template = "#### {{time}}\n{{body}}" # {{time}}, {{field_name}} placeholders
```

__Key constraint__: The note must already exist with the target heading. Pour doesn't create the file in append mode — it finds the heading and inserts below it. If the note or the heading is missing, the capture fails on both transports. Daily note plugins (Templater, Periodic Notes) typically handle file creation.

__Mapping to your vault__: Open your daily note template. Find the heading you want to append under. Copy it exactly (including any wikilinks or formatting).

### Create Mode

Generates a new file per entry. Best for:
- Brew logs, recipes, workouts — one note per event
- Fleeting notes — standalone captures
- Anything that becomes its own page in the vault graph

```toml
[modules.coffee]
mode = "create"
path = "Coffee/%Y/%Y-%m-%d-{{bean}}.md"   # {{field_name}} interpolation
```

__Mapping to your vault__: Decide where these notes should live. Use existing folder structures. The path supports both strftime tokens (`%Y`, `%m`, `%d`) and field value interpolation (`{{field_name}}`).

### Update Mode

Changes frontmatter keys on a note that already exists. Best for:
- Daily habits, a yes/no for the day or a running total
- Any property your periodic note template already defines

```toml
[modules.habit]
mode = "update"
path = "Journal/%Y/%Y-%m-%d.md"            # the note must already exist

[[modules.habit.fields]]
name = "water"                             # must match the frontmatter key exactly
field_type = "counter"
prompt = "Water"
unit = "oz"
goal = 96
```

__Key constraint__: Pour never creates the note and never touches its body. The field name is the frontmatter key it writes, with no mapping in between, so match your template's property names. Every field must target frontmatter. A field that targets the body (a `textarea` does by default), a `composite_array`, or `list = true` fails validation, and so do the append-only keys (`append_under_header`, `append_template`, `append_shallow`) and `daily_link`.

Update modules also have a one-shot form that skips the TUI: `pour habit water 16` adds 16 to the current value, and `pour habit water =64` sets it. See [[field-types#`update` mode]] for the full rules.

---

## 3. Map Your Vault Folders to Config Paths

The most common mistake is getting paths wrong. Here's how to audit your vault structure and map it to config.

### Step 1: Identify Your Folder Scheme

Common Obsidian patterns:

| Scheme | Example | How to reference |
|--------|---------|-----------------|
| PARA | `02 - Areas/204 - Cooking/Coffee/` | Use the full relative path |
| Flat | `Coffee/Beans/` | Short relative path |
| Date-nested | `Journal/2026/2026-04-04.md` | Use `%Y/%Y-%m-%d.md` |
| Periodic | `Periodic/Daily/20260404.md` | Use `%Y%m%d.md` |

### Step 2: Map Module Paths

For each module, trace the path from vault root to where notes should land:

```
Vault root
└── 02 - Areas/
    └── 204 - Cooking/
        └── Coffee/
            ├── Beans/          ← dynamic_select source
            ├── Brewers/        ← dynamic_select source (subfolder per category)
            └── Brews/          ← create-mode output path
```

This maps to:

```toml
[modules.coffee]
path = "02 - Areas/204 - Cooking/Coffee/Brews/{{bean}}@{{time}}-%Y%m%d.md"

[[modules.coffee.fields]]
name = "bean"
source = "02 - Areas/204 - Cooking/Coffee/Beans"
```

### Step 3: Verify Source Folders Exist

Every `dynamic_select` field's `source` path must point to an existing folder in the vault. Pour lists `.md` files in that folder to populate the dropdown. If the folder doesn't exist, Pour falls back to the cache, then to freetext input.

Create the folders first, then add at least one `.md` file so the dropdown has content.

---

## 4. Design Your Fields

Fields flow top-to-bottom in the TUI form. Group them by workflow:

1. __Category/selector fields first__ — these control conditional visibility via `show_when`
2. __Conditional fields next__ — equipment, method-specific params
3. __Universal fields__ — fields that appear regardless of selection
4. __Wrap-up last__ — rating, notes, tasting notes

### Field Type Decision Tree

```
Is the set of values fixed and small?
  → static_select (options in config)

Does the set of values come from vault folders?
  → dynamic_select (source = vault path)
  → Add allow_create = true if the user should be able to add new values

Is it a number?
  → number

Is it multi-line text?
  → textarea (defaults to body output)

Is it tabular / multi-row data?
  → composite_array (sub_fields define columns)

Is it a yes/no property?
  → toggle

Is it a total that grows through the day?
  → counter (meant for update mode)

Otherwise:
  → text
```

### Conditional Fields

Use `show_when` to hide fields that don't apply to the current context:

```toml
# This field only appears when brew_method is "Espresso"
[[modules.coffee.fields]]
name = "shot_style"
field_type = "static_select"
options = ["Standard", "Turbo", "Soup"]
show_when = { field = "brew_method", equals = "Espresso" }
```

Use `one_of` when a field should appear for multiple values:

```toml
# Shows for both Pour Over and Immersion methods
[[modules.coffee.fields]]
name = "water_temp_c"
field_type = "number"
prompt = "Water temp (°C)"
show_when = { field = "brew_method", one_of = ["Pour Over", "Immersion"] }
```

The pattern: a controlling `static_select` at the top, then dependent fields gated by its value. Hidden fields are excluded from validation and output — a hidden `required` field doesn't block submit.

### Field-Level Callouts

Textarea fields targeting `body` can be wrapped in an Obsidian callout:

```toml
[[modules.coffee.fields]]
name = "notes"
field_type = "textarea"
prompt = "Tasting notes"
target = "body"
callout = "quote"    # wraps output in > [!quote] block
```

This is separate from the module-level `callout_type` (which controls `{{callout}}` in append templates). Field-level `callout` wraps individual field output.

### Preset Exclusion

Fields that shouldn't be captured or restored by presets (e.g., free-form notes that change every entry) can be excluded:

```toml
[[modules.coffee.fields]]
name = "notes"
field_type = "textarea"
prompt = "Tasting notes"
preset_exclude = true   # skipped when saving/applying presets
```

Use `preset_exclude = true` on:
- `textarea` body fields where content varies every entry (journal thoughts, tasting notes)
- `title` or `name` text fields on create-mode modules where each entry has a unique title

Fields marked `preset_exclude` are still filled and submitted normally — they're just invisible to the preset save/apply cycle.

---

## 5. Wire Up Dynamic Selects

Dynamic selects are Pour's most powerful feature — they connect the config to your vault's living data.

### Basic Setup

```toml
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"           # vault-relative folder
```

Pour lists `.md` files in `<vault>/Coffee/Beans/` and strips the extension to get option names. Subdirectories are excluded.

### Adding Inline Creation

```toml
allow_create = true                # enable novel value entry
wikilink = true                    # wrap output in [[...]]
create_template = "bean"           # open sub-form for structured creation
post_create_command = "templater:run"  # fire Templater after creation
```

This requires a matching `[templates.bean]` section — see step 6.

### Conditional Equipment Selects

For category-dependent equipment (e.g., different brewers per brew method):

```toml
# Each category gets its own dynamic_select pointing to a subfolder
[[modules.coffee.fields]]
name = "brewer"
source = "Coffee/Brewers/Pour Over"
show_when = { field = "brew_method", equals = "Pour Over" }

[[modules.coffee.fields]]
name = "machine"
source = "Coffee/Brewers/Espresso"
show_when = { field = "brew_method", equals = "Espresso" }
```

This pattern is reusable for any domain with category-dependent options.

---

## 6. Templates for Inline Creation

When a `dynamic_select` has `allow_create = true` and `create_template`, typing a novel value opens a sub-form overlay. The template defines what fields to collect and where to save the file.

```toml
[templates.bean]
path = "Coffee/Beans/{{name}}.md"         # {{name}} = the typed value

[[templates.bean.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"

[[templates.bean.fields]]
name = "origin"
field_type = "static_select"
prompt = "Origin"
options = ["Ethiopia", "Colombia", "Guatemala", "Kenya", "Brazil"]
```

__Path tokens__: A template path substitutes `{{name}}` (the typed value, cleaned up for use as a filename) and strftime tokens (`%Y`, `%m`, `%d`). The path must contain `{{name}}`. It can also name any of the template's own fields, which sorts new notes into subfolders by what you pick:

```toml
[templates.brewer]
path = "Coffee/Brewers/{{category}}/{{name}}.md"

[[templates.brewer.fields]]
name = "category"
field_type = "static_select"
prompt = "Brewer category"
options = ["Pour Over", "Espresso", "Immersion"]
```

A field the path uses can't be left empty. A token that isn't `{{name}}` or one of the template's fields fails at load.

`date` and `name` are reserved template field names, because Pour writes both into the new note's frontmatter itself.

### Coordinating with Obsidian Templater

Pour writes frontmatter. Templater adds body content. The bridge is `post_create_command`:

1. Pour creates `Beans/Ethiopia Guji.md` with YAML frontmatter
2. `post_create_command = "templater:run"` fires via the REST API
3. Your Obsidian Templater template reads `tp.frontmatter.roaster`, etc. and adds the body

This separation means Pour handles *data capture* and Templater handles *presentation*. If you don't use Templater, the note still has clean frontmatter — it just won't have body structure.

---

## 7. Archiving Finished Options

A `dynamic_select` offers every note in its `source` folder, so options you'll never pick again pile up: a finished bag of beans, a retired brewer. Deleting the note would break every capture that links to it. An archive table on the template moves a finished option's note into a subfolder the dropdown doesn't list, logs each time the option goes on and comes off the shelf, and brings it back when you buy it again. This section sets up one shelf, for coffee beans. [[field-types#Archive Table]] has every rule, and [[pour-option-archive]] has the design.

### The Config

```toml
config_version = "0.5.0"

[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"
allow_create = true
wikilink = true
create_template = "bean"

[templates.bean]
path = "Coffee/Beans/{{name}}.md"

[templates.bean.archive]
folder = "archive"                                     # required
restock = ["roast_date", "bag_weight_g", "price"]      # required; [] is allowed
heading = "## Bags"                                    # optional, default "## Log"
labels = { roast_date = "roast", bag_weight_g = "g" }  # optional column headers
order = ["roast_date", "last_added", "date"]           # optional shelf order

[templates.bean.archive.keys]                          # optional
count = "bags"                                         # default "stocked"

[[templates.bean.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"

[[templates.bean.fields]]
name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"

[[templates.bean.fields]]
name = "bag_weight_g"
field_type = "number"
prompt = "Bag weight (g)"
default = "250"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"
```

The table goes on the template. Every `dynamic_select` whose `create_template` names `bean` can archive and restock, and nothing goes on the field.

- `folder` is one folder name, not a path. Archived notes move into it, next to the notes on the shelf, so here they go to `Coffee/Beans/archive/`.
- `restock` lists the template fields that change with each bag. Each one gets a column in the log, and a restock asks for it again.
- `heading`, `labels` and `order` can be left out. Then the log sits under `## Log`, each column is headed with its field name, and the shelf lists options by when each last went on the shelf (`last_added`, then `date`).
- `keys` renames the frontmatter keys Pour writes, and every entry is optional. The row-count key defaults to `stocked`. This example calls it `bags`.

Keep the field's `source` the same as the folder in the template's `path`. Pour looks for the archive under `source`, and when the two differ the dashboard opens with a warning naming the module, the field, the `source` and the template's folder.

`format = "date"` makes `roast_date` take a real date written `YYYY-MM-DD`. The sub-form refuses anything else, and so does the restock form. Empty still passes. Shelf order only sorts on dates in that shape, so give every template field that `order` names `format = "date"`.

### Declare `config_version = "0.5.0"`

The archive table needs schema `0.5.0`. Declaring it makes Pour 1.1 and 1.2 refuse the config with "Config version 0.5.0 is not supported by this version of Pour", because they compare the minor version while the major is 0. Pour 1.0.0 and 0.2.x compare only the major, so they load a `0.5.0` config and ignore the table without a word. So does any older build reading a config that still says `0.4.0`. A build that ignores the table writes new beans with no log, and an archived name typed again creates a second note on the shelf. If several machines share the config, keep each of them on a Pour that knows the table.

### What a New Note Holds

Type a bean the dropdown doesn't have and `Enter` opens the sub-form, as in section 6. With an archive table, the note Pour writes also starts its log. This is `Coffee/Beans/Northfold - Hill Lot 7.md` from a run of the config above over the filesystem:

```markdown
---
date: 2026-12-11
name: Northfold - Hill Lot 7
roaster: Northfold
roast_date: 2026-11-28
bag_weight_g: 250
price: 19
status: shelf
bags: 1
last_added: 2026-12-11
---

## Bags

| added | roast | g | price | removed |
| --- | --- | --- | --- | --- |
| 2026-12-11 | 2026-11-28 | 250 | 19 |  |
```

`status`, `bags` and `last_added` are the summary keys, written after the template fields. The log has one row per bag. `added` is the day the bag went on the shelf, the restock fields follow under their labels, and a blank `removed` marks the bag that's open. `bag_weight_g` was left at its `default`, and the cell holds that too.

The Hill Lot 7 examples in this section come from one run on 2026-12-11, so every date in that note's log is that day. On a real shelf they'd be weeks apart.

### Archive and Restock from the Dropdown

With the bean dropdown open, highlight a bean and press `Ctrl+D`. A prompt opens holding today's date, under the log's `removed` header. Change it if the bag ran out earlier, then press `Enter`. The date can't be after today or before the open row's `added`. Pour closes the row, sets `status`, `bags` and `last_removed`, and moves the note into `Coffee/Beans/archive/`. The bean leaves the dropdown, and old brews still link to it, because Obsidian resolves `[[Northfold - Hill Lot 7]]` by name, whatever the folder.

```markdown
---
date: 2026-12-11
name: Northfold - Hill Lot 7
roaster: Northfold
roast_date: 2026-11-28
bag_weight_g: 250
price: 19
status: archived
bags: 1
last_added: 2026-12-11
last_removed: 2026-12-11
---

## Bags

| added | roast | g | price | removed |
| --- | --- | --- | --- | --- |
| 2026-12-11 | 2026-11-28 | 250 | 19 | 2026-12-11 |
```

`Ctrl+E` with the dropdown open lists the archived beans below the rest, dimmed, newest `last_removed` first, with that date on the right. Press `Enter` on one, or type an archived bean's name and press `Enter`, and Pour asks what to do:

```
'Northfold - Hill Lot 7' is archived
r restock  o use once  Esc cancel
```

`o` links the archived note in this capture and changes nothing in the vault, for logging a brew from a bag you already finished. `r` opens the restock form. Its first row is `added`, holding today. Then comes each `restock` field under its template prompt, holding the last bag's value, except that a `format = "date"` field starts empty, since a new bag has a new roast date. `Enter` on `[ restock ]` moves the note back to the shelf, appends a row, rewrites each restock field's key and puts the bean in the field. Here the new bag was roasted 2026-12-05 and cost 21:

```markdown
---
date: 2026-12-11
name: Northfold - Hill Lot 7
roaster: Northfold
roast_date: 2026-12-05
bag_weight_g: 250
price: 21
status: shelf
bags: 2
last_added: 2026-12-11
last_removed: 2026-12-11
---

## Bags

| added | roast | g | price | removed |
| --- | --- | --- | --- | --- |
| 2026-12-11 | 2026-11-28 | 250 | 19 | 2026-12-11 |
| 2026-12-11 | 2026-12-05 | 250 | 21 |  |
```

`bags` is rewritten from the number of rows each time, so a count you edit by hand gets replaced. A restock field you clear in the form writes its key empty and leaves its cell blank.

### The Shelf Screen

`pour shelf` opens the shelf screen, and so does `a` on the dashboard, which only shows on a module with a field on a shelf, such as the one with the `bean` field. A shelf is a template with an archive table plus the `source` of a field that names it. With more than one, a picker comes first. `pour shelf bean` opens the `bean` template's shelf, or a picker of its shelves if it has several.

The screen lists the beans on the shelf in shelf order, then the archived ones, newest `last_removed` first. Below the lists is the highlighted bean's log, with the days each bag lasted and totals for its `number` columns. `a` archives the highlighted bean and `r` restocks it, through the same prompts the dropdown uses. `r` also works on a bean that's still on the shelf, for when you buy the next bag before the last one runs out: it closes the open row on the new `added` date and appends a row, with no move.

A bean whose note disagrees with itself or its folder gets a `!` before its name, and the pane below says what's wrong. Moving a note with a log between folders by hand is one way to get there, since its status key then names the wrong folder. Where a fix exists, `f` runs it, and the footer names it, such as `f close the last row` or `f set status to archived`. One fix needs care. A note you moved back out of `archive/` yourself looks the same as an archive whose move failed, so it offers `f move into archive/`, which would undo your move. Press `r` for it instead: the restock writes the status and appends a row, and the note stays on the shelf. Each key is listed under [[keyboard-shortcuts#Shelf Screen]].

### Shelf Order or Recent Order

The `order` key on the field decides how the dropdown lists its options.

- Without `order`, an archive-enabled field uses `"shelf"`: oldest first by the first date in `archive.order`. With `roast_date` first, the bag with the most days off roast is at the top. Each option shows its age on the right, `13d` when the date came from the first key and `70d~` when it came from a fallback key. Pour reads each on-shelf note's frontmatter when the form opens to sort them, never the archived ones.
- `order = "recent"` puts the beans this field picked most recently at the top, newest first, and the rest follow in folder order. The picks live in `~/.pour/cache/recent_options.json`, one file per machine, and no notes are read.
- `order = "listing"` keeps the order the folder lists them in and reads nothing.

### Templater and the Log Heading

The note Pour writes already holds the log heading and its table, and `post_create_command = "templater:run"` runs after that write. So the Templater template for these notes must not write the log heading itself. With two `## Bags` headings in a note, archive and restock refuse it and write nothing. Other body content, such as a brew log of your own under a different heading, is fine.

### Notes That Predate the Table

A folder you've been using already holds notes with no log and no `status` key, and maybe some you moved into `archive/` by hand. Adding the table rewrites none of them. Before the run above, `Coffee/Beans/` held this note, with a roast date in an older shape, and `Coffee/Beans/archive/` held a second one like it, moved there by hand:

```markdown
---
date: 2026-10-02
name: Northfold - Harvest Blend
roaster: Northfold
roast_date: 03/05/26
bag_weight_g: 250
---
```

- On the shelf, the note is in the dropdown as before. In shelf order, `03/05/26` isn't a `YYYY-MM-DD` date, so the note sorts by the next key in `archive.order` that holds one, here `date`, and shows `70d~`. The `~` says the age didn't come from the first key. A note with no usable date at all goes last and shows `—`.
- In `archive/`, the note is out of the dropdown. `Ctrl+E` lists it with `—` for its date, since it has no `last_removed`, and typing its name opens the restock or use-once prompt instead of creating a duplicate.
- On the shelf screen, each counts as one bag. The pane shows the row the first archive or restock will write, with `added` from the note's `date` key. On the archived one, `removed` reads `unknown`.
- Neither is flagged. A missing status key isn't a flag, and a note with no log is flagged only for a status key that disagrees with its folder, or for having its name in both folders.
- Two kinds of hand-made note are the exception. A note with no `---` frontmatter block, and one that already has a heading spelled like `archive.heading` with no table Pour can read under it, can't be read as a log. The shelf screen flags each as unreadable, and archive and restock refuse it until you fix the note by hand. With the default `heading`, watch for notes that already have a `## Log` section of their own.

The first archive or restock writes the log. This is the shelf note above after `a` on the shelf screen with the date 2026-12-01:

```markdown
---
date: 2026-10-02
name: Northfold - Harvest Blend
roaster: Northfold
roast_date: 03/05/26
bag_weight_g: 250
status: archived
bags: 1
last_removed: 2026-12-01
---

## Bags

| added | roast | g | price | removed |
| --- | --- | --- | --- | --- |
| 2026-10-02 | 03/05/26 | 250 |  | 2026-12-01 |
```

Row 1's `added` came from `date`, and each restock cell was copied from its key, `03/05/26` included. Pour never rewrites a date it can't read: `roast_date` keeps its old value until a restock replaces it with what you type. Restocking the note that was moved by hand writes row 1 with a blank `removed`, since Pour doesn't know when that bag ran out, then appends the new row.

---

## 8. Append Templates

For append-mode modules, the `append_template` controls what gets inserted:

```toml
append_template = "#### {{time}}\n> [!{{callout}}] {{title}}\n> {{body}}"
```

Available placeholders:
- `{{time}}` — current time (HH:MM format)
- `{{date}}` — current date as `YYYY-MM-DD` (`date_format` does not apply here)
- `{{callout}}` — value of `callout_type` on the module
- `{{field_name}}` — any field's value by name

strftime tokens such as `%A` also expand in an append template.

__Matching your daily note structure__: Your template's output should be consistent with the note's existing format. If your daily note uses callout blocks under headings, design the append template to match.

---

## 9. Module Order and Dashboard

```toml
module_order = ["me", "todo", "note", "coffee"]
```

Controls dashboard display order. Modules not listed appear alphabetically after listed ones. Put your most-used modules first for quick access. `Ctrl+Up` / `Ctrl+Down` on the dashboard moves the selected module and writes the new order back to `module_order`.

---

## 10. Icons

Modules and fields support an optional `icon` for visual identification.

### Module Icons

Module icons appear on the TUI dashboard next to the module name. For create-mode modules, they're also written to the output YAML frontmatter as `icon: <value>`, making them queryable by Dataview and compatible with Obsidian plugins like Iconize and Supercharged Links.

```toml
[modules.coffee]
mode = "create"
path = "Coffee/%Y/%Y-%m-%d-{{bean}}.md"
display_name = "Coffee"
icon = "☕"           # shown on dashboard, written to frontmatter
```

Dashboard appearance: `▸ ☕ [coffee]  Coffee`

### Field Icons

Field icons appear next to the prompt label in the TUI form. They are purely cosmetic — not written to output.

```toml
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
icon = "🫘"           # shown in form only
```

Form appearance: `▸ 🫘 Bean*: Ethiopian Guji`

### Format

Icons are free-form strings. Use Unicode emoji (`"☕"`) for widest compatibility, or Iconize pack format (`"LiCoffee"`) if your vault uses the Iconize plugin. Pour stores whatever you configure — it doesn't validate or interpret the value.

---

## 11. Presets

Presets let you save a snapshot of a module's current field values and restore them on future entries. They're designed for workflows where most fields stay the same across entries (same bean, same grinder, same dose) but a few fields vary (tasting notes, entry title).

### How Presets Work

Each module maintains its own preset list, stored in `~/.pour/presets.json`. Presets are per-module — a coffee preset won't appear in the journal form. The phone PWA ([[Guide-Phone-Capture]]) reads and writes the same file.

At the top of every module form, Pour shows a preset row:

```
▸ Preset: ◂ <none> ▸
```

When you apply a preset, Pour resets __all non-excluded fields__ to the preset's saved values. Fields absent from the preset receive their configured `default`. This is deterministic: applying the same preset always produces the same starting state.

### TUI Keybindings

| Key | Action |
|-----|--------|
| `Left` / `Right` on the preset row | Cycle through saved presets (only when the module has no `preset_axes`) |
| `s` on the preset row or the submit button, or `Ctrl+S` from any field | Save the current field values as a preset |
| `d` on the preset row | Delete the selected preset (asks `y/n`) |
| `Ctrl+Left` / `Ctrl+Right` on the preset row | Reorder presets (move selected preset left or right) |
| `p` on the preset row, or `Ctrl+P` from any field | Open the drilldown picker (needs `preset_axes`) |

The preset row is always at the top of the form. Navigate to it with `Up` from the first field, or `Down` from the preset row to enter the form.

### Preset Names and Descriptions

Each preset has a required `name` and an optional `description`. The name is what you cycle through on the preset row. The description is a short sentence that renders as a dim subtitle under the preset name when that preset is selected — useful for disambiguating similar presets (e.g., two espresso recipes on the same machine).

When you press `Ctrl+S` to save, the overlay shows two inputs:

```
Name: V60 - KUltra
Desc: Afternoon pour over — standard 1:15 ratio
```

Use `Tab` (or `Up`/`Down`) to switch between the name and description inputs. `Enter` saves; `Esc` cancels. Saving under a name that already exists asks before overwriting it. The description is optional — leave it blank and nothing extra is written to `presets.json`. Legacy preset files (no `description` key) continue to load unchanged.

For an example `presets.json`, see `resources/presets.json` in the repo.

### Drilldown Picker

Cycling a flat list stops working past a dozen presets. Set `preset_axes` on the module to an ordered list of field names, and Pour groups presets by those fields' values. `p` opens a picker that drills down one axis at a time, and the save dialog suggests a name built from the axis values.

```toml
[modules.coffee]
preset_axes = ["brew_method", "brewer"]
```

See [[pour-preset-hierarchy]] for the full behavior.

### When to Use Presets

Presets pay off most for create-mode modules with many fields that rarely change. A coffee log is the canonical case: bean, grinder, dose, yield, and time are consistent for a given setup, while tasting notes differ every brew. Save one preset per common setup (e.g., "V60 light roast", "Espresso morning shot") and cycle between them at the top of the form.

Append-mode modules with short forms (journal, task) typically don't need presets.

### Configuring Preset Exclusion

See the `preset_exclude` key under [section 4](#4-design-your-fields). Mark fields like `textarea` body content and unique entry titles with `preset_exclude = true` so they aren't overwritten when a preset is applied.

---

## 12. Worked Example: Adapting to a New Vault

Say your vault looks like this:

```
MyVault/
├── Daily/
│   └── 2026-04-04.md          (daily notes with ## Journal heading)
├── Projects/
│   └── ...
├── Recipes/
│   ├── Ingredients/
│   │   ├── Flour.md
│   │   └── Sugar.md
│   └── ...
└── Notes/
    └── ...                    (fleeting notes)
```

Your config might be:

```toml
config_version = "0.5.0"
module_order = ["journal", "recipe", "note"]

[vault]
base_path = "/Users/you/MyVault"

# Journal — append to daily note
[modules.journal]
mode = "append"
path = "Daily/%Y-%m-%d.md"
display_name = "Journal"
append_under_header = "## Journal"
append_template = "#### {{time}}\n{{body}}"

[[modules.journal.fields]]
name = "body"
field_type = "textarea"
prompt = "What's on your mind?"
required = true
target = "body"

# Recipe — create a new recipe note
[modules.recipe]
mode = "create"
path = "Recipes/%Y-%m-%d-{{title}}.md"
display_name = "Recipe"

[[modules.recipe.fields]]
name = "title"
field_type = "text"
prompt = "Recipe name"
required = true
target = "frontmatter"

[[modules.recipe.fields]]
name = "servings"
field_type = "number"
prompt = "Servings"
default = "4"
target = "frontmatter"

[[modules.recipe.fields]]
name = "ingredients"
field_type = "composite_array"
prompt = "Ingredients"
target = "frontmatter"

[[modules.recipe.fields.sub_fields]]
name = "item"
field_type = "text"   # sub_fields take text, number, or static_select only
prompt = "Item"

[[modules.recipe.fields.sub_fields]]
name = "amount"
field_type = "number"
prompt = "Amount"

[[modules.recipe.fields]]
name = "instructions"
field_type = "textarea"
prompt = "Instructions"
target = "body"

# Quick note — fleeting capture
[modules.note]
mode = "create"
path = "Notes/%Y%m%d-{{title}}.md"
display_name = "Note"

[[modules.note.fields]]
name = "title"
field_type = "text"
prompt = "Title"
required = true
target = "frontmatter"

[[modules.note.fields]]
name = "body"
field_type = "textarea"
prompt = "Content"
target = "body"
```

---

## 13. Validation and Testing

After editing your config, test it:

```bash
pour                        # opens dashboard; config errors print and exit
pour <module_name>          # test a specific module form
```

From a source checkout, `cargo run` and `cargo run -- <module_name>` do the same. Pour validates the whole config on load and lists every problem at once. Once the config loads, the dashboard opens with a warnings overlay if a `dynamic_select` source folder is missing, or if an append or update target is missing and its path has no date or field tokens.

Common errors:
- __"dynamic_select requires 'source'"__: `dynamic_select` is missing `source` path
- __"static_select requires 'options'"__ or __"static_select 'options' must not be empty"__: `static_select` has no options
- __"append mode requires 'append_under_header'"__: an append module has no target heading
- __"path must be vault-relative"__: path starts with `/`, `C:\`, or `\\`; a path containing `..` gets __"path must not contain '..' traversal"__
- __"Circular show_when dependency detected"__: field A depends on B which depends on A
- __"create_template references unknown template"__: `create_template` names a template that doesn't exist in `[templates]`
- __"path must contain the {{name}} placeholder"__: a template path has no `{{name}}`
- __"path token '{{…}}' is neither {{name}} nor one of the template's fields"__: a template path has a misspelled token, or one with no matching `[[templates.<name>.fields]]` entry
- __"is not valid on update mode modules"__: an update module uses a key or field shape that belongs to another mode
- __"Config version … is not supported by this version of Pour"__: `config_version` is newer than your build; update Pour

---

## Checklist: New Module

- [ ] Decide mode: `append` (add to existing note), `create` (new file), or `update` (change properties on an existing note)
- [ ] Set `path` using vault-relative path with strftime tokens and/or `{{field}}` interpolation
- [ ] For append: set `append_under_header` matching an exact heading in the target note
- [ ] For append: design `append_template` matching the note's existing format
- [ ] For update: name each field exactly like the frontmatter key it changes
- [ ] Define fields top-to-bottom: selectors → conditional → universal → wrap-up
- [ ] For dynamic_selects: verify source folders exist in vault with `.md` files
- [ ] For allow_create: add `[templates.<name>]` section with path and fields
- [ ] For Templater coordination: set `post_create_command = "templater:run"` and create matching Obsidian template
- [ ] For a shelf: add `[templates.<name>.archive]` with `folder` and `restock`, declare `config_version = "0.5.0"`, and check that the field's `source` is the folder in the template's `path`
- [ ] Set `icon` on the module for dashboard display (and create-mode frontmatter)
- [ ] Set `icon` on key fields for form display
- [ ] Mark notes/textarea fields with `preset_exclude = true` if they shouldn't be part of presets
- [ ] Add module to `module_order` for dashboard positioning
- [ ] Test with `pour <module>`
