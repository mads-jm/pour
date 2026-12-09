---
tags:
  - concept
  - data
  - fallback
date created: Tuesday, March 31st 2026, 10:03:56 pm
date modified: Saturday, October 3rd 2026, 6:47:21 am
---

# The 3-Tier Data Fallback Pipeline

Used for populating `dynamic_select` UI fields in the [[ratatui]] form flow, so a select still has options when the transport can't list its folder.

When the TUI opens a form that requires dynamic data, it calls `fetch_options()` (`src/data/mod.rs`) for each source and waits for it before showing the options. There is no cache-first render and no background refresh. The same function, through `fetch_options_with_tier()`, also backs `GET /api/v1/options` and server autocreate, so all three agree on what the options are. The degradation path has three tiers:

1. __Tier 1 (Transport):__ Attempts to read the live directory via the active [[ADR-001-Hybrid-Transport-Layer|transport layer]] (`API` or `FS`). A listing that succeeds is the answer, even when the folder holds no notes: the select gets zero options, and every successful listing, empty included, overwrites that source's cache entry.
2. __Tier 2 (Cache):__ Only if the listing errors (the folder is missing, the API is unreachable) does it query the atomic local JSON cache at `~/.pour/cache/state.json`.
3. __Tier 3 (Empty Fallback):__ If the listing errored and the cache entry is missing, empty, or corrupt, it returns an empty vector, dynamically shifting the UI to accept free-text input rather than a strict select list.

Up to 1.1.0 an empty listing fell through to the cache, so emptying a folder by hand brought every cached option back (#40).

*Caveat, API transport:* Over the Obsidian Local REST API, a non-root folder with no files under it at any depth answers 404, the same answer as a missing folder, so pour treats it as a listing error and the cache still answers there. A folder that holds only an `archive/` subfolder with notes in it lists normally and gives zero options. Pour does not map a 404 to an empty listing, because that would also empty the dropdown for a mistyped `source`.

This fallback behavior is part of the broader [[System-Architecture-Overview]].

*Note: Options are the stems of the folder's `.md` notes. Subfolders (such as an `archive/` folder) and other files are not options. Both backends produce this shape through `list_directory_entries`, so cached values match whichever backend fetched them.*

## Output Side: Inline Creation

When `allow_create = true` on a `dynamic_select` field, the fallback pipeline gains a write path. Novel values entered via freetext (at any tier) trigger auto-creation of bare notes on form submit, seeding the cache for future sessions. See [[Inline-Note-Creation]] for details.




