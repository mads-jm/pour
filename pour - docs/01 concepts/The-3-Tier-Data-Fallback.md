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

When the TUI opens a form that requires dynamic data, it calls `fetch_field_options()` (`src/data/shelf_order.rs`) for each field and waits for it before showing the options. There is no cache-first render and no background refresh. That function lists through `fetch_options_with_tier()` (`src/data/mod.rs`), which also backs server autocreate, and `GET /api/v1/options` calls `fetch_field_options()` too, so all three agree on what the options are. The degradation path has three tiers:

1. __Tier 1 (Transport):__ Attempts to read the live directory via the active [[ADR-001-Hybrid-Transport-Layer|transport layer]] (`API` or `FS`). A listing that succeeds is the answer, even when the folder holds no notes: the select gets zero options, and every successful listing, empty included, overwrites that source's cache entry.
2. __Tier 2 (Cache):__ Only if the listing errors (the folder is missing, the API is unreachable) does it query the atomic local JSON cache at `~/.pour/cache/state.json`.
3. __Tier 3 (Empty Fallback):__ If the listing errored and the cache entry is missing, empty, or corrupt, it returns an empty vector, dynamically shifting the UI to accept free-text input rather than a strict select list.

## After the Listing: Shelf Order

A field in shelf order (an archive-enabled `dynamic_select`, unless it says `order = "listing"`) whose listing answered gets one more step before the form opens: Pour reads the frontmatter of each listed note, one at a time over the transport that listed them, and sorts the options oldest first by the dates `archive.order` names. Over the API that is one GET per note, so N on-shelf notes cost 1 + min(N, 500) requests. A read that fails leaves that option undated, an unreachable Obsidian stops the reads, and the form opens either way. Options from the cache or empty tiers are never read and keep their cached order. The cache entry holds the names in listing order, as before. A field in listing order, and one without an archive table, sends the listing and nothing else. See [[field-types#Archive Table]] and [[pour-option-archive]] §8.2.

A field in recent order (`order = "recent"`) sorts by the local `~/.pour/cache/recent_options.json` instead: the options it last picked go first, newest first, and the rest follow in the order the tier gave them. That needs no vault request, so it applies to options from the transport tier and from the cache tier alike, and the field sends the listing and nothing else. The cache entry still holds listing order.

Up to 1.1.0 an empty listing fell through to the cache, so emptying a folder by hand brought every cached option back (#40).

*Caveat, API transport:* Over the Obsidian Local REST API, a non-root folder with no files under it at any depth answers 404, the same answer as a missing folder, so pour treats it as a listing error and the cache still answers there. A folder that holds only an `archive/` subfolder with notes in it lists normally and gives zero options. Pour does not map a 404 to an empty listing, because that would also empty the dropdown for a mistyped `source`.

This fallback behavior is part of the broader [[System-Architecture-Overview]].

*Note: Options are the stems of the folder's `.md` notes. Subfolders (such as an `archive/` folder) and other files are not options. Both backends produce this shape through `list_directory_entries`, so cached values match whichever backend fetched them.*

## The Archive Folder and the Cache

The archive folder of an archive-enabled field doesn't go through these tiers, and nothing caches it. Pour lists it in three places: `Ctrl+E` in the dropdown, a value that would otherwise be created as a new note, and the shelf screen. Archive and restock also read the one note's path in the archive folder, to catch a name that's in both folders. A missing archive folder, or a 404 over the API, reads as empty. Any other failure is an error, never a cue to fall back.

Archive and restock keep the on-shelf entry in `state.json` current. An archive from the dropdown removes the name from the entry for the field's `source`, and a restock from the dropdown adds it, creating the entry if there isn't one. The shelf screen never reads the cache. Its archive removes the name from the entry for each spelling of the shelf's `source`, since two fields can write the same folder differently, such as `Coffee/Beans` and `Coffee/Beans/`. `f` does the same when it finishes a move into the archive folder. A restock from the archive folder on the shelf screen adds the name only to entries that already exist. The screen can open before any form has listed the folder, and an entry it made would hold that one name, which a later failed listing would offer as the whole shelf.

## Output Side: Inline Creation

When `allow_create = true` on a `dynamic_select` field, the fallback pipeline gains a write path. Novel values entered via freetext (at any tier) trigger auto-creation of bare notes on form submit, seeding the cache for future sessions. See [[Inline-Note-Creation]] for details. On a field whose template has an archive table, a value that names a note in the archive folder isn't novel. Pour links the archived note, after a restock or as a use once, and creates nothing. See [[Inline-Note-Creation#Archived Options]].




