# Changelog

All notable changes to this project will be documented in this file.

Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versioning follows [Semantic Versioning](https://semver.org/).

---

## [Unreleased]

### Added

- **A priors panel beside the capture form.** The TUI form now shows earlier captures from the same module, one column per capture, so you can see what you did with this bean last time before you pour. Each panel row sits on the same line as its form field. A value equal to what the form holds now shows as `·` and a different one is highlighted, so the differences between brews stand out. The marks follow your edits as you type, and a value filled from a field's `default` counts too. Pour reads the notes in the folder of the module's `path`. Any field that another field's `show_when` names acts as a filter: once the form has a value for it, captures with a different value or none are dropped, so espresso brews stay off a pour-over form. The rest score one point per `match_on` field that agrees with the form, and the closest `limit` (default 3) get a column. Equal scores go to the capture that agrees on the earlier `match_on` field, then to `rank_by`, then to the newest. Values in fields that `show_when` hides don't count. The header reads `similar`, or `no close match` when you've filled at least one `match_on` field and no shown capture agrees on any. Each column's header shows its `rank_by` value and its footer shows its age (`3d`, `1w`). A capture missing the `rank_by` value sorts after the ones that have it and renders dimmed. `summary = true` adds a column on the right with the median of each number row, or the `agg` you set. It's off by default, because an average across brews describes a recipe nobody brewed. The new `[modules.<name>.priors]` block sets `match_on`, `rank_by`, `show`, `limit` and `summary`, and every key is optional. A field name that isn't on the module fails at load, and so do `limit = 0`, the reserved `overlap` and `window` match modes, and `max`/`min` ranks. A `create` or `update` module without the block still gets a panel. It matches on every select and `wikilink` field, breaks ties by recency, and shows every field except textareas, composite fields and fields written to the body. An `append` module, or one with nothing left to show, gets no panel until you add the block. The form keeps 60 columns, so the panel drops columns as the terminal narrows: at the default `limit`, three from 94 columns wide, two from 84, one from 74. Below 74 it shrinks to a one-line hint on the bottom row, and `Ctrl+R` collapses it to that line. It resolves when the form opens, from the dashboard or from `pour <module>`, and again when a `match_on` or `show_when` gate field changes. It never runs on submit and never changes a value. When no capture survives the filter, the bottom row says so. On the API, pour lists the folder and reads each note's frontmatter. With the API down it scans the folder on disk. Either way it reads at most 500 notes, newest name first. Cells come from frontmatter, so a body field you name in `show` stays blank. One-shot capture and `pour serve` don't show the panel.
- **Completion sound, off by default.** `[sound] on_save = true` plays one short synthesized tone when a TUI capture saves, at the moment the summary reads `▽ saved`. It covers `create`, `append`, and `update`. A `post_write_shell` or history warning does not suppress it, and `! error` plays nothing. The tone is a 500 ms sine at E5 with a 5 ms attack and an exponential decay to exact silence, generated in-process. No audio file ships. Playback runs on one background thread that lives for the rest of the session, so the summary takes keys at once, and quitting mid-tone cuts it off. A save made while a tone is still sounding queues behind it, so tones play one after another and never overlap. If no output device is available, the capture still saves and a one-line status toast gives the reason. That toast shows once per session, and it waits until any toast already on screen has cleared. One-shot capture and `pour serve` stay silent. With the key absent or `false`, pour opens no audio device. `config_version` stays at `0.4.0` because an older binary that ignores the key just stays silent.
- **New dependency: `cpal`** (plus `alsa` on Linux, the version cpal already pulls in). **On Linux the binary now links `libasound.so.2` and will not start without it, sound on or off.** Desktop distros ship it, but a minimal server image may not. Building from source needs `libasound2-dev` and `pkg-config`. CI and release install the headers on Linux runners. Windows needs nothing extra.
- **The macOS binary now needs macOS 14.2 or later.** Earlier releases declared macOS 11. cpal 0.18's CoreAudio backend needs 14.2, so the release builds with `MACOSX_DEPLOYMENT_TARGET=14.2` and an older macOS refuses the binary at launch, sound on or off. A new CI job compiles the macOS target on every PR and reports a failure without blocking merge. That compile is the only check macOS gets. Nobody has run pour on a Mac, so the completion sound and the rest of pour are untested there.
- **`format = "date"` on template text fields.** A `[[templates.<name>.fields]]` entry with `field_type = "text"` can set `format = "date"`, and a note created from that template then only takes a real calendar date written `YYYY-MM-DD` in that field. `2026-09-11` passes; `2026-02-30`, `2026-9-11`, `09/11/2026` and `07.15.2026` don't. An empty value still passes, since template fields have no `required` key, and the key is left out of the note as before. Surrounding spaces are trimmed, so the frontmatter gets exactly the ten-character date. In the TUI, `[ create ]` on a bad value creates no note and fires no `post_create_command`. It shows a line naming the field's prompt and keeps everything you typed. On `pour serve`, a submit whose `auto_create_inputs` carry a bad value returns 400 `validation_failed` and writes neither the option note nor the capture. The per-field entry has code `invalid_date`, names the parent `dynamic_select` field and the failing `template_field`, and carries a `message` with the TUI's wording ("Roast date: enter a date as YYYY-MM-DD, e.g. 2026-09-11"). In the PWA, Confirm in the create overlay checks the date as you tap it. A bad one keeps the overlay open with everything you typed and that same message under the input. Confirm on good values moves focus to Pour instead of back to the parent field. If a bad date still reaches the server, from a page with a stale config or a capture queued offline, the PWA prints the message under the parent field and reopens the overlay with your values, and it doesn't resend the rejected date. For the check, each template field in `GET /api/v1/config` gains `format` and `format_hint`, null when unset. The PWA shell cache moves to `v4`, so an installed PWA shows its update banner once. Inputs are checked whenever they are sent, even if the value turns out to exist already. Config load rejects `format` on `number` and `static_select` template fields, any value other than `"date"`, a `default` that isn't exactly a valid date (surrounding spaces or an empty string included, since the note writes a default as configured), and `format` on a module field, with an error saying it is template-only. `config_version` stays at `0.4.0`: an older binary ignores the key and accepts any text, which is today's behavior.

### Fixed

- **`{{abs_path}}` in a `post_write_shell` hook joins the root and the note path with `/` on Windows too.** v1.1.0 joined them with the OS separator, so on Windows the token read `D:\vault\notes/a.md`, a backslash before the note path and slashes inside it. It now reads `D:\vault/notes/a.md`, the same `/` that `{{rel_path}}` already used. The root keeps the separators your config gives it. Linux and macOS output is unchanged.
- **Long text entry in the TUI no longer leaves you typing blind.** A `text`, `number` or `counter` value wider than its row now scrolls sideways inside the row, with `◂` and `▸` marking hidden text, instead of running off the edge with the cursor hidden. The textarea popout scrolls down once a value has more lines than it has rows, shows `▲`/`▼` on its border when lines are hidden, and puts the cursor on screen when it opens on a long last line and after Up/Down. While the popout is open the field's row no longer shows the value underneath it, and the rows the popout covers are blanked edge to edge instead of showing through on both sides. The popout opens directly below its field when a preset description or a callout textarea sits above it, and near the bottom of the form it covers the footer instead of the footer drawing over it. The cursor now counts display width per glyph, the way the terminal draws it, so it lands in the right place after `é`, CJK and emoji, including emoji built from several characters such as `❤️` and `👍🏽`, and after a field `icon`.
- **A multi-paragraph `pour me` entry now stays inside its callout.** The shipped `me` template ends in `> {{body}}`, and only the body's first line picked up that `>`. Everything after it, and every blank line between paragraphs, landed in the daily note as plain text below the callout. A multi-line value substituted onto any template line that starts with `>` now gets `> ` on each continuation line, and a paragraph gap is written as `> `, matching what a field-level `callout` already produced. `\r\n` endings from the web client bridge the same way and leave no `\r` behind. Lines that do not start with `>` are unchanged, so a multi-line `pour todo` item still spills out of its checkbox. Pour never rewrites notes it already wrote, so only new captures change shape; a Dataview query or template that relied on the body falling out of the callout will see the whole body inside it from now on.
- **The form footer now names the key the active field actually responds to.** It always read `Enter interact`, which is wrong on a `toggle`: Enter advances to the next field, and space is the only key that flips it. Nothing on screen said "space", so `pour habit` looked like it could display the note's state but not change it. A focused toggle now shows `space flip`; a focused counter shows `0-9 add` and `= set`, since a bare number accumulates and an `=`-prefixed one overwrites, and that distinction was invisible too. Every other field type keeps `Enter interact`. Behavior is unchanged, and both keys were already documented in `field-types.md` — the reference was right, the interface just never said so.
- **An empty `dynamic_select` source folder now gives an empty dropdown instead of stale options (#40).** A listing that succeeded with no notes used to count as a failure, so pour served the cached options from the last time the folder had notes. Move the last bean out of `Beans/` and every bean you ever had came back. Now a successful listing is the answer whatever it holds: the TUI dropdown, `GET /api/v1/options` and server autocreate all get zero options, and the source's entry in `state.json` becomes an empty list. The endpoint reports `tier: "transport"` for this case. The cache still answers when the listing errors, such as a missing folder or an unreachable API. A value that only the stale cache knew is now novel, so with `allow_create = true` submitting it creates the note. The three call sites now share one listing function, which also fixes two smaller listing bugs. In filesystem mode a note name with a dot lost everything after its last dot (`Kenya v1.5` was offered as `Kenya v1`). Over the API, non-note files in the folder, such as `cover.jpg`, showed up as options. In filesystem mode, hidden `.md` files whose names start with `.` are no longer offered, and options come back sorted by name on both backends. One case this does not fix: over the Obsidian Local REST API, a folder with no files under it at any depth answers 404, the same as a missing folder, so there the cached options still come back. A folder holding only `archive/` with notes inside lists normally and gives an empty dropdown. Pour does not read a 404 as empty, because a mistyped `source` would then look like a live, empty folder.
- **One tap on Pour in the PWA now sends one submit.** Every time a form opened, the page added another submit listener to it, so after a few opens one tap sent several POSTs. The idempotency key kept that to one note, but an ordinary save then said "This was already saved". The form's listeners now attach once, when the page loads. Pour is also disabled while a form's dropdowns load, since a tap then submitted their "Loading…" text as the value.
- **Confirm stays on screen in the PWA's create overlay.** With several template fields, or with the phone's keyboard up, Confirm scrolled out of view and the form's dimmed Back button showed where it should be. Confirm and Cancel are now pinned to the bottom of the overlay, the overlay fits the space above the keyboard, and the form's own buttons hide while it is open.
- **Leaving a PWA form before the server rejects it no longer opens the create overlay on whatever you went to.** Tap Pour, then Back or another module, and a late 400 could open the overlay over the dashboard or the other form. The PWA now shows a toast saying the entry was not saved.
- **A template `path` now fills in field tokens like `{{category}}` (#34).** Only `{{name}}` and strftime tokens worked before. The `brewer` template that `pour init` writes has `Coffee/Brewers/{{category}}/{{name}}.md`, so creating a brewer put it in a folder literally named `{{category}}`. Any template field now works as a token, and takes the value you entered or the field's `default`. Characters a filename can't hold turn into `-`. If a field the path uses is empty or can't name a folder, no note is created: the TUI sub-form says which field, and `pour serve` returns 400 with per-field code `invalid_path_value`. A token that isn't `{{name}}` or one of the template's fields now fails at config load, so **a config with a misspelled token stops loading until you fix it**. A template can route a note to a folder other than the select's `source`, where the name may be taken, and over the Obsidian API that write would have replaced the note already there. Pour now checks first and refuses. Notes already in a `{{category}}` folder stay where they are.
- **Editing a queued capture in the PWA can no longer delete it unsent (#43).** It happened two ways. Tap Pour, then Edit on a queued capture before the save came back, and the save deleted the capture you had just opened. Or tap Edit, go back before its dropdowns loaded, and start a fresh entry: the queued capture appeared over what you were typing, and saving deleted it. A save now removes only the queued capture it was editing. A response that arrives after you've left its form leaves the form you're on alone, and shows a toast instead of the summary screen. The PWA shell cache moves to `v5`, so an installed PWA shows its update banner once.
- **An edit of a queued capture saved while offline is the version that reaches the vault (#47).** The edit used to queue beside the original under the same idempotency key. The original drained first and the server answered the edit with a replay, so the vault got the original and nothing said so. If the server had forgotten the key, you got two notes. Now the queue holds one record for the capture: the service worker swaps the original for the edit in one step, so if the edit can't be stored (queue full) the original stays. The badge counts it once, the original's error is gone, and a sync already running skips the original and doesn't touch the edit when the original's answer comes back. Two related gaps are closed. Back on an edit form while the server is unreachable used to leave the form on screen as a fresh entry, and Pour then queued a second capture; Back now goes to the dashboard. And a queued `dynamic_select` value now stays selected in the edit form when the options can't load, where before a required field couldn't be saved and an optional one saved as empty. One case is not fixed: if a sync sends the original while the edit form is open, the original is what gets saved.
- **Editing a queued capture in the PWA keeps its table rows and capture time (#48).** The edit form opened with `composite_array` rows empty, and saving sent the time of the edit as `captured_at`, so a module with a dated `path` filed the note under the wrong time. The rows now load into the form and the original `captured_at` is sent, whether the edit saves straight away, is queued, or is retried after a 400. A capture more than 30 days old can no longer be rescued by editing it: the server rejects it, the page shows why, and it stays queued until you discard it. The PWA shell cache moves to `v6`, so an installed PWA shows its update banner once. For a while after the update a tab can run the old page under the new service worker, or the new page under the old one. The second can last until you tap the update banner, because the old worker caches the new page. An old page edits queued captures the old way. A new page under the old worker queues the edit beside the original, as before, but the edit now carries the original's `captured_at`. If it drains after the server has forgotten the key, in a module whose `path` is dated it lands on the original's path: the server answers 500 over the filesystem and over the Obsidian API (see #66), and the edit stays queued with an error until you discard it. No capture is dropped.
- **The server started with `s` on the dashboard now runs until you press Ctrl+C (#33).** It used to stop itself about 5 s after the banner printed and return to the dashboard with "server did not drain within 5s; forced exit", so you couldn't leave the desk with your phone. The 5 s limit was meant for the drain after Ctrl+C but covered the whole run. Now it starts at Ctrl+C: with no open connections the dashboard comes back at once, and if a connection is still open 5 s later the server stops it and the dashboard shows a warning, worded as in the #55 entry. If the Ctrl+C handler can't be installed, the server stops straight away, as it did before, but the dashboard now shows a warning saying so instead of coming back with no explanation. `pour serve` from the command line is unchanged.
- **The `Location` header on a 201 from `POST /api/v1/submit/{module}` now points at the capture (#38).** It named `/api/v1/history/{history_id}`, which no route serves, so following it got a 404. It now names `/api/v1/captures/{history_id}`, which returns the capture. The PWA never reads the header. A replayed response for a repeated `Idempotency-Key` still carries no `Location`. API contract round 11.
- **Modules whose fields go to the note body no longer get a panel of blank cells (#36).** Without a `[priors]` block, every module got a panel, and its default rows left out only textareas and composite fields. Cells come from frontmatter, so a module whose fields all go to the body drew a column per note with every row blank. The default rows now leave out every field written to the body. Without a block, only `create` and `update` modules get a panel, and only when a row is left. An `append` module never writes frontmatter, so it gets no panel without a block, even with a frontmatter field: that panel could only show keys another module wrote. The default `me` and `todo` modules are `append` modules, so they no longer show a panel or a `priors:` line. Adding a `[priors]` block turns the panel on in any mode. A `show` list you write is used as written.
- **The priors panel finds captures in dated folders (#35).** Pour read the folder part of the module's `path` as written, so `Coffee/%Y/` and `Journal/%Y/` pointed at folders that don't exist and the panel found nothing. A token in the folder now matches every folder it could have produced: `%Y` matches `Coffee/2026/` and `Coffee/2025/` but not `Coffee/Beans/`, `%Y-%m` matches `2026-12`, and `{{category}}` matches every category whatever the form holds. Notes in subfolders below that depth are still not read. The 500-note cap now counts across every matched folder. Pour reads folders and notes newest name first, so the cap keeps the newest 500, and **`rank_by = "none"` now lists priors newest name first** instead of A to Z.
- **A module with its own root reads its priors from that root.** A module with `base_path` or `[modules.<n>.platform]` writes to its own folder, but its priors panel looked in the vault, so it showed nothing or another folder's notes. It now reads from the module's root over the filesystem, the same way its writes go.
- **The select dropdown and the table editor open directly below their field (#22).** Below a preset with a description or a callout textarea, both opened one row too high and covered their own field, so an `allow_create` dropdown hid the text you were typing. They now count each row's real height, as the textarea popout does since its fix, and the `+ Create` box moves with the dropdown. With nothing taller than one row above, they open where they did before. Near the bottom of the form, where there isn't room under the field, the dropdown, the `+ Create` box and the table editor now open above it at full height, and the field's own row stays visible. Before, the dropdown and the `+ Create` box could fail to draw there, and the table editor could shrink to one row over its own field.
- **`s`, `l` and `p` now type into a table cell (#37).** Inside the `composite_array` editor, bare `s`, `l` and `p` saved, loaded and cycled the field's presets, so no cell could hold "salt" or "pulse". Inside the editor those actions are now `Ctrl+S`, `Ctrl+L` and `Ctrl+P`, and `s`, `l` and `p` type like any other letter. They also work from the table's own row with the editor closed, as bare `s`, `l` and `p`, which did nothing there before. That path is there because stock zellij takes `Ctrl+P` and `Ctrl+S`, and IDE terminals can take Ctrl chords too. From the row, the load picker opens without the editor and keys the same way, and the result shows after the row's value: a status such as `nothing to save`, `no presets saved for this field`, `saved preset "<name>"` or `preset deleted`, or `from preset: <name>` once one loads. The footer names the row keys on that row. On the table's row, `Ctrl+S` and `Ctrl+P` still save the form as a preset and open the `preset_axes` picker. If you used bare `s`, `l` and `p` inside the editor, use the Ctrl chords now, or press Esc and use the letters on the row.
- **A long select dropdown scrolls to keep the selected option on screen (#53).** With more options than the box had rows, the box always drew the first options. Down past the last row moved the value to an option you couldn't see, and Enter then picked it. The `▲`/`▼` hints described a window the list didn't draw. Now the list scrolls so the selected option, with its `▸`, stays inside the box, on its last row once you're past the first screenful. Opening the dropdown on a value further down shows that value. Up on the first option wraps to the last and shows it, and Down on the last wraps back to the top. `▲` shows only when options are hidden above and `▼` only when options are hidden below. With search text in an `allow_create` select, the same applies to the matches. A list that fits its box draws as before.
- **The table's preset marker now reads `from preset: <name>` (#56).** The table's row, and the editor's subtitle, said `preset: <name>` after a preset loaded and kept saying it after you edited the rows, so it named a preset they no longer matched. Both now read `from preset: <name>`. The text stays after edits because it names where the rows came from, the preset they were loaded from or last saved as. `s` and `Ctrl+S` still prefill that name, `l` and `Ctrl+L` still preselect it, and `p` and `Ctrl+P` still go to the preset after it.
- **A date format Pour can't render no longer crashes it (#58).** `[vault].date_format`, a module's `frontmatter_date_format` and a template `path` go to chrono, and Pour crashed when one held a `%` that starts no specifier, such as `%:x` or a trailing `%`. A bad `date_format` crashed every write in every module, and a bad `frontmatter_date_format` crashed every create in its module. Both are now checked when the config loads. The error names the key and the value, and the module for `frontmatter_date_format`, so **a config with a bad `date_format` or `frontmatter_date_format` stops loading until you fix it**, even if only one module uses the bad value. The configure screen refuses to save a bad Date Format. The status line names the setting and the value, and Pour writes neither `config.toml` nor `secrets.toml`. A template `path` is not checked at load. One with a `%` that starts no specifier, such as `100% off/{{name}}.md`, now fails the create with an error and writes no note, where before Pour crashed. The TUI sub-form says it failed to resolve the path, and `pour serve` saves the capture with an `autocreate_failed` warning. Write `%%` for a literal `%`.
- **A `%` in a module `path` or `append_template` no longer crashes Pour (#54).** `Log/100%%/n.md`, `Log/%:q/n.md` and `Log/%.q/n.md` each made Pour panic on write, in the TUI and in `pour serve`. Pour now reads each strftime specifier whole. `%%` is one literal `%`, so `100%%` writes `100%`. A `%` that starts no specifier chrono can format stays literal, so `%:q` and `%.q` write as typed, while `%:z`, `%.3f` and the other multi-character specifiers still expand. A format error now fails the capture with an error instead of crashing. One output changes for a path that worked before: `%%` followed by `j`, `q` or a padding modifier (`%%j`, `%%-d`) used to write a `%` and then the day of the year or the day, and now writes the literal `%j` or `%-d`.
- **The priors panel reads only the folders a `{{date}}` or `{{time}}` token could have written (#57).** Both tokens matched any folder name, so `Journal/{{date}}/` read every folder under `Journal/`, `archive` included. A `{{date}}` folder now matches only names in the shape of `[vault].date_format` (`20261209` by default, `2026-12-09` with `%Y-%m-%d`), and a `/` in the format spans folder levels as it does when Pour writes. A `{{time}}` folder matches only `14:30`-style names. If you change `date_format`, priors stop reading the folders written under the old format. Over the Obsidian API, the priors panel now skips folders and notes whose names start with `.` (`.trash`, `.obsidian`), as it already did over the filesystem. `dynamic_select` dropdowns, `GET /api/v1/options`, autocreate and the configure folder browser are unchanged.
- **Pour no longer writes a note for a request cut off when the dashboard's server stops (#55).** After Ctrl+C the server gives open connections 5 s to finish. A request still running at that point used to keep running inside the TUI after the dashboard said "forced exit", and could still write its note. The phone had seen the request fail and resent it to the next server, which had never seen its idempotency key, so the vault got two notes. Now the server closes every connection still open at 5 s and waits until their requests have stopped before it returns to the dashboard. A request in the middle of writing a file finishes that write first, so the dashboard can come back a moment after the 5 s. That wait has no limit: if a file operation never returns, as on a dead network mount, the dashboard doesn't come back, where before it came back at 5 s. The warning now reads `serve: a request was still open after the 5s drain limit, so it was stopped. A capture sent just before that may already be saved.` That second sentence covers the duplicate this doesn't fix: a capture whose write finished just before the cut never got its reply to the phone, and the phone sends it again (#60). Over the Obsidian API a stopped request can leave part of its work done, such as option notes created without the capture, or some of an update module's keys set and not others. Pour doesn't roll those back, the same as for any write that fails partway. Over the API, Obsidian can also still save a note it had already received when the request was stopped, after the warning shows. Pour's own code stops, but a slow Obsidian answering that write is the likeliest reason a request is still open at 5 s. A module with `post_write_shell_on_serve = true` can now get a second note when the hook outlasts the 5 s: the note is written, the stop lands while the hook runs, so no history entry is recorded and the phone resends. New direct dependency: `hyper-util`, which was already in the build through axum, with the same features. `pour serve` from the command line behaves as before.
- **A new `dynamic_select` value no longer replaces a note of the same name over the Obsidian API (#65).** With `allow_create = true` and no `create_template`, Pour treats a value as new when the field's options don't hold it, and that list can be stale: the TUI checks the options it loaded when the form opened, and `pour serve` can answer from the cache. Over the API the bare stub then went out as a PUT, which replaced any note already at `{source}/{value}.md`. Pour now checks the vault right before it writes, as the #34 entry describes for templates, so a bare stub never replaces a note on either transport. When a note is already there, no stub is written and the capture still saves. The TUI summary lists no auto-created note, and after pour exits stderr reads `pour: auto-create failed for '<path>': a note already exists at <path>`. The PWA shows "Saved, but note creation for '<field>' failed: a note already exists at <path>", or, if you've left the form, a toast saying your last entry was saved but a linked note could not be created. Over the filesystem the stub was already refused, and only the message changes: it names the vault path instead of the full path on disk.
- **A `create` capture whose path already holds a note now fails over the Obsidian API instead of replacing that note (#66).** Over the API Pour wrote a `create` note with a PUT, so a second capture to the same path, such as `Journal/%Y-%m-%d.md` twice in one day, looked saved and replaced the first note. Pour now checks the path before it writes, and a note already there fails the write, as it always has over the filesystem. Nothing is written. In the TUI the summary reads `Write failed: a note already exists at <path>` and the entry you just typed is discarded, so a path that can repeat needs `%S` or another token that tells captures apart. `pour serve` answers 500 `write_error` with that message, and the PWA keeps the capture queued with the error until you discard it. The filesystem error now names the vault path instead of the full path on disk. A note saved in Obsidian in the instant between the check and the write can still be replaced, because the Local REST API has no create-only write.
- **The priors panel reads the folders a module `path` with `\` between levels writes to (#62).** Pour writes a `\` in a `path` as `/`, but the priors panel split folders at `/` only, so `Log\%Y\n.md` read the notes at the vault root, and `Log\%Y/n.md` and `Log/%Y\n.md` read no folder or the wrong one. All three now read `Log/2026/` and skip `Log/Beans/`, as `Log/%Y/n.md` does. A `\` in `[vault].date_format` now spans folder levels in a `{{date}}` folder, as `/` already did. **A config whose module `path` starts a folder with `%.f`, `%.3f`, `%.6f` or `%.9f` now stops loading until you fix it.** Those specifiers write a `.` and digits, such as `Log/.123/`, and Obsidian hides notes in a folder whose name starts with `.`, so those captures never showed up in your vault. The error names the module, the `path` key and the value. The same specifier after other text in the folder name (`Log/t%.3f/`) loads as before, and so does `%%.3f`. The configure screen refuses to save such a path and leaves `config.toml` unchanged. Notes already written into a dot folder stay where they are.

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
