---
tags:
  - reference
  - keybindings
  - tui
date created: Saturday, April 25th 2026, 4:19:07 pm
date modified: Saturday, October 3rd 2026, 6:47:20 am
---

# Keyboard Shortcuts

Complete hotkey reference for all Pour TUI screens. Source: `src/tui/dashboard.rs`, `src/tui/form/` (`key/`, `overlays/`), `src/tui/configure/key/`, `src/tui/summary.rs`, `src/tui/shelf_screen/key.rs`, `src/tui/loop_.rs`.

---

## Global

| Key | Action |
|-----|--------|
| `Ctrl+C` | Quit from any screen |
| `Ctrl+J` | Acts as `Enter` on every screen. Terminals that send Shift+Enter as a line feed send this, so Shift+Enter acts as `Enter` there too |

Pasted text arrives as typed characters, so pasting into a field works like typing it.

---

## Dashboard

The main screen reached by running `pour` with no arguments.

| Key | Action |
|-----|--------|
| `Up` / `Down` | Navigate module list (wraps) |
| `Enter` | Launch selected module |
| `e` | Open module settings configurator for selected module |
| `v` | Open vault settings configurator |
| `n` | Add a new module |
| `r` | Refresh transport (re-probe API connection). Only shown in the footer when not on the API, but works either way |
| `o` | Open vault in Obsidian (fires `obsidian://` URL) |
| `a` | Open the shelf screen on the highlighted module's shelves: with one, that shelf, and with several, a picker of them. Only when the highlighted module has a field on a shelf, a top-level `dynamic_select` whose `create_template` has an archive table and whose `source` isn't the vault root (a lone `\`); otherwise it does nothing, and its footer hint (`a shelf`) and help line are hidden. A shelf two modules' fields list opens from either |
| `s` | Serve the PWA. The TUI suspends and the server runs in the terminal on port 8421 until you press `Ctrl+C`. With no request open, the dashboard comes back at once. A request still open 5 s after `Ctrl+C` is stopped, and the dashboard comes back with a warning that a capture sent just before may already be saved |
| `q` | Quit |
| `?` | Toggle help overlay |
| `Ctrl+Up` | Move selected module up in dashboard order |
| `Ctrl+Down` | Move selected module down in dashboard order |

### Path Warnings Overlay

Shown at startup when a module path has problems. It also shows after `s` when the port is in use, the bind fails, the server stops on an error, a request is still open at the 5 s drain limit, or the Ctrl+C handler can't be installed. It takes every key until dismissed.

| Key | Action |
|-----|--------|
| `Enter` | Dismiss and continue to the dashboard |
| `e` | Dismiss and open the configurator for the module named in the first warning |

---

## Form (Module Entry Screen)

Reached by launching a module from the dashboard or via `pour <module>`. The form has a preset row at the top, the visible fields, and a submit row at the bottom.

### General Navigation

| Key | Action |
|-----|--------|
| `Up` | Move to previous row (wraps from preset row to submit row) |
| `Down` / `Tab` | Move to next row (wraps) |
| `Shift+Tab` | Move to previous row |
| `Enter` | Text, number, toggle and counter fields: advance to next row. Select, textarea and composite fields: open their overlay. Submit row: submit |
| `Esc` | Steps back one level: clears a select search, else closes an open dropdown, textarea editor or table, else clears the field's value, else returns to the dashboard. On the preset row or submit row it returns to the dashboard |
| `Ctrl+R` | Collapse or expand the priors panel. A module with a `[modules.<name>.priors]` block shows it. A `create` or `update` module without one gets a zero-config panel when its default `show` keeps a frontmatter field. An `append` module needs the block. View only; never changes values |

Moving between rows with `Up`, `Down`, `Tab` or `Shift+Tab` closes any open dropdown, textarea editor or table.

### Text Fields

| Key | Action |
|-----|--------|
| Printable characters | Insert at cursor (`number` fields accept only digits, `.` and `-`) |
| `Backspace` | Delete character before cursor |
| `Left` / `Right` | Move cursor. A value wider than its row scrolls sideways to keep the cursor in view, with `◂`/`▸` marking hidden text |

### Toggle Fields

| Key | Action |
|-----|--------|
| `Space` | Flip between `true` and `false` (footer hint: `space flip`) |
| `Enter` | Advance to next row |

Other characters are ignored on a toggle.

### Counter Fields

| Key | Action |
|-----|--------|
| `0`-`9`, `.`, `-` | Type an amount to add to the stored value (footer hint: `0-9 add`) |
| `=` | Start the value with `=` to set the stored value instead of adding (footer hint: `= set`) |
| `Backspace` / `Left` / `Right` | Edit as a text field |

### Textarea Fields (Editor Overlay)

| Key | Action |
|-----|--------|
| `Enter` | Open overlay editor (when overlay closed); insert a newline (when open) |
| Printable characters | Insert at cursor (only while the editor is open) |
| `Backspace` | Delete character before cursor |
| `Left` / `Right` | Move cursor (editor open). Long lines scroll sideways to keep the cursor in view |
| `Up` / `Down` | Move cursor between lines (editor open). The editor scrolls to keep the cursor's line in view, with `▲`/`▼` on its border when lines are hidden |
| `Esc` | Close overlay editor |
| `Left` / `Right` | Cycle callout type (when overlay is closed and a callout is active) |
| `t` / `T` | Edit callout title (focused on textarea row with an active callout, overlay closed) |

### Callout Title Editor

| Key | Action |
|-----|--------|
| Printable characters | Insert at cursor (up to 120 characters) |
| `Backspace` | Delete character before cursor |
| `Left` / `Right` | Move cursor |
| `Home` / `End` | Cursor to start or end |
| `Enter` | Confirm title (an empty title clears it) |
| `Esc` | Cancel |

### Select Fields (Dropdown Overlay)

| Key | Action |
|-----|--------|
| `Enter` | Toggle dropdown open/closed |
| `Up` / `Down` | Cycle options while open. The highlighted option becomes the value right away. The list scrolls to keep the highlighted option in view, with `▲`/`▼` at its right when options are hidden |
| `Left` / `Right` | Cycle options inline when dropdown is closed |
| `Esc` | Close dropdown |
| Printable characters | Filter options and open the dropdown (`static_select` or `dynamic_select` with `allow_create = true`) |
| `Backspace` | Trim search buffer (`allow_create = true`) |
| `Enter` (with search text) | Pick the highlighted match. With no match, use the typed text as a new value: `static_select` appends it to the field's `options` in `config.toml`, and a field with `create_template` opens the sub-form overlay instead (`allow_create = true`). On a field whose template has an archive table, a name in the archive folder opens the archived-option prompt instead |
| `Ctrl+D` | Archive the highlighted option: opens the archive date prompt. Only while the dropdown is open, on a `dynamic_select` whose `create_template` has an archive table (footer hint: `^D archive`). On other fields and the preset row it does nothing and types no `d`. On an archived option it does nothing either, and its hint hides. When the options came from the cache, the status line says the vault is unavailable |
| `Ctrl+E` | Show or hide the field's archived options, after the on-shelf ones, dimmed, each with its `last_removed` date on the right (`—` when unknown), newest first. Same fields as `Ctrl+D` (footer hint: `^E show archived` / `^E hide archived`). The first press in a form lists the archive folder and reads each archived note's date (up to 500 notes), and the UI waits for it. Later presses reuse that list. Closing the dropdown hides them again. With an empty or missing archive folder the dropdown says `no archived options`. On other fields, the preset row, text fields, open textareas and search buffers it does nothing and types no `e`. When the options came from the cache, the status line says the vault is unavailable |
| `Enter` on an archived option | Opens the archived-option prompt for it. This is the only way to pick an archived option from the list: leaving the dropdown any other way while one is highlighted puts back the value the field held before. That covers `Esc`, `Tab`, `Shift+Tab`, `Ctrl+E`, a preset that skips the field, and a cancelled sub-form. `Ctrl+S` saves that earlier value into a preset. With search text, `Enter` opens the prompt when the option it would take is archived |

### Archive Date Prompt

Opens on `Ctrl+D`, or `a` on the shelf screen. It names the option and holds today's date as `YYYY-MM-DD`, under the log's `removed` header. It takes every key while open, so it is drawn at any terminal size: in a terminal too small for the whole box, the box shrinks to fit and keeps its key hints, and a long refusal is cut short first. The archived-option prompt below works the same way.

| Key | Action |
|-----|--------|
| Printable characters | Type into the date |
| `Backspace` | Delete character before cursor |
| `Left` / `Right`, `Home` / `End` | Move cursor |
| `Enter` | Archive the option with this date. A date the log refuses keeps the prompt open with the reason |
| `Esc` | Cancel; nothing is written |

### Archived-option Prompt

Opens when `Enter` confirms a typed name that is in the field's archive folder, or on an archived option the dropdown shows after `Ctrl+E`. It takes every key while open.

| Key | Action |
|-----|--------|
| `r` | Restock: open the restock overlay. In a terminal smaller than 30 by 10 the prompt says so and nothing opens |
| `o` | Use once: link the archived note in this capture. Nothing in the vault changes |
| `Esc` | Cancel; the field, the typed text and the dropdown are as they were |

### Restock Overlay

Opens on `r` in the archived-option prompt, or `r` on the shelf screen. The first row is `added`, holding today, then one row per restock field, under its template prompt. Rows take input as they do in the sub-form overlay, except that a `Ctrl` letter types nothing. `Ctrl` with `Alt` still types, since Windows reports AltGr characters such as `@` that way. A new value typed into an `allow_create` `static_select` row joins that template field's `options` in `config.toml` once the restock writes its row, as it does after the sub-form's create.

| Key | Action |
|-----|--------|
| `Down` / `Tab` | Next row (wraps) |
| `Up` / `Shift+Tab` | Previous row (wraps) |
| Printable characters | Type into the row (`number` accepts only digits, `.` and `-`) |
| `Backspace` | Delete character before cursor |
| `Left` / `Right` | Move cursor; on a `static_select` row, cycle options |
| `Enter` | Advance to next row; on `[ restock ]`, restock the option and link it. A refused date or value keeps the overlay open with the reason |
| `Esc` | Cancel; nothing is written |

### Sub-form Overlay (create_template)

Opens when `Enter` creates a new value on a select field that has `create_template`.

| Key | Action |
|-----|--------|
| `Down` / `Tab` | Next row (wraps) |
| `Up` / `Shift+Tab` | Previous row (wraps) |
| Printable characters | Type into the field (`number` accepts only digits, `.` and `-`) |
| `Backspace` | Delete character before cursor |
| `Left` / `Right` | Move cursor; on a `static_select` field, cycle options |
| `Enter` | Advance to next row; on the submit row, create the note |
| `Esc` | Cancel |

### Composite Array Fields (Table Overlay)

The table's per-field presets have two ways in. On the table's own row with the editor closed, bare `s`, `l` and `p` act on them without opening the editor (footer hint: `s save rows  l load  p cycle`). Inside the editor, where letters type into cells, the same actions are `Ctrl+S`, `Ctrl+L` and `Ctrl+P` (hint line: `^S save  ^L load  ^P cycle`). Bare letters come first because some terminals and multiplexers take Ctrl chords before pour sees them: stock zellij takes `Ctrl+P` and `Ctrl+S`.

On the table's row, editor closed:

| Key | Action |
|-----|--------|
| `Enter` | Open table editor overlay |
| `s` | Save the current rows as a per-field preset (name prompt appears) |
| `l` | Open the per-field preset picker |
| `p` | Quick-cycle to the next saved per-field preset |
| `Ctrl+S` / `Ctrl+P` | Form-level meaning, as on any row: save the form as a preset, open the `preset_axes` picker. `Ctrl+L` does nothing here |

The row shows what a key did after its value: a status such as `nothing to save`, `no presets saved for this field`, `saved preset "<name>"`, `preset deleted` or `preset shape adjusted to current schema`, or `from preset: <name>` once you load or save a preset. That names the preset the rows were loaded from or last saved as, and it stays after you edit the rows, so it doesn't mean they still match. Any key clears a status message.

In the editor:

| Key | Action |
|-----|--------|
| Printable characters | Type into the current cell, `s`, `l` and `p` included (`number` columns accept only digits, `.` and `-`) |
| `Backspace` | Delete character before cursor in the cell |
| `Up` / `Down` | Move between rows |
| `Left` / `Right` | Move cursor in the cell; on a `static_select` column, cycle options |
| `Space` | On a `static_select` column, cycle to the next option |
| `Tab` | Advance to next cell (wraps to the next row) |
| `Shift+Tab` | Go back one cell |
| `Enter` (in table) | Insert a new row below the current one |
| `Delete` | Delete current row |
| `Ctrl+S` | Save current rows as a per-field preset |
| `Ctrl+L` | Open the per-field preset picker |
| `Ctrl+P` | Quick-cycle to the next saved per-field preset |
| `Esc` | Close table overlay |

### Per-field Preset Picker (Composite Overlay)

Appears when `Ctrl+L` is pressed inside a composite_array editor, or `l` on the table's row with the editor closed, and the field has at least one saved preset. It works the same either way, and closing it leaves the editor open or closed as it was.

| Key | Action |
|-----|--------|
| `Up` / `Down` | Move selection (wraps) |
| `Enter` | Apply selected preset (replaces existing rows) |
| `Ctrl+D` | Delete selected preset |
| `Esc` | Cancel and close picker |

### Preset Row

| Key | Action |
|-----|--------|
| `Left` / `Right` | Cycle through saved presets (and `<none>`). Only when the module has no `preset_axes` |
| `Ctrl+Left` | Reorder selected preset backward |
| `Ctrl+Right` | Reorder selected preset forward |
| `s` (on preset row or submit row) | Save current form values as preset (name prompt appears). On a table's row, bare `s` saves the table's rows instead (see Composite Array Fields) |
| `Ctrl+S` (any row, a table's row included, unless a textarea editor or table is open) | Save current form values as preset |
| `d` (on preset row, real preset selected) | Delete selected preset (y/n confirmation) |
| `p` (on preset row) / `Ctrl+P` (any row, a table's row included, unless a textarea editor or table is open) | Open the preset picker. Only when the module has `preset_axes`. On a table's row, bare `p` cycles the table's presets instead |

### Preset Picker (`preset_axes`)

Presets grouped by the module's `preset_axes`, one level per axis.

| Key | Action |
|-----|--------|
| `Up` / `Down` | Move selection |
| `Enter` | Open a group, or apply the selected preset |
| `Backspace` / `Left` | Go up one level; at the top level, close |
| `Esc` | Close picker |

### Delete Confirmation Dialog

| Key | Action |
|-----|--------|
| `y` / `Y` | Confirm delete |
| `n` / `N` / `Esc` | Cancel |

---

## Shelf Screen

Opened with `pour shelf [<template>]`, or `a` on the dashboard ([[pour-option-archive]] §8.3). A shelf is a template with an archive table and a folder a `dynamic_select` lists it from.

### Shelf Picker

Shown when there is more than one shelf to choose from: every shelf, with `pour shelf <template>` that template's, and from the dashboard's `a` the highlighted module's.

| Key | Action |
|-----|--------|
| `Up` / `Down` | Move |
| `Enter` | Open the highlighted shelf. It lists the folder and its archive folder and reads each note, and the screen waits for it |
| `q` / `Esc` | Back to the dashboard, or out of Pour when started from `pour shelf` |

### Shelf

The on-shelf options, then the archived ones, with the highlighted option's log and rollups below. The footer shows only the keys that act on the highlighted row.

| Key | Action |
|-----|--------|
| `Up` / `Down` | Move through the on-shelf list, then the archived one. The history pane follows. Under a filter, only the rows it shows |
| `a` | Archive the highlighted option: opens the archive date prompt. On-shelf options that were read only |
| `r` | Restock the highlighted option: opens the restock overlay. On an archived option it comes back to the shelf; on an on-shelf one, its open bag is closed on the new `added` date and a new row is added. In a terminal smaller than 30 by 10 the status line says so and nothing opens |
| `f` | Run the highlighted option's fix, when it is flagged and one exists. The footer names it: `f close the last row` (an archived option whose last row is open: opens the date prompt, titled `Close the last row of '…'`, then writes what an archive writes, without moving it), `f set status to …` (writes the status key to the folder's value), or `f move into archive/` (an on-shelf option marked archived with its last row closed: moves it, writing nothing else; if you moved it back to the shelf yourself, press `r` instead). If the note changed since the shelf opened, nothing is written and the status line says what changed. Elsewhere it does nothing |
| `/` | Open the filter line, above the footer. Both lists narrow to the options whose name holds the typed text, ignoring case. Every printable key types into the line, `a`, `r`, `f`, `q` and `/` included, and `Backspace` removes the last character, up to 100 characters. `Up` / `Down` move through the rows that match. `Enter` keeps the filter and closes the line, and `Esc` clears it and closes the line. `/` with a filter kept opens the line holding it. With no match nothing is highlighted, and `a`, `r` and `f` do nothing. The header counts and the rollup line ignore the filter, and leaving the shelf drops it |
| `q` / `Esc` | Back to the picker, or with no picker, to the dashboard or out of Pour, wherever the screen started. With a filter kept, the first `Esc` clears it and the shelf stays open, and a second `Esc` goes back. `q` goes back with or without a filter. The footer says `q quit` where it leaves Pour, and `q back` everywhere else |

A flagged option has a `!` before its name, and the panel below lists its flags in words. An on-shelf option with no open row and nothing else to fix has `r` as its fix, and the panel says so. A flag with no fix says what to change by hand.

The date prompt and the restock overlay are the same ones the dropdown opens, with the same keys. A `Ctrl` letter does nothing on the shelf, except in the filter line, where `Ctrl` with `Alt` types its character, as AltGr does on Windows. `Ctrl+C` still quits.

---

## Summary (After Submit)

| Key | Action |
|-----|--------|
| `Enter` | Back to the dashboard |
| `a` | Start another entry in the same module |
| `o` | Open the written note in Obsidian |
| `q` | Quit |

---

## Configure (Module and Vault Settings)

Reached via `e` (module settings) or `v` (vault settings) from the dashboard.

### Settings List Navigation

| Key | Action |
|-----|--------|
| `Up` / `Down` | Navigate settings rows |
| `Enter` | Act on selected setting: text and identifier rows start editing, path rows open the vault browser, toggle rows cycle options, list rows open the list editor, quick-select rows open the quick-select overlay, link rows (Fields, Sub-fields) open that sub-screen |
| `e` | Start freetext editing on any field (including Path and Identifier) |
| `s` | Save settings to `config.toml` and stay on the screen (not available in New Module mode) |
| `d` | Delete the entire module (ModuleSettings only; y/n confirmation) |
| `?` | Open placeholder help overlay (Path fields only) |
| `Esc` | Leave without saving: field editor goes back to the field list, sub-field editor to the sub-field list, everything else to the dashboard |

### New Module Mode

| Key | Action |
|-----|--------|
| `Ctrl+S` | Save the new module definition |
| `Esc` | Cancel and discard the new module |

### Freetext Edit Mode (Active when Editing a Field Value)

| Key | Action |
|-----|--------|
| Printable characters | Insert at cursor (Identifier fields accept only `a-z`, `A-Z`, `0-9`, `_` and `-`) |
| `Backspace` | Delete character before cursor |
| `Left` / `Right` | Move cursor |
| `Enter` | Confirm edit |
| `Esc` | Cancel edit, restore original value |
| `?` | Open placeholder help overlay (Path fields only) |

### List Editor (Options Arrays)

One option per line.

| Key | Action |
|-----|--------|
| Printable characters | Insert at cursor |
| `Enter` | New line |
| `Backspace` | Delete character before cursor; at line start, join with the previous line |
| Arrow keys | Move cursor |
| `Ctrl+S` | Keep the edited list |
| `Esc` | Discard changes |

### Quick-select Overlay (Callout Type)

| Key | Action |
|-----|--------|
| Option hotkey | Pick that option |
| `Backspace` | Clear the value |
| `Esc` | Close |

### Confirmation Dialog

| Key | Action |
|-----|--------|
| `y` | Confirm delete |
| `n` / `Esc` | Cancel |

### Field List (Sub-screen within Module Settings)

| Key | Action |
|-----|--------|
| `Up` / `Down` | Navigate fields |
| `Ctrl+Up` | Reorder field upward |
| `Ctrl+Down` | Reorder field downward |
| `n` | Add a new field |
| `d` | Delete selected field (y/n confirmation) |
| `Enter` | Open field editor for selected field (on `< Back`, return to module settings) |
| `Esc` | Return to module settings |

### Sub-field List (Within a composite_array Field Editor)

| Key | Action |
|-----|--------|
| `Up` / `Down` | Navigate sub-fields |
| `Ctrl+Up` | Reorder sub-field upward |
| `Ctrl+Down` | Reorder sub-field downward |
| `n` | Add a new sub-field |
| `d` | Delete selected sub-field (y/n confirmation) |
| `Enter` | Open sub-field editor |
| `Esc` | Return to field editor |

---

## Browse (Vault Directory Browser)

Opened from path fields inside the configurator. It lists directories only.

| Key | Action |
|-----|--------|
| `Up` / `Down` | Navigate directory entries |
| `Enter` | Descend into the selected directory (`..` goes up) |
| `Tab` | Use the selected directory as the value. For a module `path`, Pour appends `/{date_format}.md` and drops into freetext edit so you can adjust the filename |
| `Backspace` | Go up one directory level |
| `Esc` | Cancel and return to configurator |

---

## Preset name Overlay

Appears when saving a preset. It has a name line and a description line.

| Key | Action |
|-----|--------|
| Printable characters | Type into the focused line (name up to 50 characters, description up to 120) |
| `Backspace` | Delete character |
| `Left` / `Right` | Move cursor |
| `Tab` / `Shift+Tab` / `Up` / `Down` | Switch between name and description |
| `Enter` | Save preset. If the name belongs to a different existing preset, asks first; press `Enter` again to overwrite |
| `Esc` | Cancel |

---

## Help Overlay

Opened via `?` from the dashboard or a path field in the configurator. The dashboard's lists its keys, `a` only when the highlighted module has a field on a shelf.

| Key | Action |
|-----|--------|
| `?` / `Esc` | Close help overlay |
