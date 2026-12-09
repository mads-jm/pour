---
tags:
  - guide
  - pwa
  - serve
date created: Friday, October 2nd 2026, 10:40:00 pm
date modified: Saturday, October 3rd 2026, 6:47:18 am
---

# Guide: Capturing From Your Phone

`pour serve` is the second front door. It runs the same engine as the TUI behind a small [[ADR-005-PWA-Companion|PWA]], reachable from any browser on your LAN, and writes the same Markdown to the same vault. The vault never knows which door a capture came through.

## Starting the Server

From the TUI dashboard, press `s`. The dashboard suspends, the server starts in the same terminal on port 8421, and the QR code prints there. If the port is taken, the dashboard comes back with a warning instead. `Ctrl+C` stops the server and brings the dashboard back. One process, one terminal.

The server runs until you press `Ctrl+C`. If a phone request is still open 5 s after that, the server stops it, waits for it to finish stopping, and the dashboard shows `serve: a request was still open after the 5s drain limit, so it was stopped. A capture sent just before that may already be saved.` If that capture's write finished before the cut, the phone never got its reply. A page with a service worker queues the capture and sends it again on the next sync. A page without one shows "Submit failed — server unreachable." and sends nothing until you tap Pour again. The plain `http://` address `pour serve` prints gives you a page without one, for the reason under [[#What the PWA Does]]. Either way, a resend reaches a server that never saw its idempotency key, so it writes again. An `append` module, such as `me` or `todo`, gets a second entry in the same daily note. A `create` module whose path comes out the same, such as `coffee` with the same bean on the same day, is refused because a note already exists there, so the phone shows an error, or a queued capture stuck on `write_error`, for a capture that is already saved. A `create` module whose path differs on each write gets a second note. Stopping a request this way has four more costs:

- A module with `post_write_shell_on_serve = true` whose hook is still running at 5 s keeps its note but records no history entry, and a resend writes a second note.
- Over the Obsidian API, a stopped request can leave part of its work done, such as option notes created without the capture, or some of an `update` module's keys set and not others. Pour doesn't roll these back.
- Over the Obsidian API, Obsidian can still save a note it already received after the warning shows.
- The wait has no limit. If a file write never returns, as on a dead network mount, the dashboard doesn't come back.

None of this applies to `pour serve` from the command line, where `Ctrl+C` ends the process straight away.

From the command line:

```bash
pour serve            # default port 8421
pour serve --port 9000
```

On startup pour prints a QR code and the raw URL. The URL carries your token as a query parameter for the first visit. The PWA strips it from the address bar, keeps it in the browser's local storage, and sends it as an `Authorization` header from then on.

The capture path:

```
Phone → POST /api/v1/submit/:module → axum → engine → vault
```

The full HTTP contract is in [[pour-api-contract]] and `02 references/pour-openapi.yaml`.

## Add to Home Screen

iOS and Android browsers offer "Add to Home Screen". That gives the PWA an icon and app-like launch. No app store involved.

The PWA ships a vector `web/icon.svg`. Some home screens want raster PNGs. ImageMagick isn't bundled; to generate them yourself:

```bash
magick web/icon.svg -resize 180x180 web/icon-180.png
magick web/icon.svg -resize 192x192 web/icon-192.png
magick web/icon.svg -resize 512x512 web/icon-512.png
```

A release build embeds everything under `web/` at compile time and serves it at `/static/{filename}`, so PNGs placed in `web/` show up at `/static/icon-{size}.png` after a rebuild. A debug build reads `web/` from disk instead.

## Network and Auth

The server binds `0.0.0.0:<port>`. Any device on the same network can reach it; nothing exposes it to the internet. Getting to it from outside your LAN is up to you. [Tailscale](https://tailscale.com) and ZeroTier both work with no extra config.

The first `pour serve` generates a `mobile_token` and writes it to `~/.pour/secrets.toml`. Token comparisons are constant-time, and the query-parameter bootstrap is only accepted when no `Authorization` header is present. `secrets.toml` sits next to `config.toml`, so it moves with `POUR_CONFIG` or `POUR_HOME`. Setting `POUR_MOBILE_TOKEN` overrides the file. To rotate the token, delete `mobile_token` from `secrets.toml`. The next `pour serve` generates a new one and prints a new QR code. A token set through `POUR_MOBILE_TOKEN` is never replaced this way.

`post_write_shell` hooks don't run for phone captures unless the module sets `post_write_shell_on_serve = true`. See [[field-types#`post_write_shell`]].

## Hiding a Module from the Phone

```toml
[modules.secret]
mobile_visible = false
```

The PWA can't list or submit to a hidden module.

## Logs

`pour serve` writes structured, level-filtered logs to stderr. The default level is `info`. `POUR_LOG` changes it:

```bash
POUR_LOG=debug pour serve            # everything
POUR_LOG=pour=debug,tower_http=warn  # per target
```

At `info` pour logs server startup (bind address, transport, vault path), every `/api/` request and response (method, URI, status, latency), auth outcomes (`accepted_via_query`, `rejected`), and submit results (module, vault path, autocreate count). It never logs token values, request bodies, field values, or anything you typed.

## What the PWA Does

Module tiles, forms for every field type, submit, and history shipped in v0.3.0. The `toggle` and `counter` types added in v1.1.0 have no PWA widget yet and render as plain text inputs, which is why the sample `habit` module sets `mobile_visible = false`. Phase 2 (closed 2026-04-27) added the IndexedDB offline queue, a service-worker app-shell cache, the sub-form overlay for `create_template` fields, preset save/edit/delete/reorder, a 90-day history heatmap, bottom-tab navigation, and a paginated history list. The closeout report is `06 reports/v1.0.0-phase2-closeout.md`. TLS and mDNS (`pour.local`) are deferred; see [[pour-pwa-roadmap]].

The offline queue, its syncs and the update banner run in the PWA's service worker, and browsers run a service worker only on a page served over HTTPS or from `localhost`. `pour serve` speaks plain HTTP, so the `http://<lan-ip>` address it prints gives the phone no service worker and no queue. A submit the server can't take then shows an error, keeps the form filled in, and is sent again only when you tap Pour. An unreachable server shows "Submit failed — server unreachable.", and a 500, such as a `create` whose note already exists, shows "Engine write failed." Over HTTPS or on `localhost` the same submit is queued instead. The page says "Queued — will sync when online." and each sync retries it. Offline capture over the LAN is tracked in #69.
