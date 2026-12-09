---
tags:
  - spec
  - release
  - v1
date created: Tuesday, December 8th 2026
date modified: Tuesday, December 8th 2026
status: active
---

# V1.2.0 Release Plan

v1.2.0 ships what is already on `main` (the priors panel, the completion sound, and the fixes since v1.1.0) plus eight open bugs. No new features go in. The [v1.2.0 milestone](https://github.com/mads-jm/pour/milestone/1) lists the bugs, and this doc groups them into cycles.

## How the Work Lands

- All of it goes on `1-2-staging`, which starts at `c6f0aa6`, the same commit as `main`.
- Each cycle forks from `1-2-staging` and merges back there once the Inspector approves. `/cycle-land` stops after checking the cycle branch out, so one step follows it:

  ```bash
  git checkout 1-2-staging && git merge --no-ff <cycle-branch>
  ```

- One PR takes `1-2-staging` to `main`.
- `[Unreleased]` in `CHANGELOG.md` gets an entry from every cycle. Two cycles built in parallel will conflict there and nowhere else that matters.

__Open the PR as a draft after cycle 1 lands.__ `ci.yml` runs on pull requests and on pushes to `main`, so pushing `1-2-staging` alone runs nothing. Without the draft, the first Windows build of eight fixes happens on release day. That is how v1.1.0 went wrong (see [Release](#release)).

__Merge it with a merge commit, not a squash.__ Recent PRs were squashed, but squashing this one turns eight unrelated fixes into a single commit that `git bisect` can't split.

## Cycles

| # | Cycle | Issues | Touches | Size |
|---|---|---|---|---|
| 1 | Queued-capture edits | #47, #48 | `web/` | medium |
| 2 | Priors corpus and empty panels | #36, then #35 | `src/priors/` | medium |
| 3 | Serve fixes | #33, #38 | `src/tui/loop_.rs`, `src/server/handlers/submit/` | small |
| 4 | Form overlays and table keys | #22, #37 | `src/tui/form/` | small |
| 5 | Release | none | docs, `Cargo.toml` | small |

This keeps the milestone's order except that #38 moves up to sit with #33. Cycles 1 to 4 touch different code, so they can run in parallel. Cycle 1 goes first because it is the only one where Pour loses something the user typed.

### 1. Queued-capture Edits (#47, #48)

Both bugs are in the same two functions, `editQueueRecord` and `handleSubmit` in `web/app.js`, and they have to ship together. Today #47 keeps the original by accident. Fix it alone and the edit replaces the original, so the rows and capture time that #48 drops are gone for good.

The cycle's brief holds the scope.

- [ ] Editing a queued capture offline leaves one record, holding the edit
- [ ] The edit is what reaches the vault
- [ ] Editing shows the composite rows, and saving keeps them
- [ ] Saving an edit keeps the original `captured_at`

### 2. Priors Corpus and Empty Panels (#36, #35)

#36 goes first. #35 makes dated folders work, and the default `me` and `todo` modules have dated folders and body-only fields. With #35 alone, they go from no panel to a blank one.

- [ ] #36: a module with no frontmatter field to show gets no zero-config panel
- [ ] #35: a module with `%Y` or `{{field}}` in its folder finds its earlier captures, over both transports
- [ ] The 500-note cap holds across subfolders

Settle these when scoping:

- __Which modes get a zero-config panel (#36).__ Recommended: `create` and `update` only. `append` never writes frontmatter, so its panel can only show keys something else wrote. An explicit `[priors]` block still turns it on.
- __Which 500 notes (#35).__ Both transports list names A to Z and the fetch stops at 500, so a folder of date-named notes keeps the oldest 500. Walking year folders reaches that cap sooner. Recommended: newest first.
- __Module roots.__ `resolve_priors` (`src/tui/loop_.rs:1667`) reads through `app.transport`, while every write goes through `Transport::for_module`. A module with its own `base_path` therefore looks for priors in the vault, not in its root. Found by reading the code, not run, and it has no issue yet. Recommended: fix it here, since it is the same "finds nothing" symptom.

### 3. Serve Fixes (#33, #38)

- [ ] #33: the server started with `s` runs until Ctrl+C, and only the drain after that is capped at 5 s
- [ ] #33: a test keeps the server up longer than the drain limit before signalling shutdown
- [ ] #38: the `Location` header names `/api/v1/captures/{history_id}`, and a test follows it to a 200

Two comments in the `Action::Serve` arm say that if the Ctrl+C handler fails to install, the 5 s timeout ends the server. Fixing #33 removes that fallback. The sender is dropped in that case, which resolves the shutdown future, so the server should stop on its own. Check it rather than trust the comment.

`tests/server_submit.rs:445` asserts the wrong path today, and gets inverted.

### 4. Form Overlays and Table Keys (#22, #37)

- [ ] #22: the select dropdown and the table editor open directly below their field when a two-row item sits above it
- [ ] #22: an `allow_create` dropdown doesn't cover its own search field
- [ ] #37: `s`, `l` and `p` type into a cell
- [ ] #37: the preset keys still work, under new bindings

Recommended for #37: `Ctrl+S`, `Ctrl+L` and `Ctrl+P`. Cells have no separate edit mode, so there is no state where a bare letter is safe to take. The form's own `Ctrl+S` already ignores an open table.

#22 also has to land before step 6 of [[pour-option-archive]], which is v1.3.0 work on the same dropdown.

### 5. Release

Docs and version bump, on `1-2-staging`, after cycles 1 to 4.

- [ ] `CHANGELOG.md`: `[Unreleased]` becomes `[1.2.0]` with a date and title
- [ ] `Cargo.toml` and `Cargo.lock`: `1.1.0` to `1.2.0`
- [ ] `config_version` stays `0.4.0`, since every key added since v1.1.0 is optional
- [ ] `pour - docs/10 PRs/`: a v1.2.0 record, as v1.1.0 has
- [ ] Limitations these fixes retire come out of `field-types.md` (the priors paragraph), `keyboard-shortcuts.md` (the `s`/`l`/`p` note), `pour-tui-serve-handoff.md` and `SPECS.md` (the 5 s bug), and `pour-openapi.yaml` and `pour-api-contract.md` (the `Location` path)
- [ ] `pour-project-standards.md` §7 and `CONTRIBUTING.md` stop saying to push the tag by hand (next section)
- [ ] PR body has a closing keyword in front of every issue number: `Closes #22, closes #33, …`

## Release

__v1.1.0 was never published.__ Its tag exists, but the newest GitHub release is v1.0.0, so `install.sh` and `install.ps1` still install v1.0.0. The release workflow skips any version whose tag already exists. The v1.1.0 release runs failed their tests, and by the time a run passed, the tag was there. Both `pour-project-standards.md` and `CONTRIBUTING.md` tell you to push the tag by hand, which sets the same trap again.

So for anyone using the installers, v1.2.0 carries everything since v1.0.0, and its release notes should say so. `generate_release_notes` will likely start from v1.1.0.

1. Mark the PR ready. CI must be green on Linux and Windows, and the macOS build job should be too. It can't block the merge, but the release builds macOS, and a failure there stops the publish.
2. __Don't push a `v1.2.0` tag.__ The workflow creates it.
3. Merge. The version bump is in the PR, so __merging is releasing__.
4. Approve the `production` deployment in the Actions tab. The publish job waits there.
5. Check that the v1.2.0 release has three archives, and that `install.sh` picks it up.
6. Close the milestone.

The publish job signs in with the `RELEASE` secret, set on 2026-04-22. If that token has expired, the job fails at the last step. Check its expiry before merging.

## Not in v1.2.0

| Where | Issues |
|---|---|
| v1.3.0: Option archive | #39 |
| Text entry | #24, #23, #25, #21 |
| Priors on the phone | #13, #15, #12, #29 |
| Someday | #8, #9, #10, #14, #16, #26, #31 |

The local `note-move-rewrite` branch (one commit, `move_note` and `rewrite_note`) is v1.3.0 work and stays off `1-2-staging`.
