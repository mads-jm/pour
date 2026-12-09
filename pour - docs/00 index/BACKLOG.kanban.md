---

kanban-plugin: board
date created: Tuesday, April 7th 2026, 2:52:17 am
date modified: Saturday, October 3rd 2026, 6:47:24 am

tags:
  - feature
  - cq
  - question
---

# Inbox

- [ ] Preset save/delete only on preset/submit screen
- [ ] Review text entry across mads.modules (textarea/popover for notes)
- [ ] Handle missing file in append mode (template fallback)
- [ ] Callout type configurable per module/textarea
- [ ] Composite dynamic select (submenus)
- [ ] User-configurable Obsidian commands
- [ ] Multi-path resolution / fallbacks
- [ ] Complex tuple array field — `composite_array` evolution
- [ ] Vault configuration sync
- [ ] Icon validation (length, grapheme, control chars)
- [ ] TUI test coverage for icon rendering
- [ ] `secrets.toml` file permissions on Unix
- [ ] `App.deferred_stderr` not drained on panic — autocreate diagnostics may be lost
- [ ] `required` + `show_when` — clear value on hide or preserve for toggle-back?
- [ ] `semver` crate vs hand-rolled — ~30KB, eliminates edge cases.
- [ ] Field vs module icon asymmetry — field icons cosmetic only, intentional?
- [ ] Icon ordering in frontmatter — position 0 deliberate for Dataview sorting?

# Scoping

- [ ] Config authoring (v1.3, with the option archive) — key table, one token grammar, one field type, `pour config check`/`preview`/`migrate`, intent-first new-module flow. Folds in "Configuration validation UI", "Config migration" and [#41](https://github.com/mads-jm/pour/issues/41). Spec: [[pour-config-authoring]].
- [ ] Priors / review panel __L2__ — `overlap`/`window` match modes, select/tag `mode` summaries, `me`/`note` recent-N + `#tag` overlap, PWA panel + `POST /api/v1/priors/{module}`. Spec: [[pour-review-priors]] §10 (L2).

# Ready

# In Progress

# In Review

# Done

- [x] Form value-side cursor uses byte offset; CJK/emoji in field *values* can drift (prompt-side fixed in v0.2.1). Textarea popout and single-line rows now place the cursor by display width.
- [x] Text area double newline in blockquote output
- [x] Priors / review panel __L1__ (coffee, TUI) — config-declared read-back of best prior captures at capture time; shared frontmatter reader + wikilink stripper foundation. Spec: [[pour-review-priors]] (shipped). Story: [[priors_at_the_pour]]. ADR: [[ADR-007-Frontmatter-Reader]].

%% kanban:settings

```
{"kanban-plugin":"board","list-collapse":[]}
```

%%
