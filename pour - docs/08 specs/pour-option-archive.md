---
tags: [spec, fields, dynamic_select]
aliases:
  - option archive
  - archived options
date created: Tuesday, November 10th 2026, 4:29:24 pm
status: stub — not scoped
date modified: Tuesday, November 10th 2026, 4:29:24 pm
---

# Pour Option Archive

> Stub. Records the problem, what exists today, and the questions to settle. Nothing below is decided. Tracking issue: [#39](https://github.com/mads-jm/pour/issues/39).

## 1. Problem

A `dynamic_select` lists every `.md` note directly inside its `source` folder. Once an option stops being current, like a finished bag of beans, a retired brewer or a closed project, its note stays in the folder and stays in the dropdown. The list grows forever, and the options you want get buried under ones you'll never pick again.

The note itself should stay. Old captures link to it, priors read it, and it's the record of what that bag was. What should change is whether it's offered at capture time.

## 2. What exists today

- Options come from a non-recursive directory listing (`src/transport/fs.rs:275`, `src/transport/api.rs:237`), normalized to stems with subfolders dropped (`src/data/mod.rs:59`). The same listing runs in three places: the TUI (`src/data/mod.rs:28`), `GET /api/v1/options/:module/:field` (`src/server/handlers/options.rs:99`), and submit autocreate (`src/server/handlers/submit/autocreate_step.rs:61`).
- There's no filter key on `dynamic_select`. See `source`, `allow_create`, `create_template` in [[field-types]].
- **Workaround:** move the note into a subfolder (`Beans/Archive/`). The listing skips it, and wikilinks resolve by name, so old captures keep linking. It breaks in two ways:
  - Archiving the last note leaves an empty listing, which falls back to the stale cache and brings everything back. That's bug [#40](https://github.com/mads-jm/pour/issues/40), and it should be fixed whatever this spec decides.
  - Typing an archived name again with `allow_create = true` counts as novel and creates a second `Beans/<name>.md`, so `[[<name>]]` now matches two notes.
- [[ADR-007-Frontmatter-Reader]] gives Pour a frontmatter parser (`src/data/frontmatter_read.rs`), and the API transport can fetch pre-parsed frontmatter (`read_note_json`, `src/transport/api.rs:482`). Priors uses both, capped at 500 notes per resolve.

## 3. Candidate directions

Not ranked yet.

### A. Frontmatter flag on the option's note

The field declares a rule, the option's note carries the state:

```toml
[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
source = "Coffee/Beans"
hide_when = { status = "finished" }   # name and shape open
```

The fact lives on the bean note, so Dataview can query it ("bags finished this month") and nothing moves. The cost is reading every option's frontmatter on each form open: one listing plus N note reads over the API, or N file reads on disk.

### B. Archive subfolder, made official

Keep the folder convention, but have Pour know about it. Fix #40, and have autocreate check `source/<archive>/` before creating, so a returning name revives the old note instead of duplicating it. It costs nothing at form open. Archiving means moving a file, and the "finished" state isn't queryable without a path filter.

### C. Pour-side list

Store archived names in `~/.pour/` state. It's the cheapest to build and invisible to the vault. That's the weakness: the vault stops being the source of truth, and a second machine or the PWA host disagrees about what's archived.

## 4. Open questions

1. **Which direction?** A, B, C, or A with B's revive-on-retype behavior.
2. **Config shape.** One key/value, a list of values (`status in [finished, gifted]`), or a general predicate? Should the rule live on the field, or on the template that creates the notes, so every field sharing a `source` agrees?
3. **Archiving from Pour.** Is there a TUI action to archive the highlighted option (writes `status: finished` with the existing `update`-mode frontmatter edit, or moves the file)? Or is archiving always done in Obsidian?
4. **Seeing archived options.** Can you still reach an archived option, say a key that toggles them into the list, dimmed? Typing an exact archived name into an `allow_create` select should offer to un-archive rather than create a duplicate.
5. **Cost of reads.** For direction A: is reading N notes per form open acceptable at real sizes (your bean folder today, a few hundred later)? Does the per-option read go in `state.json` keyed by mtime, or should the read wait until the dropdown opens?
6. **Parity.** The TUI, the options endpoint and the autocreate step must agree on what's archived. Shared helper in `src/data/`, same as the #40 fix?
7. **Priors and lookups.** Archived beans should still match in priors and resolve in [[pour-lookup-fields]]. Confirm that nothing outside the dropdown filters on archive state.
8. **Ordering.** Once archiving thins the list, does the dropdown want a sort (recent use, `date created`) rather than listing order?

## 5. Cross-references

- [[field-types]] — `dynamic_select`, `allow_create`, autocreate behavior
- [[The-3-Tier-Data-Fallback]] — listing → cache → freetext
- [[Inline-Note-Creation]] — autocreate and `create_template`
- [[ADR-007-Frontmatter-Reader]]
- [[pour-habit-capture]] — the frontmatter edit an in-TUI archive action could reuse
- Issues: [#39](https://github.com/mads-jm/pour/issues/39) (this feature), [#40](https://github.com/mads-jm/pour/issues/40) (empty listing serves stale cache)
