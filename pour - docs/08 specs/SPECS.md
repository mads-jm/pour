---
tags:
  - index
date created: Tuesday, April 7th 2026, 3:14:07 am
date modified: Friday, December 11th 2026
---

# Specs

Feature and component specifications.

## Specifications

- [[pour-design-spec]] — Aspirational design spec; annotate deviations inline
- [[pour-api-contract]] — REST API contract for the PWA companion server (`/api/v1/`). Ratified and shipped in v0.3.0; v1.1.0 additions annotated as deviations. Amended through round 13. v1.3.0 adds rounds 12 and 13, the final `409 note_exists` and `422 invalid_path`, and §6.3 notes that `options` follow a field's shelf or recent order.
- [[pour-append-target-recovery]] — Append-target recovery when the daily note is missing (`create_note`, dashboard `⚠ missing`, confirm-on-submit). Not started.
- [[pour-preset-hierarchy]] — Hierarchical drilldown preset picker: `preset_axes` config, data model, UX, overwrite confirm, validation. TUI shipped in v0.3.0; PWA drilldown not started.
- [[pour-lookup-fields]] — Computed/lookup field type that resolves frontmatter from a linked vault note (e.g. `days_off_roast` from bean's `roast_date`). Draft, not started.
- [[pour-option-archive]] — Archive and restock `dynamic_select` options (bags of beans) via an `archive/` subfolder, with a per-note bag log, a TUI shelf screen, and oldest-roast-first (FIFO) shelf order. Config on the template. In progress: build steps 1 to 7, 8a, 8b and 9 are done, and 8c (`/` filter) is open. Autocreate seeds a new note's log, and `pour serve` links an archived name as a use once. In the TUI, `Ctrl+D` archives the highlighted option, `Ctrl+E` lists the archived options with their dates, and a typed or listed archived name offers a restock or a use once. `pour shelf`, or `a` on the dashboard, opens the shelf screen, with each option's log and rollups, `a` and `r` to archive and restock, and a `!` flag on a note that disagrees with its folder or its log, with `f` to fix it where a fix exists.
- [[pour-review-priors]] — Inline "Priors" review panel: config-declared match/rank/summary of prior captures at capture time. L1 and L1.5 reference columns shipped in v1.2.0 (TUI); L2/L3 not started.
- [[pour-pwa-contract-typing]] — TypeScript contract types for the PWA via JSDoc + OpenAPI codegen. Not started.
- [[pour-pwa-roadmap]] — PWA companion roadmap and phase plan. Phases 1, 1.5 and 2 shipped in v0.3.0; Phase 3 and the utoipa migration not started.
- [[pour-phase2-task-backlog]] — Task cards for PWA Phase 2 (offline queue, service worker, sub-form, preset mutation, history heatmap). Complete, shipped in v0.3.0. Six acceptance criteria deviate, annotated inline.
- [[pour-tui-serve-handoff]] — Press `s` on the dashboard to run `pour serve` inline. Shipped in v0.3.0 with deviations.
- [[pour-v1.3.0-plan]] — Path to v1.3.0: the option archive plus the milestone's bugs, grouped into cycles on `1-3-staging`, with the decisions made 2026-12-09, the release gates and the manual test. Active.
- [[pour-v1.2.0-plan]] — Path to v1.2.0: the 17 milestone bugs grouped into cycles on `1-2-staging`, plus a docs pass, one PR to `main`, and the release steps. Shipped: v1.2.0, merged 2026-12-09 in PR #52.
- [[pour-config-authoring]] — Making `config.toml` writable without reading the whole schema: a key table in code, key-path errors, one field type, one token grammar (`config_version` `0.6.0`), and building modules from the TUI. Draft targeting v1.4, not started; its decisions are proposals.
- [[pour-v1-decomposition]] — v0.3 → v1.0 god-module decomposition, dedup and hardening plan. Complete, shipped in v1.0.0.
- [[pour-fit-module-brief]] — Design brief for a `pour fit` workout module. Draft, not started.
- [[pour-project-standards]] — Project standards: error discipline, pub visibility, file-size budget, write paths, test conventions, workflow, release strategy. Active.
- [[pour-roots-and-hooks]] — Capture beyond the vault: per-module `base_path` override + `post_write_shell` write hooks (auto commit+push), plus a potential `file_select` file-picker expansion. Part 1 shipped in v1.1.0 with deviations annotated; the file picker is not started.
- [[pour-habit-capture]] — Frontmatter mutation primitives: `update` write mode, `toggle`/`counter` field types with goals, date-target resolution (`rollover`/`--date`), one-shot argv capture. Includes the ambient-state-vs-event-note creed. v1 shipped in v1.1.0; v1.1 date targeting and v2 limits not started.

## Index

![[SPECS.base]]