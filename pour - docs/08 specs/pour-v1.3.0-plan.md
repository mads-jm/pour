---
tags:
  - spec
  - release
  - v1
date created: Wednesday, December 9th 2026
date modified: Friday, December 11th 2026
status: active
---

# V1.3.0 Release Plan

v1.3.0 is the option archive (#39). Everything else on the [v1.3.0 milestone](https://github.com/mads-jm/pour/milestone/2) is a bug that is small, or sits in code the archive work opens anyway. Draft PR #50 takes `1-3-staging` to `main`. This doc groups the work into cycles and lists what has to be true before the release.

Drafted 2026-12-09, the day v1.2.0 shipped. The decisions below were made the same day.

## How the Work Lands

- All of it goes on `1-3-staging`. `main` (v1.2.0) was merged in at `2f8d642`.
- Each cycle forks from `1-3-staging` into its own worktree and merges back once the Inspector approves:

  ```bash
  git checkout 1-3-staging && git merge --no-ff <cycle-branch>
  ```

- `[Unreleased]` in `CHANGELOG.md` gets an entry from every cycle.
- __Merge #50 with a merge commit, not a squash__, so `git bisect` can still split the steps.

## Decisions

Made 2026-12-09.

1. **Config authoring moves to v1.4**, on its own `1-4-staging`. Its steps 1, 3 and 4 rewrite the `config.rs` code that archive step 7 adds keys to, and two streams in that file at once means rework on both. Step 7's two `order` keys get hand-written checks, and v1.4's key table turns them into rows. [[pour-config-authoring]] D8 and §7 get rewritten to match.
2. **`config_version` stays `0.5.0`** for the archive. It is already in `Config::CURRENT_CONFIG_VERSION` and both `resources/*.toml`. The token change takes `0.6.0` in v1.4.
3. **#69 gets option 2**: document an HTTPS route and print it in the `pour serve` banner. Options 1 and 3, plus #51 and #60, go to a PWA milestone.
4. **#61: the escaper learns chrono's full specifier set first**, including `%j`, `%q` and padding modifiers such as `%-d`. Every template path that works today keeps writing to the same place.
5. **#67 returns 409 with `note_exists`.** `sw.js` and `app.js` branch on `error.code`: `note_exists` is final and leaves the queue, and `idempotency_replay_in_flight` (also a 409) stays queued. The API contract documents both.
6. **#63 folds into archive step 7**, which puts an age hint in the same right-hand column as the ▼ hint.

## Issues: In or Out

| # | Title (short) | Size | Verdict |
|---|---|---|---|
| #39 | Option archive | L | **in**, it's the release |
| #73 | Form panics with a dropdown open at 1–5 columns | S | **in**. Fixed in step 6b |
| #63 | ▲/▼ hint covers a character | S | **in**, with step 7. `render_overflow_hints` draws inside the box and has about 8 callers |
| #64 | Table editor stale cursor | S | **in**. Enter on a table resets row and column only, and `apply_field_preset` sets `cursor_position = 0` |
| #67 | Collisions return 500, PWA retries forever | M | **in**. #66 made this reachable, and archive autocreate hits the same create path |
| #68 | API tests for #65, #66 | S | **in**, with #67 |
| #59 | Filesystem create isn't atomic | S | **in**, with #67. It edits the same `create_file` check that #67 has to type |
| #69 | PWA queue never runs on plain-HTTP LAN | S | **in as option 2** |
| #70 | `--version`, `--help` read as modules | S | **in**. Lands before step 8, which adds `pour shelf` to the same dispatch |
| #61 | Template paths don't escape `%` | S | **in**. Archive templates are the main users of template paths |
| #71 | Filenames keep trailing dots, control characters, `CON.txt` | S | **in**. `sanitize_filename` also decides archived-name matching, so it settles before the manual test |
| #72 | Update mode reads a YAML comment as part of the value | S | **in**. Switch `output/update.rs` and the toggle prefill in `tui/loop_.rs` to `read_frontmatter_uncommented` |
| #51 | Edit loses to in-flight original | M–L | **out**. Needs a product decision, and only happens with a service worker, which the LAN setup never gets (#69) |
| #60 | Idempotency keys lost on restart | M | **out**. Needs a persistence design |

#74 (status-line success and error styles) and #75 (priors panel not recomputed after async fills) are in the [v1.3.x milestone](https://github.com/mads-jm/pour/milestone/5). #24 (pasted control characters) overlaps #71 but belongs with the text-input work. #71 strips control characters at the filename regardless.

## Cycles

| Cycle | Issues | Touches | Size | Status |
|---|---|---|---|---|
| Archive steps 1–5b | #39 | | | merged |
| Archive step 6a: dropdown keys, D7 prompt, restock overlay | #39 | `src/tui/form/` | M | merged `b3d15d6` |
| Archive step 6b: archived options in the dropdown | #39, #73 | `src/tui/form/`, `src/data/` | M | merged `fe43290` |
| Archive step 7a: shelf order, age hint + #63 | #39, #63 | `src/data/`, `src/config_archive.rs`, `src/tui/mod.rs`, `src/tui/form/render/` | M | merged `2331038` |
| Archive step 7b: `order = "recent"` | #39 | `src/data/`, new state file, `src/tui/`, `src/server/` | M | merged in `v1-3-wave-2` |
| A. CLI flags and serve banner | #70, #69 | `src/main.rs`, `src/server/startup.rs`, `Guide-Phone-Capture.md` | S | merged in `v1-3-wave-2` |
| B. Create collisions | #59, #67, #68 | `src/transport/`, `src/output/mod.rs`, `src/server/handlers/submit/write_step.rs`, `src/server/dto/`, `web/sw.js`, `web/app.js`, API contract, OpenAPI | M | merged in `v1-3-wave-2` |
| C. Table editor cursor | #64 | `src/tui/form/key/mod.rs`, `src/app.rs` | S | merged in `v1-3-wave-2` |
| D. Names and values | #61, #71, #72 | `src/autocreate.rs`, `src/output/template.rs`, `src/output/update.rs`, `src/tui/loop_.rs` | S | merged in `v1-3-wave-2` |
| #78: PWA endless retries | #78 | `web/sw.js`, `src/server/handlers/submit/`, API contract, OpenAPI | S–M | merged `ca4ca0c` |
| Archive step 8a: shelf screen | #39 | `src/tui/shelf_screen/`, `src/main.rs`, `src/tui/dashboard.rs` | L | merged `959befe` |
| Archive step 8b: shelf screen flags and fixes | #39 | `src/shelf/fix.rs`, `src/tui/shelf_screen/` | M | merged `06ec3d6` |
| Archive step 8c: shelf screen `/ filter` | #39 | `src/tui/shelf_screen/` | S | merged `4627a0c` |
| Archive step 9: docs | #39 | `pour - docs/`, `README.md` | M | merged `9ef28fb` |
| #83: create mode quotes `number` fields | #83 | `src/output/`, `src/autocreate.rs`, `src/shelf/restock.rs`, `src/priors/` | M | merged `189747c` |
| Docs pass | none | `pour - docs/`, `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md` | M | merged `72c1628`. Ran beside step 9, before 8c and #83 |
| #87, #88: vault root fixes found in QA | #87, #88 | `src/config.rs`, `src/init.rs`, `src/transport/api.rs` | S | merged `012c018` |
| Dashboard `a shelf` per module, found in QA | #89 | `src/tui/dashboard.rs`, `src/tui/shelf_screen/` | S | merged `120ab63` |
| Ctrl+J as Enter, found in QA | none | `src/lib.rs`, `src/tui/loop_.rs` | S | merged `2e1e119` |
| Release | none | docs, `Cargo.toml` | S | version bump, CHANGELOG `[1.3.0]` and PR record done 2026-12-11; date moved to 2026-12-28 after QA |

A, B, C, D and step 7b ran as milestone `v1-3-wave-2` and merged into `1-3-staging` at `92bdc6c` on 2026-12-10. A and B don't touch `src/tui/`. D shares `data/mod.rs` with step 7, so watch for conflicts there.

Cycle notes:

- **A.** Must merge before step 8. `--help` lists `shelf` once it exists, and step 8 adds that line.
- **B.** One typed "a note already exists" error from both transports, used by #59's no-clobber rename and by #67's final status. #68's #66 test then asserts the new code. Bump the shell cache (`CACHE_VERSION` `v6` to `v7`).
- **8a.** Left for 8b's scoping: `q back` on a lone shelf started from `pour shelf` quits; `bag_count`/`OptionRollup::bags` name the domain; a dead API costs a timeout per folder, not one; closed rows with `removed` before `added` show negative days, for the flags to catch; a lone `\` `source` normalizes to the vault root and gets no shelf and no message, which validation could refuse instead.
- **8b.** Its four open questions were answered by the main session overnight on 2026-12-11, on the user's behalf. The user confirmed all four the same morning (`.claude/cycles/archive/shelf-flags/brief.md`, Resolved). Q1: an on-shelf note marked `archived` with its last row closed gets `f move into archive/`, which reads the status key to pick a direction, against D2's "the folder decides"; a hand restore looks the same, so the pane also offers `r`. Q3: validation still accepts a `source` starting with `\`; refusing it is a one-way door left to the user. Q4: `/ filter` split out as 8c.
- **#83.** Filed from 8a's review as a restock bug, but `generate_frontmatter` quotes any numeric value in every create path, so it's older and wider than the archive. Decide whether it ships in 1.3.0 or 1.3.x, and what the CHANGELOG says about vaults that already hold quoted values. *[Decided 2026-12-11 by the user: 1.3.0, with restock, update-mode normalization (`18.0` → `18`), and toggle and counter included. Log cells and body tables keep what was typed. Priors compare `number` fields as numbers so old and new notes agree. The line is written down in [[Data-and-Text]]. Follow-ups #84 (lossless number type, assess first), #85 and #86 went to v1.3.x or later.]*
- **#87, #88.** Found in the release QA on 2026-12-11. The user decided both ship in 1.3.0, and that the vault root refuses every relative path, empty included, not only `~`. On the Inspector's finding the main session widened the shared check to refuse a root with whitespace around it, which tightens module roots too.
- **D.** The #61 escaper has to pass through every chrono specifier the current paths use (decision 4). #71 can change names: test it against names that exist today.

## Release Gates

**Code**

- [x] Archive steps 7b to 9 merged, and every in-scope cycle merged
- [x] CI green on #50: fmt, clippy and test on ubuntu and windows, doc, file-size. The shelf screen has to fit the 800-line limit
- [x] `Cargo.toml` and `Cargo.lock` go from `1.2.0` to `1.3.0` (MINOR: the archive and `pour shelf` are new)

**CHANGELOG**

- [x] `[Unreleased]` becomes `[1.3.0] — <date> — <title>`: `[1.3.0] — 2026-12-28 — Option Archive, Shelf Screen & Fixes`, moved from 2026-12-11 after QA. Move it again if the merge lands on another day
- [x] Upgrade notes for each change that can stop a config loading or change what Pour writes. At least: the `0.5.0` guard, and that a `0.4.0` config is not protected; update mode refusing a multi-line value (step 3); the collision status for API clients (#67); unknown `-` flags becoming usage errors (#70); any filename change from #71

**Docs** (CLAUDE.md's list, plus what the archive adds)

- [x] `02 references/field-types.md`: `archive` table, `order`, `format = "date"`
- [x] `02 references/keyboard-shortcuts.md`: dropdown archive keys, shelf screen keys, dashboard shelf entry
- [x] `04 architecture/System-Architecture-Overview.md`: `src/shelf/`, the shelf screen, `config_archive.rs`, `move_note.rs`, `rewrite_note.rs`
- [x] `08 specs/pour-design-spec.md`: deviations annotated inline
- [x] `08 specs/pour-option-archive.md`: status line, §12 ticks, §13 open questions answered or carried
- [x] `08 specs/pour-api-contract.md` and `02 references/pour-openapi.yaml`: #67's status and code
- [x] `01 concepts/Inline-Note-Creation.md`, `The-3-Tier-Data-Fallback`, `03 guides/Guide-Config-to-Vault.md`, `Guide-Phone-Capture.md` (#69)
- [x] `09 milestones/v1.0.0-Release.md` and `v0.2.0-Foundation.md`: limitations and gates
- [x] `00 index/`: link the PR record
- [x] `README.md`: archive config example, `pour shelf`, dependency table if `Cargo.toml` changed (`--version` done in cycle A)
- [x] `CLAUDE.md`: the overview adds `pour shelf`
- [x] `pour - docs/10 PRs/v1.3.0-<title>.md` record, as v1.2.0 has
- [x] [[pour-config-authoring]] D8 and §7 rewritten to match decision 1
- [x] [[pour-v1.2.0-plan]] status set to shipped
- [x] Fixes found in the wave-2 cycles: the #59 CHANGELOG bullet and `src/transport/fs.rs` doc comment overstate power-loss safety (no fsync); API contract §9 calls every 4xx recoverable, but `note_exists` is final; §6.3 needs a sentence on recent order (wording in the `recent-order` impl-notes); the #71 bullet doesn't say a `{{field}}` value in an autocreate template path loses a trailing dot; `Inline-Note-Creation.md` and `field-types.md` say module paths get "the same filename rules" as stubs, but they don't trim a leading or trailing `-`; the phone guide doesn't mention `sudo` or `tailscale set --operator=$USER` for `tailscale serve`, and says the banner prints one line when it prints three; the architecture overview's CLI forms leave out the new flags

**PR #50**

- [x] A closing keyword before every fixed issue number
- [ ] Merge commit, not squash. Don't push a tag. Approve `production`. Check that the release has a Linux and a Windows archive and that `install.sh` picks it up. Close the milestone
- [ ] `RELEASE` secret still valid. Check its expiry date rather than assume

**Manual test in real Obsidian**

*[2026-12-28: run as live use on the user's real vault over the API rather than this list. The archive, restock, shelf and priors items held up there. The rest went to #93 (`pour serve`, phone) and #94 (edge cases) for v1.3.x; see the PR record's "How it was verified".]*

Use a scratch vault, a temp `POUR_HOME` and `POUR_CONFIG`, and an Obsidian profile whose Local REST API is not the live vault's. Over both transports:

- [ ] Archive from the dropdown. The note moves to `archive/`, the log row closes, the status key flips, and old `[[wikilinks]]` still resolve in Obsidian
- [ ] Restock from the D7 prompt, from the `Ctrl+E` list and from the shelf screen. The note moves back, a row is added, and the capture continues with the option selected. Note whether the API restock ever needs its 404 retry
- [ ] How long the archive listing lags after a move over the API, and how long the first `Ctrl+E` takes against a real archive folder
- [ ] Retype an archived name with `allow_create`. You get the prompt and no second note
- [ ] Autocreate a new bean. Bag 1 is seeded
- [ ] Shelf order and the age hint, including a legacy `roast_date` that shows `~`
- [ ] A frontmatter key with a YAML comment, and a template with no `archive/` folder yet
- [ ] A wrong `base_path` in API mode refuses to move anything
- [ ] #65 and #66 against real Obsidian
- [ ] #69: open the PWA on a real phone through the HTTPS route the banner prints (for example `tailscale serve`), stop `pour serve`, submit a capture, and see "Queued — will sync when online." Start the server again and check the capture drains
- [ ] #78 on a real Android phone in Chrome, through the HTTPS route: queue a capture, make `pour serve` answer 5xx (or stop it), and check the server log shows retries spaced minutes apart, not back to back. A capture whose path renders `CON.md` stays queued with `invalid_path` and can be edited
- [ ] `pour serve` with an archived name submitted. It gets linked, the `option_archived` warning comes back, and nothing is created

## Risks

- **The 409 overload.** `idempotency_replay_in_flight` is a retryable 409, and `sw.js` keeps every 4xx queued. #67's drain branch has to read `error.code`. On plain HTTP there is no service worker, so `app.js` has to show the final error as well.
- **#67 and #60 together.** After a server restart, a retried create whose first attempt landed gets the new "note exists" error, a failure for a capture that is in the vault. The message should name the path so the user can check.
- **#71 can change names.** `sanitize_filename` decides both a new note's stem and archived-name matching. Stripping a trailing dot means a value that used to match an existing `Foo..md` no longer does.
- **Step 8 size.** The shelf screen has flags, fixes, rollups and a picker. The flags and their one-key fixes are the natural cut if it runs long.
- **Docs volume.** The archive touches more reference docs than v1.2.0 did. Step 9 and the docs pass are both needed. Don't fold them together.
