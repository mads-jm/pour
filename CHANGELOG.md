# Changelog

All notable changes to this project will be documented in this file.

Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versioning follows [Semantic Versioning](https://semver.org/).

---

## [Unreleased]

### Added

- **Option archive, first part: `[templates.<name>.archive]` and what autocreate does with it (#39).** The table goes on a template, and every `dynamic_select` whose `create_template` names that template gets it. It has two required keys. `folder` is the child folder archived notes live in, next to the shelf notes, such as `Beans/archive/`. It must be one folder name that every OS accepts and that doesn't start with `.`. `restock` lists the template fields copied into each row of the note's log, in column order, and may be `[]`. Optional keys: `heading`, the line the log sits under, default `"## Log"`, which must be one Markdown heading line. `labels` renames columns, keyed by a restock field, `added` or `removed`. No label may be empty, and no two headers may come out the same. `[templates.<name>.archive.keys]` names the frontmatter keys and values Pour writes: `status` (default `status`), the values `shelf` and `archived` that go in it (defaults `shelf` and `archived`, and they must differ), `count` (default `stocked`), `last_added` and `last_removed` (defaults the same). No entry can be empty or padded with spaces. The four key names must differ from each other, from `date` and `name`, and from the template's fields. They and the `restock` fields can't hold a `:` or a line break or start with `#` or `-`, since Pour couldn't find such a key again after writing it. Config load refuses a table that breaks any of these. When a field's `source` isn't the folder of its template's `path`, the dashboard's startup overlay warns, since notes the template creates wouldn't be listed there. Other keys in the table are ignored.

  A note autocreate makes through such a template, from the TUI sub-form or `pour serve`, now starts with its log. Next to the frontmatter it always had, the status key holds the `shelf` value, the count key holds `1`, and `last_added` holds the same date as `date`. Below the frontmatter come the log heading, a header row (`added`, the restock fields, `removed`) and one open row: today's date, each restock field's value as the frontmatter got it, which is the typed value or else the field's `default`, and a blank `removed`. A `|` in a value is written `\|` in its cell. The TUI and the server write the same bytes. A template without the table writes what it wrote before, and so does the bare stub a field without `create_template` gets. If `post_create_command` runs Templater on the new note, **the Templater template must not write the log heading itself**. The log is already in the note, and with the heading twice, archive and restock refuse the note.

  Typing a name that is already in the archive folder no longer makes a second note by that name. Before Pour treats a value as new, it lists `<source>/<folder>/` through the active transport and compares names the way autocreate already checks for an existing note: the whole name must match, ignoring case and surrounding spaces, and the cleaned-up filename is tried too. Nothing is created for a match. In the TUI, `Enter` on the typed name asks what to do instead of opening the sub-form (see the next paragraph). A value that reaches submit without the dropdown, such as one a preset filled in, is linked for this capture only without asking, nothing in the vault changes, and the summary says `'<name>' is archived; linked without restocking`. On `pour serve` the capture saves with the value as submitted, `auto_created` has no entry for it, and the response carries a warning with code `option_archived` and the field name. That happens whether or not the submit carries `auto_create_inputs`. The PWA shows nothing for `option_archived` yet, and it still opens its create overlay when you type an archived name. The archive folder is read only when a value would otherwise be new, never when a form opens. A missing archive folder, or a 404 from the Local REST API, means nothing is archived. Any other failure to read it, such as a network error, a 5xx or a permission error, means Pour can't rule out a duplicate, so it creates nothing. The TUI shows the error and keeps your typed text, or at submit saves the capture and puts the error in the summary. `pour serve` saves the capture with an `autocreate_failed` warning. One limit: a template whose `path` routes notes into subfolders, like `Brewers/{{category}}/{{name}}.md`, keeps one archive folder per subfolder, and Pour reads only the one under `source`. A name archived in `Brewers/Pour Over/archive/` still gets a new note.

  Archiving and restocking from the TUI dropdown. On a select whose template has the table, `Ctrl+D` with the dropdown open archives the highlighted option, and the footer shows `^D archive` there. A one-line prompt names the option and holds today's date. Change it if the bag ran out earlier, then press `Enter`. Pour closes the open log row on that date, sets the status, count and `last_removed` keys, and moves the note into the archive folder. The option leaves the dropdown and the cached listing, and the highlight moves to the next option. `Esc` cancels. A date in the future, not written `YYYY-MM-DD`, or before the open row's `added` keeps the prompt open with the reason, and nothing is written. When the dropdown's options came from the cache because the vault couldn't be listed, `Ctrl+D` says the vault is unavailable and does nothing. On every other field and on the preset row, `Ctrl+D` now does nothing, where before it typed a `d` or, on the preset row, asked to delete the preset. Overlays that take their own keys, such as the sub-form and the table editor, are unchanged. Typing an archived name and pressing `Enter` opens a prompt: `r` restock, `o` use once, `Esc` cancel. `o` links the archived note for this capture and changes nothing in the vault. `r` opens a restock form with `added`, holding today, and each `restock` field under its template prompt, holding the note's current value. A `format = "date"` field starts empty, since a new bag has a new date. Confirming moves the note back to the shelf, adds a row, sets each restock field's key, and fills the field with the name, so submit creates nothing. A field you clear is written as an empty key and a blank cell. A new value typed into an `allow_create` `static_select` row joins that field's `options` in `config.toml`, as in the sub-form. A refused date or value keeps the form open with the reason. In a terminal smaller than 30 by 10, `r` says so and writes nothing. Success shows no message. **Each of these rewrites your note.** Restock adds a row and leaves the closed one, so an archive followed by a restock doesn't give back the same file, and a trailing YAML comment on a key either one rewrites is dropped.

  When only part of an operation lands, the status line says so and the dropdown follows where the note is. If Obsidian doesn't confirm an archive's rewrite, Pour doesn't move the note and says it may be marked archived while still on the shelf. If the rewrite lands and the move fails, it says the note is marked archived but still on the shelf. Either way the option stays in the dropdown. If a restock's move lands and its rewrite fails, the note is back on the shelf without a new row, and if Obsidian doesn't confirm the rewrite, the row may or may not be there. Either way the name is filled in and listed. Over the Local REST API, Obsidian can answer 404 for a note it hasn't seen moved yet, so restock retries that one GET up to four times within 400 ms before reporting the missing row. Known limit: over the API, a form opened right after an archive or restock may still list the note where it was until Obsidian catches up.

  Seeing what's archived. On the same selects, `Ctrl+E` with the dropdown open shows the field's archived options after the on-shelf ones, dimmed, newest first by the date each was archived, with that date on the right, or `—` when the note's `last_removed` key is missing or isn't `YYYY-MM-DD`. The footer shows `^E show archived`, then `^E hide archived`, and a second press hides them. To make room at 80 columns, the footer drops the `s save` and `d delete` hints in this one state, since neither key does that with a dropdown open. The first press in a form lists the archive folder and reads each archived note's date, up to 500 notes, one request at a time, and the screen waits for it. Notes past 500, or whose read fails, show `—` and come last. Later presses in the same form reuse the list. Closing the dropdown hides them again. An empty or missing archive folder shows `no archived options`, and any other listing failure goes on the status line. With search text, the archived options are filtered too, and a name that is also on the shelf shows once, as on-shelf. `Up` and `Down` move onto archived options, but only `Enter` picks one: it opens the same restock or use-once prompt, with no further request. Leaving the dropdown any other way puts back the value the field had: `Esc`, `Tab`, `Shift+Tab`, `Ctrl+E`, a preset that skips the field, or a new name that opens the sub-form, if you then cancel it. `Ctrl+S` there saves that earlier value into the preset, not the highlighted one. `Ctrl+D` does nothing on an archived option, and its hint hides there. Archived names never go into the cached listing, and `Left`/`Right` with the dropdown closed never reach them. When the options came from the cache, `Ctrl+E` says the vault is unavailable. `Ctrl+E` no longer types an `e` into text fields, open textareas or search buffers, or does anything else outside an archive-enabled dropdown. Overlays that take their own keys, such as the sub-form and the table editor, are unchanged. Known limit: over the API, an option archived in this form before the first `Ctrl+E` may not show up yet if Obsidian hasn't caught up with the move.

  Shelf order. On those selects the on-shelf options now list oldest first, so the bag to finish first is at the top, and each shows its age on the right, dimmed. `archive.order` in the table lists the frontmatter keys holding dates, first choice first, such as `["roast_date", "last_added", "date"]`. Each option sorts by the first key that holds a `YYYY-MM-DD` date, and its hint reads `60d` when the date came from the first key and `154d~` when it came from a later one, so a bag with no usable roast date doesn't pass for fresh. Without `archive.order`, options sort by the `last_added` key, then `date`. A trailing YAML comment doesn't stop a date counting (`roast_date: 2026-04-02  # first bag`), and that goes for the archived dates `Ctrl+E` shows too. A value in another format, such as `03/05/26`, counts as missing, and Pour never rewrites it. An option with no usable date shows `—` and goes last, in listing order, and so do ties. A date after today shows `0d`. When a row is too narrow for the name and the hint, the hint is dropped. The archived dates `Ctrl+E` shows sit in the same column. Pour reads the dates when the form opens, one on-shelf note at a time over the transport that listed them, up to 500 notes, and the form waits for them; over the Local REST API that's one request per note after the listing. Archived notes aren't read. A read that fails leaves that option undated, and an unreachable Obsidian stops the reads. Options that came from the cache keep their cached order with no hint, and the cache still holds names only. The order stays put for the rest of the form: an option you restock there goes to the end with no hint until the next form. `GET /api/v1/options` returns the same order for these fields, still as a list of names. A field can keep the folder's order with `order = "listing"` on its `[[modules.<name>.fields]]` entry; `order = "shelf"` is the default on these fields and is refused on any other. **A config with `order` on a field that isn't a `static_select` or `dynamic_select` now fails to load,** where before Pour ignored it. An `archive.order` that is empty or lists a key twice fails to load. An entry that isn't `date`, the `last_added` or `last_removed` key, or a `format = "date"` field of the template loads with a warning in the dashboard's startup overlay and in the configure screen's status line after a save.

  Recent order. `order = "recent"` now loads on a `static_select` and on a `dynamic_select`, archive table or not, and lists the options that field picked last at the top, newest first, with the rest after them in config or listing order. On an archive-enabled field it replaces shelf order and shows no age hint. `order = "listing"` also loads on a `static_select`, where it means config order, as no `order` does. Pour now writes `~/.pour/cache/recent_options.json` after each save that has a recent field: for each such field, the option it saved and when. A saved value counts when it names an option in the field's list, matched the way autocreate matches, or a note autocreate just made; a use once of an archived option counts for nothing. A failed write of the file never undoes the save: the TUI adds a warning to the summary. The file is per machine. `pour serve` records captures on its own host, logs a failed write and answers 201 as usual, and `GET /api/v1/options` returns a recent `dynamic_select` in the same order the TUI shows on that host. The order is set when the form opens. Deleting the file puts every recent field back in config or listing order.

  `config_version` is now `0.5.0`, and `pour init` writes it. A config declaring `0.4.0` or lower still loads. The version check only protects you once your config says `config_version = "0.5.0"`: then an older Pour refuses the file instead of running without the archive behavior. An older Pour reading a config that still says `0.4.0` ignores the archive table without a word.
- **The `pour serve` banner says how to get the offline queue on a phone (#69).** The box now says the plain `http://` address it prints has no offline queue, that the queue needs HTTPS, and gives the phone guide's address, `https://pour.madigan.app/03-guides/guide-phone-capture.html`. The dashboard's `s` handoff prints the same box. The guide gains a section, Offline Capture Over HTTPS, on putting `tailscale serve` or Caddy in front of `pour serve`: what each needs, why the proxy must forward at the root of the host, how to get the token onto the HTTPS page, and how to check the queue works. Pour itself still serves plain HTTP.

### Changed

- **A `create` submit whose path already holds a note now gets `409 note_exists`, not `500 write_error` (#67).** `POST /api/v1/submit/{module}` answers it that way over the filesystem and over the Obsidian API, and the note is still left alone. `error.message` names the vault path, as in `A note already exists at Coffee/20260425.md.`, and there are no `details`. The code is final, so a client that retried 5xx should not retry it, and one that matched `write_error` for a collision now sees `note_exists`. The other 409, `idempotency_replay_in_flight`, is still worth retrying, and a client tells the two apart by `error.code`. Every other write failure is still `500 write_error`. The TUI's wording doesn't change. A bare stub whose path holds a note is still an `autocreate_failed` warning on a 201.

### Fixed

- **`pour --version` and `pour --help` work, even with a broken config (#70).** Before, every first argument other than `init` and `serve` was taken as a module name, so `pour --version` loaded the config and failed with `unknown module '--version'`. Now `pour --version` or `-V` prints `pour <version>` and `pour --help` or `-h` prints the usage text. Neither loads the config or touches `~/.pour/`. **Any other first argument starting with `-` is now a usage error** that exits 1 and points at `pour --help`, so a module whose key starts with `-` can no longer be opened as `pour <key>`. It still opens from the dashboard. Only the first argument counts, so `pour habit water -8` still subtracts 8, and `pour init` and `pour serve` keep their own flags.
- **The `▲`/`▼` scroll hints no longer cover the text of the row they sit on (#63).** On every scrolling list, a long row lost the character under the hint and then carried on past it. In the select dropdown, the path placeholders overlay and the vault browser, the hints now sit on the box's top and bottom borders, where the text editor already put its own, so every row keeps all its columns. On the borderless lists, the form, the dashboard's modules and the configure screen's settings, fields and columns, the row a hint is on stops two columns short, the hint, then a blank.
- **A select's dropdown no longer crashes Pour in a terminal 1 to 5 columns wide (#73).** With a dropdown open and more options than fit, drawing the form panicked. Too narrow for the box, the dropdown now draws nothing, as it already did when too short. That covers a dropdown left open behind the archived-option prompt too.
- **Typing in the table editor no longer lands at the start of a filled cell (#64).** The editor took its cursor from wherever the form's last field left it, often the start of the cell, sometimes the middle. Open a table that already had `salt` in its first cell, type `ed`, and the cell read `edsalt`. The same happened after loading a per-field preset with the editor open, and after `Delete` removed a row. The cursor now goes to the end of the cell the editor lands on, so you get `salted`. The editor still draws no caret.
- **The sub-form overlay no longer vanishes when the terminal shrinks while it's open.** It kept taking every key with nothing on screen. Now it shrinks to fit: its rows scroll to keep the active one shown, and the key hints shorten to `Esc cancel  Enter submit`. The new archive date prompt, archived-option prompt and restock overlay are drawn the same way at any size.
- **Update mode no longer breaks a frontmatter value that runs over several lines.** When pour wrote to the file directly, setting a key whose value wrapped onto the next line, or left a quote or bracket open, replaced the first line and left the rest behind. Pour now refuses that key with the error it already gave for block lists and scalars, and leaves the value alone. An empty key with an indented comment under it was refused too, and now works. A `#` now starts a comment only after a space or a tab, as in YAML. A `#` after a no-break space used to count too, which could make a closed bracket or quote look unfinished, and Pour refused the key.
- **A template `path` with a stray `%` now creates its note, and every path reads `%` the way chrono does (#61).** An autocreate template `path` such as `100% off/{{name}}.md` used to fail the create. It now goes through the same escape pass as a module `path`, so the `%` stays literal. This replaces the [1.2.0] upgrade note that told you to write `%%` there, though `%%` still works. The escape pass also learned the specifiers chrono formats that it used to leave as text: `%j` (day of the year), `%q` (quarter) and a padding modifier before a number (`%-d`, `%_d`, `%0e`). A single one of those in a module `path` or an `append_template` now expands where it used to be written literally, so those captures move: `Log/%j/n.md` writes `Log/343/n.md` on 9 December 2026, where it used to write a folder named `%j`. `append_template` text changes too: `100%quality` writes `1004uality` in December. Write `%%` to keep a literal `%`, as in `%%j`. A template `path` that already used `%j`, `%q` or a padding form writes where it did before.
- **Note names drop a trailing dot or space and refuse more Windows device names (#71).** A typed value ending in `.` or a space now gets a note without it: `Foo.` creates `Foo.md`, where it used to create `Foo..md`. A control character, such as a tab or a pasted newline, becomes `-`. A device name with an extension, such as `CON.txt` or `nul.tar.gz`, is refused as a note name, as `CON` already was. In a module `path`, a filename that is a device name, judged on the text before its first `.` (`Coffee/CON.md`, `con.txt.md`, `Notes/CON`), now fails the write in every mode with an error naming the path, where Linux used to write it. A module path like `Notes/{{title}}` with title `Done.` now writes into a `Notes/Done/` folder, as title `Done` already did. An existing note found only through the old name stops matching: with `Foo-..md` on the shelf and no `Foo`, typing `Foo:.` now creates `Foo.md`. A value typed exactly as a note is named still matches it, so an existing `Foo..md` is still found by typing `Foo.`. An `archive.folder` that ends in `.`, holds a control character, or names a device with an extension, such as `con.old`, now stops the config loading.
- **Update mode reads a value with a trailing comment (#72).** `glasses: 3  # water` used to read as `3  # water`, so a counter add failed with "cannot increment", and a toggle written `done: true  # checked by hand` showed no state in the form. Both now read the value before the comment. A `#` inside quotes, or with no space before it, is still part of the value. Pour drops the trailing comment from any line it rewrites. A commented toggle loses its comment the first time the form is saved, even when only another field changed, because the form rewrites every toggle it showed.
- **The PWA no longer queues a capture that can never save (#67).** A fresh submit whose note already exists keeps the form and its values and toasts the server's message naming the path, with or without a service worker, and nothing is queued. A queued capture whose sync gets `note_exists` leaves the queue, the badge drops by one, and the page shows a notice naming the module and the path. The notice stays until you tap it, and two of them stack. It isn't stored anywhere, so a reload before you read it loses it, and the capture is already gone from the queue. That includes a capture v1.2.0 queued on `write_error` for a collision: it leaves on the first sync against this server. A sync that gets any other 4xx, `idempotency_replay_in_flight` included, keeps the capture queued as before. The shell cache is now `v7`, so open tabs show the update banner. A phone still on the `v6` worker keeps such a capture queued with `note_exists` on its row until you accept the update or discard it.
- **A filesystem create can no longer leave a truncated note (#59).** Pour wrote a new note straight to its path, so a kill or power loss mid-write could leave part of it there. It now writes a temp file named `.pour-create-<pid>-<n>.tmp` beside the note and renames it into place, so the path holds the whole note or nothing. A kill can leave that temp file behind. Neither the dropdowns nor `GET /api/v1/options` list it, and you can delete it. The create still refuses when anything is at the path, and that now includes a symlink whose target is missing.

## [1.2.0] — 2026-12-09 — Priors Panel, Completion Sound & Fixes

Until this release the installers fetched v1.0.0, because v1.1.0 was tagged and never published. If you installed with `install.sh` or `install.ps1` before this release, you are coming from v1.0.0, so read [1.1.0] below as well. The upgrade notes cover both.

### Upgrade notes

Each of these can stop a config loading, change what Pour writes, move a key, or need a system package. The end of each line names its full entry. `config_version` stays `0.4.0`, so no config needs a version change.

- **Linux needs `libasound.so.2`.** The binary won't start without it, sound on or off. Building from source needs `libasound2-dev` and `pkg-config`. See Added, `cpal`.
- **No macOS binary.** This release publishes Linux and Windows binaries only, and `install.sh` stops on a Mac. Build from source with `cargo install --git https://github.com/mads-jm/pour`, on macOS 14.2 or later. See Changed, macOS.
- **A misspelled template `path` token stops the config loading (#34).** See Fixed, #34.
- **A bad `date_format` or `frontmatter_date_format` stops the config loading (#58).** See Fixed, #58.
- **A module `path` folder that starts with `%.f`, `%.3f`, `%.6f` or `%.9f` stops the config loading (#62).** See Fixed, #62.
- **Coming from v1.0.0, a `unit` or `goal` key on a field that isn't a `counter` stops the config loading.** v1.0.0 ignored both keys. See [1.1.0], Changed, for the rule.
- **A stray `%` in a template `path` fails the create. Write `%%` for a literal `%` (#58).** See Fixed, #58.
- **`%%j` and `%%-d` in a module `path` or `append_template` now write `%j` and `%-d` (#54).** See Fixed, #54.
- **A field token in a template `path`, like the `brewer` template's `{{category}}`, now files the note in that field's folder (#34).** See Fixed, #34.
- **Over the API, a `create` capture whose path already holds a note fails instead of replacing it (#66).** A path that can repeat needs `%S` or another token that tells captures apart. See Fixed, #66.
- **Over the API, a bare stub no longer replaces the note at its path (#65).** See Fixed, #65.
- **A multi-paragraph body stays inside its callout.** New notes change shape, and so does what a Dataview query over them sees. See Fixed, multi-paragraph `pour me` entry.
- **An empty `dynamic_select` source folder gives an empty dropdown (#40).** A value only the stale cache knew is now novel, and `allow_create` creates its note. See Fixed, #40.
- **On Windows, `{{abs_path}}` puts `/` between the root and the note path.** A hook gets `D:\vault/notes/a.md` where v1.1.0 gave `D:\vault\notes/a.md`. See Fixed, `{{abs_path}}`.
- **Inside the table editor the preset keys are now `Ctrl+S`, `Ctrl+L` and `Ctrl+P` (#37).** Bare `s`, `l` and `p` type into cells, and work on the table's row with the editor closed. See Fixed, #37.
- **`append` modules, the default `me` and `todo` among them, lose their zero-config priors panel (#36).** A `[priors]` block turns it on. See Fixed, #36.

### Added

- **A priors panel beside the capture form.** The TUI form shows earlier captures from the same module, one column per capture, each row beside its form field, so you can see what you did with this bean last time. A `·` marks a value equal to what the form holds now, a `default` included, and a different value is highlighted. The marks follow your edits. Captures that disagree with a filled `show_when` gate field are dropped, so espresso brews stay off a pour-over form, and the rest rank by how many `match_on` fields agree. The optional `[modules.<name>.priors]` block sets `match_on`, `rank_by`, `show`, `limit` and `summary`, and `limit` defaults to 3 columns. `summary = true` adds a median column. It's off by default, because an average across brews describes a recipe nobody brewed. A field name the module lacks, `limit = 0`, the reserved `overlap` and `window` modes and `max`/`min` ranks fail at load. Without the block, a `create` or `update` module gets a panel that matches on every select and `wikilink` field and shows every field except textareas, composite fields and body fields. An `append` module, or one with nothing left to show, gets no panel until you add the block. The panel reads at most 500 notes from the module's folder, newest name first, over the API or from disk, and takes its cells from frontmatter, so a body field named in `show` stays blank. It resolves when the form opens and when a match or gate field changes, never on submit, and it never changes a value. It drops columns as the terminal narrows, becomes a one-line hint below 74 columns, and `Ctrl+R` collapses it. One-shot capture and `pour serve` don't show it. Tie-breaks, labels and widths are in `pour - docs/02 references/field-types.md`.
- **Completion sound, off by default.** `[sound] on_save = true` plays one short tone, synthesized in-process, when a TUI capture saves in any mode, as the summary reads `▽ saved`. A `post_write_shell` or history warning doesn't stop it, and `! error` plays nothing. The summary takes keys at once, quitting mid-tone cuts the tone off, and tones from quick saves queue rather than overlap. With no output device the capture still saves, and a toast gives the reason once per session. One-shot capture and `pour serve` stay silent. With the key absent or `false`, Pour opens no audio device. `config_version` stays `0.4.0`, because an older binary ignores the key and stays silent.
- **New dependency `cpal`, so on Linux the binary links `libasound.so.2`.** **It won't start without that library, sound on or off.** Desktop distros ship it, but a minimal server image may not. Building from source needs `libasound2-dev` and `pkg-config`. Linux also gets `alsa`, the version cpal already pulls in. Windows needs nothing extra.
- **`format = "date"` on template text fields.** A template `text` field with `format = "date"` takes only a real calendar date written `YYYY-MM-DD`: `2026-09-11` passes, and `2026-02-30`, `2026-9-11` and `09/11/2026` don't. An empty value still passes and leaves the key out. A bad value creates no note and fires no `post_create_command`. The TUI sub-form names the field and keeps what you typed. `pour serve` returns 400 `validation_failed` with per-field code `invalid_date` and writes neither the option note nor the capture, even if the option turns out to exist already. The PWA refuses the date when you tap Confirm, and if one reaches the server from a stale page or the offline queue, it reopens the overlay with your values. Template fields in `GET /api/v1/config` gain `format` and `format_hint`. Config load rejects `format` anywhere but a template `text` field, any value but `"date"`, and a `default` that isn't exactly a valid date. `config_version` stays `0.4.0`, because an older binary ignores the key and accepts any text. Details are in `pour - docs/02 references/field-types.md` and `pour - docs/08 specs/pour-api-contract.md`.

### Changed

- **macOS: no prebuilt binary.** v1.0.0 shipped an Apple Silicon build. This release drops it: nobody runs Pour on a Mac, and macOS runners held up CI and the release. `install.sh` now stops on a Mac and prints the `cargo install` line. A source build needs macOS 14.2 or later, because cpal 0.18's CoreAudio backend does.

### Fixed: notes, paths and options

- **A template `path` fills in field tokens like `{{category}}` (#34).** The `brewer` template `pour init` writes, `Coffee/Brewers/{{category}}/{{name}}.md`, used to put brewers in a folder literally named `{{category}}`. Any template field now works as a token, filled from the value you entered or the field's `default`, and characters a filename can't hold turn into `-`. If a field the path uses is empty or can't name a folder, no note is created. The TUI sub-form says which field, and `pour serve` returns 400 with per-field code `invalid_path_value`. **A token that isn't `{{name}}` or one of the template's fields stops the config loading until you fix it.** A template can file a note outside the select's `source`, where the name may be taken, so Pour checks first and never replaces the note already there, as it used to over the API. Notes already in a `{{category}}` folder stay where they are.
- **A date format Pour can't render no longer crashes it (#58).** A `%` that starts no specifier, such as `%:x` or a trailing `%`, crashed every write when it sat in `[vault].date_format`, and every create in its module when it sat in `frontmatter_date_format`. Both keys are now checked at load, so **a config with a bad `date_format` or `frontmatter_date_format` stops loading until you fix it**, even if only one module uses the value. The error names the key, the value and, for `frontmatter_date_format`, the module. The configure screen refuses to save a bad Date Format and writes neither `config.toml` nor `secrets.toml`. A template `path` isn't checked at load. One with a stray `%`, such as `100% off/{{name}}.md`, now fails the create and writes no note. The TUI sub-form says it failed to resolve the path, and `pour serve` saves the capture with an `autocreate_failed` warning. Write `%%` for a literal `%`.
- **A `%` in a module `path` or `append_template` no longer crashes Pour (#54).** `Log/100%%/n.md`, `Log/%:q/n.md` and `Log/%.q/n.md` each panicked on write, in the TUI and in `pour serve`. Now `%%` writes one `%`, a `%` that starts no specifier stays literal, so `%:q` writes as typed, and `%:z`, `%.3f` and the other multi-character specifiers still expand. A format error fails the capture instead of crashing Pour. **One output changes for a path that worked before.** `%%` followed by `j`, `q` or a padding modifier, as in `%%j` and `%%-d`, used to write `%` and then the day of the year or the day, and now writes the literal `%j` or `%-d`.
- **A new `dynamic_select` value no longer replaces a note of the same name over the Obsidian API (#65).** Pour writes a bare stub when the value isn't in the field's options, and that list can be stale, so over the API the stub's PUT could replace a note already at `{source}/{value}.md`. Pour now checks the vault right before it writes, so a bare stub never replaces a note on either transport. If a note is there, no stub is written and the capture still saves. The TUI summary lists no auto-created note, and after Pour exits, stderr reads `pour: auto-create failed for '<path>': a note already exists at <path>`. The PWA shows "Saved, but note creation for '<field>' failed: a note already exists at <path>", or, if you've left the form, a toast saying your last entry was saved but a linked note could not be created. Over the filesystem the stub was already refused, and the message now names the vault path instead of the full path on disk.
- **A `create` capture whose path already holds a note fails over the Obsidian API instead of replacing it (#66).** Over the API a second capture to the same path, such as `Journal/%Y-%m-%d.md` twice in one day, looked saved and replaced the first note. Now a note already there fails the write and nothing is written, as it always has over the filesystem. In the TUI the summary reads `Write failed: a note already exists at <path>`, and the entry you typed is discarded. `pour serve` answers 500 `write_error` with that message, which the PWA never shows. What the page does next depends on whether a service worker controls it, and browsers allow one only over HTTPS or on `localhost`. With a service worker, the page says "Queued — will sync when online.", the queue row shows only `write_error`, and every sync sends the capture again and fails again until you discard it. On the plain `http://` LAN address `pour serve` prints, the page shows "Engine write failed.", keeps the form with your values, and queues nothing. Nothing is sent again unless you tap Pour, which fails the same way. **A path that can repeat, from either client, needs `%S` or another token that tells captures apart.** The filesystem error now names the vault path instead of the full path on disk. A note saved in Obsidian in the instant between Pour's check and its write can still be replaced, because the Local REST API has no create-only write.
- **A multi-paragraph `pour me` entry stays inside its callout.** The shipped `me` template ends in `> {{body}}`, and only the body's first line got the `>`, so later paragraphs and the blank lines between them landed below the callout as plain text. A multi-line value on any template line that starts with `>` now gets `> ` on every continuation line, blank ones included, as a field-level `callout` already did. `\r\n` from the web client leaves no `\r` behind. Lines that don't start with `>` are unchanged, so a multi-line `pour todo` item still spills out of its checkbox. Pour never rewrites notes it already wrote, so only new captures change shape. A Dataview query or template that relied on the body falling out of the callout will see the whole body inside it from now on.
- **An empty `dynamic_select` source folder gives an empty dropdown instead of stale options (#40).** A listing with no notes counted as a failure, so moving the last bean out of `Beans/` brought every bean you ever had back from the cache. Now a successful listing is the answer whatever it holds. The TUI dropdown, `GET /api/v1/options` and server autocreate get zero options, the endpoint reports `tier: "transport"`, and the source's entry in `state.json` becomes an empty list. The cache still answers when the listing errors, such as for a missing folder or an unreachable API. **A value only the stale cache knew is now novel, so with `allow_create = true` submitting it creates the note.** Filesystem listings no longer cut a name at its last dot, which offered `Kenya v1.5` as `Kenya v1`, or offer `.md` files whose names start with `.`. API listings no longer offer non-note files such as `cover.jpg`. Both backends sort options by name. The API 404 case is unchanged. The Local REST API answers 404 for a folder with no files under it at any depth, as it does for a missing folder, so there the cached options still come back. `pour - docs/08 specs/pour-api-contract.md` §6.3 has the details.
- **`{{abs_path}}` in a `post_write_shell` hook joins the root and the note path with `/` on Windows too.** v1.1.0 used the OS separator, so the token read `D:\vault\notes/a.md`. It now reads `D:\vault/notes/a.md`, the same `/` that `{{rel_path}}` uses. The root keeps the separators your config gives it. Linux and macOS output is unchanged.

### Fixed: priors panel

- **Modules whose fields go to the note body no longer get a panel of blank cells (#36).** Cells come from frontmatter, so a body-only module drew a column per note with every row blank. The default rows now leave out body fields. Without a `[priors]` block, only `create` and `update` modules get a panel, and only when a row is left. An `append` module never writes frontmatter, so it gets no panel without a block, even with a frontmatter field, because that panel could only show keys another module wrote. **The default `me` and `todo` are `append` modules, so they no longer show a panel or a `priors:` line.** A `[priors]` block turns the panel on in any mode, and a `show` list you write is used as written.
- **The priors panel finds captures in dated folders (#35).** Pour read a token in the folder part of the module's `path` literally, so `Coffee/%Y/` pointed at a folder that doesn't exist and the panel found nothing. A token now matches every folder it could have produced. `%Y` matches `Coffee/2026/` and `Coffee/2025/` but not `Coffee/Beans/`, and `{{category}}` matches every category whatever the form holds. Notes in subfolders below that depth are still not read. The 500-note cap counts across every matched folder, and Pour reads folders and notes newest name first, so the cap keeps the newest 500. **`rank_by = "none"` now lists priors newest name first** instead of A to Z.
- **The priors panel reads only the folders a `{{date}}` or `{{time}}` token could have written (#57).** Both tokens matched any folder name, so `Journal/{{date}}/` read every folder under `Journal/`, `archive` included. A `{{date}}` folder now matches only names in the shape of `[vault].date_format`, `20261209` by default, and a `/` in the format spans folder levels as it does when Pour writes. A `{{time}}` folder matches only `14:30`-style names. **If you change `date_format`, priors stop reading the folders written under the old format.** Over the Obsidian API the panel now skips folders and notes whose names start with `.`, such as `.trash` and `.obsidian`, as it already did over the filesystem. Dropdowns, `GET /api/v1/options`, autocreate and the configure folder browser are unchanged.
- **The priors panel reads the folders a module `path` with `\` between levels writes to (#62).** Pour writes a `\` in a `path` as `/`, but the panel split folders only at `/`, so `Log\%Y\n.md` read the notes at the vault root, and `Log\%Y/n.md` and `Log/%Y\n.md` read no folder or the wrong one. `\` now separates folders in the panel too, so all three read `Log/2026/` and skip `Log/Beans/`, as `Log/%Y/n.md` does, and a `\` in `[vault].date_format` spans folder levels in a `{{date}}` folder. **A config whose module `path` starts a folder with `%.f`, `%.3f`, `%.6f` or `%.9f` now stops loading until you fix it.** Those specifiers write a folder such as `Log/.123/`, and Obsidian hides notes in a folder whose name starts with `.`, so those captures never showed up in your vault. The error names the module, the `path` key and the value, and the configure screen refuses to save such a path and leaves `config.toml` unchanged. After other text, as in `Log/t%.3f/`, or written `%%.3f`, the specifier loads as before. Notes already in a dot folder stay where they are.
- **A module with its own root reads its priors from that root.** A module with `base_path` or `[modules.<n>.platform]` writes to its own folder, but its panel looked in the vault and showed nothing or another folder's notes. It now reads from the module's root over the filesystem, as its writes do.

### Fixed: TUI form

- **Long text entry in the TUI no longer leaves you typing blind.** A `text`, `number` or `counter` value wider than its row scrolls sideways, with `◂` and `▸` marking hidden text. The textarea popout scrolls once a value has more lines than it has rows, shows `▲`/`▼` on its border when lines are hidden, and keeps the cursor on screen. While it's open, the field's value no longer shows underneath it or at its sides. It opens directly below its field when a preset description or a callout textarea sits above it, and near the bottom of the form it covers the footer. The cursor lands in the right place after `é`, CJK and emoji, including emoji built from several characters such as `❤️` and `👍🏽`, and after a field `icon`.
- **The form footer names the key the active field responds to.** A focused `toggle` shows `space flip`, since Enter moves to the next field and only space flips it. A focused `counter` shows `0-9 add` and `= set`, since a bare number adds to the value and an `=`-prefixed one overwrites it. Every other field keeps `Enter interact`, and the keys themselves are unchanged.
- **The select dropdown and the table editor open directly below their field (#22).** Below a preset with a description or a callout textarea, both opened a row too high and covered their field, so an `allow_create` dropdown hid the text you were typing. The `+ Create` box now moves with the dropdown. Near the bottom of the form, the dropdown, the `+ Create` box and the table editor open above the field at full height and leave its row visible, where before they could fail to draw or shrink to one row over the field.
- **`s`, `l` and `p` type into a table cell (#37).** Inside the `composite_array` editor those letters saved, loaded and cycled the field's presets, so no cell could hold "salt" or "pulse". Inside the editor those actions are now `Ctrl+S`, `Ctrl+L` and `Ctrl+P`. Bare `s`, `l` and `p` also work on the table's own row with the editor closed, where they did nothing before, because stock zellij takes `Ctrl+P` and `Ctrl+S` and IDE terminals can take Ctrl chords too. On the table's row, `Ctrl+S` and `Ctrl+P` still save the form as a preset and open the `preset_axes` picker. **If you used bare `s`, `l` and `p` inside the editor, use the Ctrl chords now, or press Esc and use the letters on the row.** Keys and status messages are in `pour - docs/02 references/keyboard-shortcuts.md`.
- **A long select dropdown keeps the selected option on screen (#53).** The box always drew the first options, so Down past its last row selected an option you couldn't see, and Enter picked it. The list now scrolls to keep the selection, with its `▸`, inside the box, also when the dropdown opens on a value further down and when Up or Down wraps. `▲` and `▼` show only when options are hidden on that side. Search matches in an `allow_create` select scroll the same way. A list that fits its box draws as before.
- **The table's preset marker reads `from preset: <name>` (#56).** The table's row and the editor's subtitle said `preset: <name>` and kept saying it after you edited the rows. The marker names the preset the rows were loaded from or last saved as, and it stays after edits. `s` and `Ctrl+S` still prefill that name, `l` and `Ctrl+L` still preselect it, and `p` and `Ctrl+P` still go to the preset after it.

### Fixed: `pour serve` and the PWA

The PWA's offline queue, its syncs and its update banner run in a service worker, and browsers run one only on a page served over HTTPS or from `localhost`. `pour serve` prints a plain `http://` LAN address, so a phone that opens it gets none of the three. There a submit that fails shows an error, keeps the form, and is sent again only when you tap Pour. The queue entries below apply where a service worker runs. Offline capture over the LAN is #69.

- **The server started with `s` on the dashboard runs until you press Ctrl+C (#33).** It used to stop about 5 s after the banner printed, with "server did not drain within 5s; forced exit", so you couldn't leave the desk with your phone. The 5 s limit now starts at Ctrl+C, and with no open connections the dashboard comes back at once. **If the Ctrl+C handler can't be installed, the server stops straight away**, as before, and the dashboard now shows a warning saying so. `pour serve` from the command line is unchanged.
- **Pour no longer writes a note for a request cut off when the dashboard's server stops (#55).** A request still open 5 s after Ctrl+C used to keep running after the dashboard said "forced exit" and could still write its note, while a resend from the phone reached the next server and the vault got two notes. Now the server stops every connection still open at 5 s and waits until their requests have stopped. A request in the middle of writing a file finishes that write first, so the dashboard can come back a moment after 5 s. The warning reads `serve: a request was still open after the 5s drain limit, so it was stopped. A capture sent just before that may already be saved.` The second sentence covers the duplicate this doesn't fix: a capture whose write finished just before the cut never got its reply, and a resend writes it again (#60). Stopping requests this way has four costs:
  - The wait has no limit. If a file operation never returns, as on a dead network mount, the dashboard doesn't come back, where before it came back at 5 s.
  - Over the Obsidian API a stopped request can leave part of its work done, such as option notes created without the capture, or some of an `update` module's keys set and not others. Pour doesn't roll those back, as with any write that fails partway.
  - Over the API, Obsidian can still save a note it had already received after the warning shows. Pour's own code stops, but a slow Obsidian answering that write is the likeliest reason a request is still open at 5 s.
  - A module with `post_write_shell_on_serve = true` can get a second note when the hook outlasts the 5 s. The note is written and the stop lands while the hook runs, so no history entry is recorded, and a resend from the phone writes the second note.

  **`hyper-util` is a new direct dependency.** It was already in the build through axum, with the same features. `pour serve` from the command line behaves as before.
- **The `Location` header on a 201 from `POST /api/v1/submit/{module}` points at the capture (#38).** It used to name `/api/v1/history/{history_id}`, a path the server doesn't serve, so following it got a 404. It now names `/api/v1/captures/{history_id}`, which returns the capture. The PWA never reads the header, and a replayed response for a repeated `Idempotency-Key` still carries no `Location`. API contract round 11.
- **An edit of a queued capture saved while offline is the version that reaches the vault (#47).** The edit used to queue beside the original, so the vault got the original and nothing said so, or two notes if the server had forgotten the key. Now the service worker swaps the original for the edit in one step, and keeps the original if the edit can't be stored because the queue is full. The badge counts the capture once, the original's error is gone, and a sync already running skips the original. Back on an edit form while the server is unreachable now goes to the dashboard, where it used to leave a fresh-entry form up that queued a second capture. A queued `dynamic_select` value stays selected in the edit form when the options can't load. **One case is not fixed: if a sync sends the original while the edit form is open, the original is what gets saved.**
- **Editing a queued capture in the PWA keeps its table rows and capture time (#48).** The edit form opened with `composite_array` rows empty, and saving sent the time of the edit as `captured_at`, so a module with a dated `path` filed the note under the wrong time. The rows now load and the original `captured_at` is sent, whether the edit saves straight away, is queued, or is retried after a 400. **A capture more than 30 days old can no longer be rescued by editing it.** The server rejects it, the page shows why, and it stays queued until you discard it.
- **Editing a queued capture in the PWA can no longer delete it unsent (#43).** A save that came back after you tapped Edit on a queued capture deleted the capture you had just opened. So did a save from a fresh entry started after you backed out of an Edit before its dropdowns loaded. A save now removes only the queued capture it was editing, and a response that arrives after you've left its form leaves the form you're on alone and shows a toast instead of the summary screen.
- **One tap on Pour in the PWA sends one submit.** After a few form opens, one tap sent several POSTs. The idempotency key kept that to one note, but an ordinary save then said "This was already saved". Pour is also disabled while a form's dropdowns load, since a tap then submitted their "Loading…" text as the value.
- **Confirm stays on screen in the PWA's create overlay.** With several template fields, or with the phone's keyboard up, it scrolled out of view. Confirm and Cancel are now pinned to the bottom of the overlay, which fits the space above the keyboard, and the form's own buttons hide while it's open.
- **Leaving a PWA form before the server rejects it no longer opens the create overlay on whatever you went to.** A late 400 could open it over the dashboard or another form. The PWA now shows a toast saying the entry was not saved.
- **An installed PWA shows its update banner once.** The shell cache moves to `v6`, which covers every PWA change in this release. For a while after the update, a tab can run the old page under the new service worker, or the new page under the old one. The second can last until you tap the update banner, because the old worker caches the new page. An old page edits queued captures the old way. A new page under the old worker queues an edit beside its original, as before, but the edit now carries the original's `captured_at`. If it drains after the server has forgotten the key, in a module whose `path` is dated, it lands on the original's path. The server answers 500 over the filesystem and over the Obsidian API (see #66), and the edit stays queued with an error until you discard it. No capture is dropped (#48).

## [1.1.0] — 2026-08-26 — Module Roots, Write Hooks & Habit Capture

### Added — module roots & write hooks

Spec: `pour - docs/08 specs/pour-roots-and-hooks.md`. Six optional config keys, every one absent-means-prior-behavior — no existing config changes meaning.

- **`base_path` on a module** (plus `[modules.<n>.platform]` for per-OS overrides) — a per-module root that supersedes `[vault].base_path`, so a module can capture *outside* the vault entirely. Absolute paths only; `~` is never expanded. A module with a root override always writes over the **filesystem** transport, because the Obsidian API can only reach the vault it serves — and both write call sites report the transport they actually used rather than the app-level one.
- **`[modules.<n>.frontmatter]`** — static frontmatter merged in after the captured fields, alphabetically, skipping any key the capture already claimed. Scalars and flat arrays only, the two shapes with a YAML rendering.
- **`frontmatter_date_format`** — per-module shape for the auto-injected `date` key. Emitted unquoted, so a format containing `": "` yields invalid YAML; a config-file-only footgun, accepted deliberately.
- **`post_write_shell`** — a shell command run after a successful write, awaited with a 30s timeout, best-effort. Substitution is an exhaustive allowlist of Pour-generated tokens; an unknown token is rejected **at load**, not silently passed through. LAN-submitted captures do not fire it unless `post_write_shell_on_serve = true`.
- **`{{slug}}` / `{{slug_or_time}}` path tokens** — registered as specials via `template.rs::slug_from_title`, which mirrors the editor-side Templater slug regex exactly so filenames match hand-templated notes. They must be specials: unknown placeholders are stripped, so an unregistered `{{slug}}` would render to nothing.

### Added — habit capture v1 (frontmatter mutation primitives)

Spec: `pour - docs/08 specs/pour-habit-capture.md` §§2, 3, 5, 6. Four general primitives; **no habit-specific code** — the `habit` module is a plain config block.

- **`mode = "update"`** — a third write mode that merges frontmatter keys into an *existing* note resolved from a strftime `path`. The body is never touched, key order and quoting survive byte-for-byte, and no key outside the module's field list is rewritten. Pour never creates the note: over the API it fires the `daily-notes` command and retries the read once; over the filesystem it fails loudly. A note that exists but lacks the key gets it inserted plus a "your template is stale" notice — capture-first.
- **`toggle` and `counter` field types** — both default to `target = "frontmatter"` and are valid in any write mode. `toggle` is a bool (space flips it in the TUI). `counter` accumulates: `16` adds to the current value, `=16` sets it; a missing or `null` key reads as `0`, values parse as `f64`, and integral results emit bare. New `counter`-only keys `unit` (display-only) and `goal` (config-only reach-target, never written to the vault). `limit`/`limit_period` stay reserved and unimplemented.
- **`Transport::patch_frontmatter`** — one mutation primitive, two backends. API: `PATCH /vault/{path}` with `Operation: replace`, `Target-Type: frontmatter`, `Target: <key>`, `Create-Target-If-Missing: true` — pour's first PATCH request. Filesystem: a guarded surgical edit (capture mtime → read → replace exactly one line → re-verify mtime → `atomic_replace`) that aborts **without writing** on a mismatch — the stat precedes the read so a concurrent save landing *during* the read is caught too. A plugin too old to serve the PATCH degrades to the filesystem path instead of failing the capture. Multi-key updates are sequential and not atomic; a mid-write failure names the keys that already landed.
- **`output::frontmatter::read_frontmatter` / `patch_frontmatter_line`** — a read-only parser and a single-key line-level patcher, both pure and unit-tested. Deliberately not a YAML round-trip: parsing is safe, re-emitting is what destroys formatting. A key whose value spans multiple lines is refused rather than orphaned.
- **One-shot argv capture** — `pour <module> <field> [value]` writes without entering the TUI, echoes the resulting state (`water: 64/96 oz · ✓ 20260805.md`), and exits 0. Unknown module, unknown field, or a bad value token exits non-zero *before* the vault is touched. `pour <module>` with no field argument opens the TUI form exactly as before — **zero behavior change for existing modules**. Wired for `toggle`/`counter` fields on `update` modules only.
- **TUI widgets** — `toggle` renders `[x]`/`[ ]`; `counter` shows the note's current state alongside its input (`now 64/96 oz`), read once over the active transport at form open. A failed or slow read renders a placeholder rather than blocking or aborting the form (ADR-003). A toggle whose note value is not a boolean word is left unseeded, renders `[?]`, and is skipped on submit — pour does not coerce an unreadable value to `false` and then write that guess back.
- **Server-side `toggle`/`counter` validation** — a malformed value token submitted over the API comes back as a `400 validation_failed` with a `field`/`code` pair (`invalid_toggle`, `invalid_counter`), the same shape every other field type gets, instead of a `500 write_error`.
- **`habit` module in `resources/mads_config.toml`** — seed only, not mirrored into the live stowed config. `mobile_visible = false`: the PWA has no toggle/counter widget yet.
- **76 new tests**, densest around the one-way door: byte-for-byte preservation over a realistic daily note, a concurrent write landing between the baseline stat and the read aborting with the file untouched, multi-key writes landing in order and reporting partial application on failure, an unreadable toggle surviving a submit, API→filesystem degradation, missing-note and stale-template handling, and every new config validation rule.

### Changed

- Config validation rejects keys that another mode owns, rather than ignoring them: `unit`/`goal` off a `counter`; `append_under_header`/`append_template`/`append_shallow`/`daily_link`/`frontmatter_date_format`/`[modules.<n>.frontmatter]` on an `update` module; and `composite_array`, `list = true`, or a body target on an `update` module's fields.
- The configure editor's mode cycler gains `update` and its field-type cycler gains `toggle`/`counter`. Without this, auto-save silently rewrote an `update` module as `create` and a `counter` field as `text`.
- `check_paths` warns on a missing target note for `update` modules, as it already did for `append`.

### Fixed

- **Config writes no longer destroy a symlink.** Every atomic write ended in `std::fs::rename`, which swaps a *directory entry* — so writing onto a `~/.pour/config.toml` symlinked out of a dotfiles repo replaced the link with a regular file and left the tracked copy stale, stranding the edit outside version control. `transport/atomic.rs::resolve_write_target` now follows a symlink at the path (chains included) before the temp file is placed, and all six writers route through it: `Config::write_atomic`, `JsonStore::save`, `history_summary::write_summary`, and both `fs.rs` write paths. Regular files, paths that do not exist yet, and dangling links are returned untouched; a symlinked *parent* directory never needed handling, since both the temp file and the rename target already resolve through it. Placing the temp file beside the resolved target also fixes a latent `EXDEV` failure when a link crosses a filesystem boundary.
- **`Config::CURRENT_CONFIG_VERSION` is back on the config-schema track** — `1.0.0` → `0.4.0`, matching what every shipped config declares. It tracked the schema in lockstep (0.2.0, then 0.3.0) until `d245ad9` "v1.0.0 :: The Freeze" bumped it alongside the crate version, conflating two independent numbers. No config has ever declared 1.0.0. The two tracks are expected to disagree, and a test now pins them apart.
- **The `config_version` guard actually fires.** It compared majors only, so with the schema on 0.x and the constant on 1.x it could not reject anything below major 2 — inert for every release since The Freeze. While major is 0, semver puts breaking changes on the *minor* segment, so that is now what decides "newer than this build"; from 1.0.0 on, major takes over and minor bumps are treated as additive. This matters because unknown *keys* are silently ignored (there is no `deny_unknown_fields`), so an older binary reading a newer config drops things like `post_write_shell` and `goal` without a word. Unknown enum *values* already failed loudly on their own.

## [1.0.0] — 2026-04-29 — The Freeze

### Fixed — v1 hardening (closes the v1.0.0 pre-release assessment Open Bugs list)

- **fs path traversal on the write path** — `src/transport/fs.rs::resolve_path_validated` now rejects `..` components, absolute paths, and `~`-prefixes on every public method (`create_file`, `append_to_file`, `append_under_heading`, `read_file`). Carry-over from v0.2.0; assessment Critical.
- **Windows atomicity for `atomic_replace`** — `src/transport/atomic.rs` now uses a single `std::fs::rename` call (which on Windows resolves to `MoveFileExW(MOVEFILE_REPLACE_EXISTING)` — atomic at the OS level). The previously-`#[ignore]`d demo test in `tests/util_atomic.rs` is now an active regression guard.
- **char-indexed cursor** in form text/textarea/composite editors — emoji, CJK, and any non-ASCII character no longer panic on backspace or arrow-key movement. 13 sites converted across `src/tui/form/key/`.
- **strftime injection** in `src/output/template.rs` — literal `%` characters in user templates are no longer reinterpreted by chrono. Date/time access stays available via `{{date}}`, `{{time}}` placeholders.
- **`expect()` discipline** — three "module already verified above" sites in `src/config.rs` and one `reqwest client build` site in `src/transport/api.rs` now propagate as `Result`. `ApiClient::new` signature changed to `Result<Self, _>`.
- **Surfaced silent persistence failures** — 7 previously-swallowed `let _ = ...save()` patterns in `src/tui/loop_.rs` and `src/app.rs` now route through a new ephemeral status-bar toast. Failures appear as a one-line warning at the bottom of any TUI screen for 5 seconds.

### Added

- **`Config::edit()` transactional API** (`src/config_edit.rs`) — single load → mutate → validate → persist atomic operation. The 15 public `*_on_disk` mutator methods (e.g., `update_module_on_disk`, `add_field_on_disk`) are now thin facades that route through `edit()`; behavior preserved.
- **Generic `JsonStore<T>`** (`src/data/json_store.rs`) with optional migration hook — backs `Cache`, `Presets`, `FieldPresets` via a single sanctioned write path.
- **`transport::atomic::atomic_replace`** — the single sanctioned atomic-write primitive for the codebase. `util.rs` keeps a `pub use` for backwards compatibility.
- **`config_updates`** module — canonical home for `build_module_updates`, `build_vault_updates`, `build_field_updates`, `build_sub_field_updates` (formerly duplicated between `main.rs` and `tui/configure.rs`).
- **File-size budget CI ratchet** — `scripts/check-file-size.sh` fails CI on any `src/**/*.rs` over 800 LOC without a `// LINTOK: oversized: <reason>` annotation. Runs in `.github/workflows/ci.yml`.
- **102 new tests** pinning previously-untested behavior:
  - `tests/tui_configure.rs` — 52 cases (render dispatch, key routing per mode, auto-save, scroll sync, build_*_updates round-trips, browser nav, confirm dialog). Closes the assessment's "single biggest test hole heading into v1.0.0".
  - `tests/output/template_snapshot.rs` — 30 cases pinning `render_path` and `render_append_template`, including 8 documented intentional divergences.
  - `tests/util_atomic.rs` — 7 cases for the atomic-write primitive (1 originally `#[ignore]`d Windows demo; un-ignored after the v1 hardening fix).
  - `tests/data_json_store.rs` — 8 cases for the generic store + migration hook.
  - `tests/config_edit.rs` — 5 cases for the transactional `Config::edit()` (round-trip, rollback-on-error, draft.parsed access, validation rollback, no-op).

### Changed — decomposition (Phases 0–5)

The v0.3 → v1.0 window was the last cheap moment to split the god-modules before the public-surface freeze. Every entry below preserves observable behavior; tests (783 → 876 — none regressed) anchor the move.

- **`src/main.rs` 1945 LOC → 205 LOC** — bootstrap-only. Event loop and 21 action handlers moved to `src/tui/loop_.rs`. (Slice 13)
- **`src/tui/form.rs` 3852 LOC** split into `tui/form/` directory: `mod.rs` 523, `render/{mod,fields,composite}.rs`, `key/{mod,text,select,composite,navigation,submit}.rs`, `overlays/{mod,preset_picker,sub_form,small}.rs`. The 930-line `handle_key` is now mode-conditional across 6 small files. (Slices 11a/b/c)
- **`src/tui/configure.rs` 2478 LOC** split into `tui/configure/` directory: `mod.rs` 91, `render.rs`, `autosave.rs`, `init.rs`, `key/{mod,fields,sub_fields,vault,modules,presets}.rs`. (Slice 12)
- **`src/server/mod.rs` 528 LOC → 302 LOC** — static-asset serving moved to `server/static_assets.rs`; router construction moved to `server/routing.rs`. (Slice 7)
- **`src/server/dto.rs` 627 LOC** split into `server/dto/{mod,response,requests,mapping}.rs`. `mapping.rs` isolates the deep `Config → DTO` walk so `response.rs` is Config-free. (Slice 10)
- **`src/server/handlers/submit.rs` 607 LOC** split into `submit/{mod,validate,idempotency_lookup,autocreate_step,write_step,history_step}.rs` with a `SubmitContext` struct. (Slice 9)
- **`src/data/history.rs` 673 LOC → 474 LOC** — statistical computation moved to `history_summary.rs`; legacy-format reader moved to `history_legacy.rs`. (Slice 15)
- **`src/app.rs` 1308 LOC → 1011 LOC** — configure init helpers (`build_field_settings`, `build_sub_field_settings`, `init_vault_configure`, `init_new_module_configure`) moved to `tui/configure/init.rs`. Thin wrappers stay on `App` for test compat. (Slice 14)

### Changed — DRY collapses

- **18 atomic-write blocks → 1** in `src/config.rs` via `Config::write_atomic` (Slice 3) and the new transactional `Config::edit()` (Slice 8). Universal orphan `.tmp` cleanup on rename failure (was missing at 17 of 18 sites).
- **3 JSON-store implementations → 1** generic `JsonStore<T>` (Slice 2). Consolidates `Cache`, `Presets`, `FieldPresets` save/load.
- **`build_*_updates` duplication → 1 module** at `src/config_updates.rs` (Slice 5). `main.rs` -197 LOC, `tui/configure.rs` -190 LOC.
- **2 `{{key}}` substitution loops → 1 kernel** in `output/template.rs` (Slice 4). The 8 intentional divergences between `render_path` and `render_append_template` are now explicit configuration of the shared kernel.
- **Module-ordering helper** consolidated to `init::module_order()` (Slice 6).

### Changed — surface

- **`lib.rs` public surface curated** (Slice 17): `config_updates`, `transport::atomic`, `server::{dto,routing,static_assets}`, `tui::{loop_,render}` demoted to `pub(crate)`. Two `tui::loop_` entry points (`run_loop`, `fetch_dynamic_options`) re-exported. `cargo doc --no-deps` builds clean with zero warnings.
- **Inline `#[cfg(test)] mod tests`** in `src/autocreate.rs` removed; tests moved to `tests/autocreate.rs` per project convention. Last remaining inline test module is gone. (Slice 16)

## [0.3.0] — 2026-04-29 — Mobile / PWA Capture Surface

### Added — `pour serve` + PWA companion

- `pour serve` subcommand: HTTP server on port 8421 (default, `--port` overrides), `0.0.0.0` binding, QR code + URL printed at startup. Bearer-token auth via `mobile_token` in `~/.pour/secrets.toml` (auto-generated on first run); `?token=` bootstrap flow for QR scans.
- Nine `/api/v1/*` endpoints — `health`, `config`, `options`, `submit`, `captures`, `history`, `presets` (CRUD + reorder). Contract frozen in `pour - docs/08 specs/pour-api-contract.md`; OpenAPI at `pour - docs/02 references/pour-openapi.yaml`.
- Embedded PWA via `rust-embed` — vanilla HTML/CSS/JS shell with module list, dynamic form rendering, submit, history, "Add to Home Screen" support on iOS/Android.
- Idempotency layer — in-memory LRU (1024 cap), in-flight TTL 60 s, done TTL 5 min. `Idempotency-Key` header per contract §9 makes submit retries safe.
- Client-supplied `captured_at` ISO 8601 timestamp on submit preserves moment-of-capture from the phone.
- `mobile_visible = false` per-module opt-out from the phone interface.
- Phase 2 PWA scope (closed 2026-04-27): IndexedDB offline queue, service worker app-shell cache, sub-form overlay for `create_template` fields, preset mutation UI (save/edit/delete/reorder from PWA), 90-day history heatmap, bottom-tab navigation, cursor-paginated history list. Closeout report: `pour - docs/06 reports/v1.0.0-phase2-closeout.md`.

### Added — TUI ↔ Serve handoff

- Press `s` from the dashboard to suspend the TUI and run `pour serve` inline with the QR code visible in the terminal. Ctrl+C drains gracefully (5 s budget) and returns to the dashboard. One process, one terminal, transient server. Plan + audit notes: `pour - docs/08 specs/pour-tui-serve-handoff.md`.
- New `src/server/startup.rs` — shared banner + token resolution between `pour serve` CLI and the TUI handoff. Banner uses fixed-width Unicode box-drawing (70 chars), truncates URLs with ellipsis when they exceed inner width.
- New `src/server/run_with_shutdown` — cancellable axum entry point using `with_graceful_shutdown`. CLI `run` delegates with `tokio::signal::ctrl_c()`; TUI handoff installs its signal handler via a spawned task before any setup work to eliminate the pre-poll Ctrl+C kill window.
- Errors from the handoff (port-in-use, drain timeout, bind failure) surface through `app.startup_warnings` as a dismissable overlay on the next dashboard render.

### Added — Hierarchical preset picker

- `preset_axes` config (config v3) — multi-axis preset organisation.
- `preset_tree` build / validate / suggest — TUI overlay with key handling and rendering tests.

### Added — TUI form rework

- Sub-form UX with inline `◂ ▸` cycling indicators; Up/Down navigates rows, Left/Right cycles values inline (no dropdowns inside overlays).

### Changed

- `config_version` bumped to `0.3.0`.
- `Config` and sub-types now derive `Clone` so the TUI handoff can pass a config snapshot to the server without reloading from disk.
- `run_with_shutdown` derives the bound address from `listener.local_addr()` rather than a separate `port` parameter; logs report the actual bound address.

### Fixed

- Integration tests now panic if `POUR_HOME` is unset, preventing tests from writing to a real `~/.pour/`.
- CI fixes post-PWA merge.

### Documentation

- v0.2.0 accuracy + linking pass across `pour - docs/`.
- New plan + audit doc for the TUI ↔ Serve handoff at `pour - docs/08 specs/pour-tui-serve-handoff.md`.
- Phase 2 closeout report at `pour - docs/06 reports/v1.0.0-phase2-closeout.md`.

## [0.2.2] — 2026-04-22

### Changed

- Release bundling improvements.
- Test bump.

## [0.2.1] — 2026-04-22

### Added

- `list` field option (default `false`) — when `true`, values containing `", "` split into a YAML list or into multiple wikilinks. Valid on `text`, `static_select`, and `dynamic_select`; rejected at load on other field types.
- Module-level duplicate field-name validation — `validate()` now errors on duplicate `name` entries within a module (previously only sub-field and template-field duplicates were checked).
- `BrowserState.error` — transport errors during directory listing now surface above the configure browser entry list instead of being silently swallowed.
- `App.deferred_stderr` — autocreate diagnostics emitted during TUI raw mode are buffered and printed after terminal restore on clean exit (known limitation: not drained on panic).
- Keyboard shortcut reference: `pour - docs/02 references/keyboard-shortcuts.md`.

### Changed

- **Breaking (behavior):** Field values containing `", "` now render as a literal string by default. Previously they were unconditionally split into YAML lists / multiple wikilinks. Set `list = true` on the field to restore the splitting behavior. Affects users who relied on implicit comma-splitting in v0.2.0 — their YAML output changes from a list to a quoted scalar until the flag is set.
- `ApiClient.base_url` is now private; use `ApiClient::base_url()` accessor.
- Composite-table rendering uses Unicode display width (`unicode-width`) instead of byte length, correcting column alignment for CJK / emoji cell values.
- Configure-screen label widths (`prefix_len`, `hint_len`, `dialog_width`) use Unicode display width.
- Form-screen prompt cursor position uses Unicode display width for the prompt prefix.
- Path references in `CLAUDE.md`, `resources/mads_vault_structure.md`, and architecture docs updated to `~/.pour/` + `POUR_HOME`.
- Design spec sections renumbered 6→5, 7→6 (had skipped §5).
- Keybinding documentation corrected: module-settings / vault-settings dashboard hotkeys are `e` / `v`, not `Ctrl+E` / `Ctrl+V`.

### Fixed

- P0: Comma-containing field values no longer explode into YAML lists unconditionally (see `list` flag above).
- P0: Duplicate field names at module level now fail validation with a clear error.
- P1: Cursor drift on non-ASCII form prompts (byte-length vs display-width).
- P1: `eprintln!` calls in `autocreate.rs` no longer corrupt the TUI when raw mode is active.
- P1: Browse errors in the configure directory picker now display instead of showing an empty list.
- P1: Stale browse error is cleared immediately when a new listing is dispatched (no longer lingers during async re-fetch).
- P2: Replaced `expect()` in config TOML array-of-tables access and cycle-detection with fallible error paths / invariant-documented `expect`.
- P2: Replaced dead `BrowserState.loading` field.

### Docs

- New `CHANGELOG.md`.
- `CLAUDE.md` and `resources/mads_vault_structure.md` path references updated.
- Added `src/paths.rs` and `src/util.rs` to the architecture overview.
- Added ADR-001 through ADR-004 descriptions to the ADR index.
- Added append-mode FS fallback behavior section.
- Added `pour init` step to README Quick Start; README `api_key` reference points to `secrets.toml`.
- Added `open` and `percent-encoding` to tech-stack tables.
- Documented `date_format` in the field-types reference.

### Known Limitations

- `App.deferred_stderr` is not drained from the panic hook — autocreate diagnostics may be lost on panic.
- Form value-side cursor math still uses byte length (`cursor_position` is a byte offset); CJK / emoji glyphs in field *values* can drift cursor position. Prompt-side is correct.
- `date_format` affects `path` rendering only; `render_append_template` hardcodes `%Y-%m-%d` for the `{{date}}` token.

---

## [0.2.0] — 2026-04-07

### Added

- `secrets.toml` — API key now lives in `~/.pour/secrets.toml`, separate from `config.toml`. Auto-migrated from `config.toml` on first load. Resolution priority: `POUR_API_KEY` env var > `secrets.toml` > `config.toml`.
- `percent-encoding` for API URLs — vault paths containing spaces are now correctly encoded in REST API requests.
- `config_version` serde default via `#[serde(default)]` — configs without `config_version` parse cleanly as `"0.1.0"`.
- Vault settings rebuild now includes `date_format` row in the configurator.
- `add_field_on_disk` serializes `show_when`, `allow_create`, `wikilink`, `create_template`, and `post_create_command` when writing fields back to `config.toml`.
- `validate_form` skips hidden (non-visible) fields during submit validation.
- `partition_fields` filters hidden field values from frontmatter and body output.
- `clamp_active_to_visible` — form focus recovers correctly when the visible field set shrinks.
- Guard against duplicate YAML key when a user field is named `"icon"`.
- Extensible `static_select` — `allow_create = true` accepts and persists novel values to `config.toml`.

### Changed

- All runtime state moved from `~/.config/pour/` + `~/.cache/pour/` to `~/.pour/` (`POUR_HOME` override supported).
- `std::fs::rename`-based atomic writes replaced by `util::atomic_replace` — fixes data loss on Windows cross-device renames.
- `serde_yaml` removed; YAML frontmatter uses custom serialization (see ADR-002).
- Default config placeholder syntax changed to `{{bean}}` style.
- Version bump to `0.2.0`.

### Fixed

- Leading zeros in `config_version` are now rejected at parse time.
- Empty `one_of = []` in `show_when` is rejected at parse time.

### Known Bugs (open at release)

- Strftime injection — `render_path` expands `%` tokens in user-supplied values.
- YAML escaping — `format_scalar` does not escape newlines, backslashes, or YAML reserved words.
- Comma-in-value splits to list — `", "` in icon/field values produces a YAML list instead of a scalar.
- Duplicate field names at module level cause silent HashMap overwrite (sub-field/template duplicates are checked).
- FS transport has no `..` check at the transport layer (config validates at load, no defense-in-depth).
- `prefix_len` uses byte width — non-ASCII prompts cause cursor drift.
- `eprintln!` during raw mode in `autocreate.rs` produces garbled output.

---

## [0.1.0] — 2026-04-06

### Added

- Config-driven module system: TOML `config.toml` → typed structs → validated at load.
- Hybrid transport layer: Obsidian Local REST API (`https://127.0.0.1:27124`) with automatic filesystem fallback (see ADR-001).
- Two write modes: `append` (insert under heading in existing note) and `create` (new file with YAML frontmatter).
- Custom YAML frontmatter generation — Obsidian Properties compatible, no `serde_yaml` dependency (see ADR-002).
- Template rendering: strftime tokens (`%Y`, `%m`, `%d`, `%H`, `%M`, `%S`) and field name placeholders (`{{field_name}}`) in paths and append templates.
- `dynamic_select` field type with 3-tier data fallback: API directory listing → filesystem scan → JSON cache (`~/.pour/cache/state.json`) → freetext input.
- Background async refresh of dynamic select options while TUI renders from cache.
- `static_select` field type with hardcoded options list.
- `text`, `number`, `textarea` field types.
- `composite_array` field type — tabular sub-field data entry, serialized as YAML array.
- `show_when` conditional visibility — gates field rendering, navigation, validation, and output on another field's value.
- `allow_create` on `dynamic_select` — inline novel-value entry with auto-created bare stub notes.
- `create_template` + `[templates]` — sub-form overlay for structured inline note creation.
- `post_create_command` — fires an Obsidian plugin command after template-driven note creation.
- `wikilink` field option — wraps output value in `[[...]]` Obsidian wikilink syntax.
- `preset_exclude` field option — excludes a field from preset capture and application.
- Per-module named presets persisted to `~/.pour/presets.json`.
- Capture history persisted to `~/.pour/cache/history.jsonl` (append-only JSONL, O(1) writes) with precomputed `history-summary.json` for dashboard stats.
- Dashboard: ambient stats (last pour, today/week counts, streak, per-module activity, gap indicators), module list, connection status header.
- In-app configurator (`e` / `v` from dashboard): edit module scalar fields and vault settings without leaving the TUI. Uses `toml_edit` for comment-preserving atomic writes.
- Vault directory browser for path selection inside the configurator.
- `pour init` — first-run setup generating a starter `config.toml` with interactive vault path selection and example modules.
- CLI fast-path: `pour <module>` bypasses dashboard and launches directly into a module form.
- Post-submit summary view (Enter → menu, A → pour another, Q → quit).
- Panic hook restores terminal cleanly on unexpected exit.
- `callout_type` on modules and `callout` on `textarea` fields — wraps body output in Obsidian `> [!type]` blockquote syntax.
- `append_shallow` option — shallow insert for compatibility with daily note plugins.
- `daily_link` module config key.
- `POUR_CONFIG` env var for pointing at an alternate config file (used in tests).

### Design Decisions

- Synchronous event loop (draw/poll/handle per tick) — async would add complexity without meaningful UX gain for v0.1 (see ADR-003).
- `std::fs::rename` for atomic cache writes (broken on Windows; fixed in v0.2 by `util::atomic_replace`).
- Comma-in-value heuristic: `", "` in field output splits into a YAML list — intentional for multi-select, breaks literal commas.
