---
tags:
  - guide
  - pwa
  - serve
date created: Friday, October 2nd 2026, 10:40:00 pm
date modified: Friday, December 11th 2026
---

# Guide: Capturing From Your Phone

`pour serve` is the second front door. It runs the same engine as the TUI behind a small [[ADR-005-PWA-Companion|PWA]], reachable from any browser on your LAN, and writes the same Markdown to the same vault. The vault never knows which door a capture came through.

## Starting the Server

From the TUI dashboard, press `s`. The dashboard suspends, the server starts in the same terminal on port 8421, and the QR code prints there. If the port is taken, the dashboard comes back with a warning instead. `Ctrl+C` stops the server and brings the dashboard back. One process, one terminal.

The server runs until you press `Ctrl+C`. If a phone request is still open 5 s after that, the server stops it, waits for it to finish stopping, and the dashboard shows `serve: a request was still open after the 5s drain limit, so it was stopped. A capture sent just before that may already be saved.` If that capture's write finished before the cut, the phone never got its reply. A page with a service worker queues the capture and sends it again when you tap Retry, reload the page or come back online, or on the browser's next background sync, which can be minutes away. A page without one shows "Submit failed — server unreachable." and sends nothing until you tap Pour again. The plain `http://` address `pour serve` prints gives you a page without one. [[#Offline Capture Over HTTPS]] covers the route that gives you one. Either way, a resend reaches a server that never saw its idempotency key, so it writes again. An `append` module, such as `me` or `todo`, gets a second entry in the same daily note. A `create` module whose path comes out the same, such as `coffee` with the same bean on the same day, is refused because a note already exists there, and that note is the capture you already saved. A page without a service worker shows the server's message naming the path. On a page with one, the queued capture leaves the queue, and a notice that stays until you tap it names the module and the path. A `create` module whose path differs on each write gets a second note. Stopping a request this way has four more costs:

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

On startup pour prints a QR code, then a box with the raw URL and the transport mode. Three more lines in the box say that address has no offline queue and link to this guide:

```
  This http:// address has no offline queue. The queue needs HTTPS.
  To set up HTTPS, see:
    https://pour.madigan.app/03-guides/guide-phone-capture.html
```

The link opens the top of this page. The HTTPS part is [[#Offline Capture Over HTTPS]]. The raw URL, and the QR code, carry your token as a query parameter for the first visit. The PWA strips it from the address bar, keeps it in the browser's local storage, and sends it as an `Authorization` header from then on.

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

## Offline Capture Over HTTPS

Browsers run the PWA's service worker, and with it the offline queue, only on a page served over HTTPS or from `localhost`. `pour serve` speaks plain HTTP, so its banner says the address it prints has no queue and links to this guide. To get the queue, put an HTTPS reverse proxy in front of `pour serve` and open the PWA through the proxy. Nothing in pour changes. Tailscale and Caddy both work.

### Tailscale

You need HTTPS certificates turned on for your tailnet, on the DNS page of the Tailscale admin console, which also needs MagicDNS on. The phone needs the Tailscale app, signed in to the same tailnet. On Linux, `tailscaled` runs as root, so the `tailscale serve` commands below need `sudo` unless your user is the operator. Run `sudo tailscale set --operator=$USER` once and they work without it. Tailscale's [CLI reference](https://tailscale.com/kb/1080/cli) says the operator can manage Serve port targets. Only serving a file, folder or Unix socket still needs root, and `pour serve` forwards a port.

```bash
pour serve                   # one terminal
tailscale serve --bg 8421    # another; proxies to 127.0.0.1:8421
tailscale serve status       # prints the https://<machine>.<tailnet>.ts.net address
```

`--bg` keeps the proxy running after the terminal closes. `tailscale serve --https=443 off` stops it. Only devices on your tailnet can reach the address.

### Caddy

You need a certificate the phone trusts, and there are two ways to get one.

- **A public domain.** Point a DNS name at this machine and Caddy gets a Let's Encrypt certificate by itself. The default ACME challenges need port 80 or 443 reachable from the internet. If that's not an option, Caddy's DNS challenge avoids it, at the cost of a plugin for your DNS provider.
- **Caddy's local CA.** With `tls internal`, Caddy signs the certificate with its own root, and you install that root on the phone as a trusted CA. The root is `pki/authorities/local/root.crt` under Caddy's data directory, `~/.local/share/caddy` when Caddy runs as your user. On iOS, install it as a profile, then turn on full trust under Settings > General > About > Certificate Trust Settings. On Android, install it as a CA certificate under Settings > Security; the menu names vary by phone.

```caddyfile
# public domain
pour.example.com {
	reverse_proxy 127.0.0.1:8421
}

# local CA
pour.home.arpa {
	tls internal
	reverse_proxy 127.0.0.1:8421
}
```

Either way the phone has to resolve the name to this machine, through public DNS for a public domain, or your router or another local resolver for a local name.

Tapping past a certificate warning doesn't count. Browsers refuse a service worker on a page with a certificate error, so the page behaves as it does on plain HTTP.

### Any proxy

Forward to `127.0.0.1:<port>` at the root of the host, `https://<host>/`, never under a path like `https://<host>/pour/`. The PWA registers `/sw.js` with scope `/`, and every API call it makes is root-relative, starting at `/api/v1/`. A path prefix breaks both. `pour serve` checks no `Host` or `Origin` header, so the proxy needs no header rewriting.

### The token on the HTTPS page

Local storage is per origin, so the token the LAN page stored isn't there on the HTTPS address, and the QR code encodes the LAN address. Open this once on the phone instead:

```
https://<host>/?token=<token>
```

`<token>` is `mobile_token` in `secrets.toml`, or `POUR_MOBILE_TOKEN` if you set it. The PWA keeps the token and strips it from the address bar, as on the LAN. If you added the LAN page to your home screen, add the HTTPS page as well. The old icon still opens the LAN address, which has no queue.

### Checking the queue

1. With `pour serve` running, open the HTTPS page and let it finish loading, so the service worker installs.
2. Stop `pour serve` with `Ctrl+C` and leave the proxy running. The proxy now answers with a 502, and the service worker queues a 5xx the same way it queues a dropped connection.
3. Submit a capture. The page should say "Queued — will sync when online." If it says "Submit failed — server unreachable.", the page has no service worker. Check that the address starts with `https://` and the browser showed no certificate warning.
4. Start `pour serve` again and tap Retry on the capture in the queue panel. Without Retry it goes out when you reload the page, when the phone comes back online, or on the browser's next background sync, which can be minutes away.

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

The offline queue, its syncs and the update banner run in the PWA's service worker, and browsers run a service worker only on a page served over HTTPS or from `localhost`. `pour serve` speaks plain HTTP, so the `http://<lan-ip>` address it prints gives the phone no service worker and no queue. A submit the server can't take then shows an error, keeps the form filled in, and is sent again only when you tap Pour. An unreachable server shows "Submit failed — server unreachable.", and a 500, such as an `append` whose daily note doesn't exist yet, shows "Engine write failed." Over HTTPS or on `localhost` the same submit is queued instead. The page says "Queued — will sync when online." The queue sends it again when you tap Retry, reload the page or come back online, and in Chrome the browser's background sync tries twice more on its own, the first time about 5 minutes after a failed try. A `create` whose path is already taken is different, because no retry can fix it. With or without a service worker, the page shows the server's message naming the path, such as "A note already exists at Coffee/20260425.md." or "A folder already exists at Coffee/20260425.md.", keeps the form filled in, and queues nothing. So does a filename that Windows reserves, such as `CON.md` or `nul.md`. The message names the path, and you change the value that names the file. A capture already in the queue that gets this answer stays there with `invalid_path` on its row, for you to edit or discard. To get the queue on your phone, reach the server over HTTPS, as [[#Offline Capture Over HTTPS]] describes.
