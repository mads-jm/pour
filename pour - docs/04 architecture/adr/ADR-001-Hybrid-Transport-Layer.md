---
tags:
  - architecture
  - adr
  - transport
date created: Tuesday, March 31st 2026, 10:02:51 pm
date modified: Saturday, October 3rd 2026, 6:47:18 am
---

# ADR 001: Hybrid Transport Layer (API with FS Fallback)

__Date:__ 2026-03-31  
__Status:__ Accepted

__Context:__  
The core ethos of `pour` is killing friction. Relying solely on the [[obsidian-local-rest-api|Obsidian Local REST API]] means data entry fails if the Obsidian Electron client is closed. Relying solely on the filesystem means missing out on advanced API features when the vault is open.

__Decision:__  
Implement a dual-pronged `Transport` dispatcher.
1. Attempt an HTTP connection to the Local REST API first using [[reqwest]] with a 5-second timeout.
2. If the connection is refused, automatically fall back to direct filesystem writes via `std::fs`.

__Consequences:__  
* __Positive:__ Maximum resilience. The user never loses a log entry due to application state.
* __Negative:__ Feature asymmetry. The API backend returns raw filenames (for example, `latte.md`) while the FS backend returns file stems (`latte`). This requires normalization in [[The-3-Tier-Data-Fallback]].

__Note (2026-10-02):__ The fallback is wider and narrower than step 2 says. `Transport::connect` falls back to the filesystem whenever `api_port` or `api_key` is unset, the client fails to build, or the connection check fails, not only on a refused connection. Since v1.1.0, a module with its own `base_path` always writes over the filesystem (`Transport::for_module`), because the Local REST API can only reach the vault it serves. And in `update` mode, a backend that cannot serve the frontmatter PATCH returns `Unsupported`, and `write_update` retries that write over the filesystem.

__Note (2026-12-08):__ API mode now touches the disk for one operation. The Local REST API can't move a note, so `Transport::move_note` renames it under `effective_base_path()` in both modes. In API mode it first checks that the note there matches, byte for byte, what Obsidian returns, and refuses if it doesn't. A move therefore needs Obsidian reachable and `base_path` right, where other API operations need only the first. See [[pour-option-archive]] §7.1.

See also [[System-Architecture-Overview]], [[pour-design-spec]], and [[v0.1.0-report]] (sprint 2).




