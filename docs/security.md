# Security: open issues

Dec 6, 2026 · Jonas

From a review before running the public demo with guest access (`docs/guests.md`). Fixed in that pass: an admin route that matched the own-change rule (`/api/items/{id}/status/progress`), unlimited subtitle extraction, full event payloads and absolute server paths for non-admins, missing security headers, and names that differed only in case. What's left is below, most urgent first. Tick or remove an item when it lands.

## Before the demo goes public

- [ ] **Any present file's subtitles can be read, linked or not.** `version_of_file` (`crates/core/src/playback.rs`) only checks `status = 'present'`, despite its comment. File IDs count up, so anyone signed in can read the subtitles of unmatched files, files in the review queue or inbox, ignored files and extras through `/api/files/{id}/subtitles/{n}`. Add `EXISTS (SELECT 1 FROM file_link WHERE file_id = f.id)` and `r.offline_since IS NULL`, as `versions()` has. (Streams now only come through a playback session, from an item's versions.)
- [ ] **No limit on streams.** Each `POST /api/items/{id}/play` starts a playback session, with an ffmpeg unless it's played directly (`crates/server/src/sessions.rs`). A device's new session ends its old one, but a user can hold one per signed-in device, and API keys any number. Polling the stream keeps them all alive. Needs a server-wide cap (503 when full) and one or two per user, starting a new one ending the oldest. Maybe no transcoding for guests on the demo.
- [ ] **One made-up segment request turns off pausing.** `file()` raises `requested` from any well-formed name before checking the segment exists, so `seg99999999.m4s` lets ffmpeg run to the end of the file, filling the data disk the database is on. Clamp to what's written plus one, use `saturating_add` (a huge number panics in debug builds while holding the sessions lock), and cap what a session may write.
- [ ] **No rate limits on unauthenticated endpoints.** Until there are some in the app, put them in the reverse proxy, per address:
  - `/api/auth/guest`, `/api/auth/device/guest`: 1,000 requests evict every real guest, and new guests get around any per-user limit.
  - `/api/auth/login`, `/api/auth/device`: each runs Argon2 (about 19 MB) with no cap on how many at once, so a flood can run the server out of memory, and every failure on a new name writes an activity entry. Guessing one account's password is limited in the app (`crates/core/src/guesses.rs`: 10 wrong in 15 minutes per name, then refused before Argon2), but not guessing across many names.
  - `/api/auth/pair`: its limits are global, so 30 requests a minute block pairing for everyone.

## Later

- [ ] ffmpeg's error text goes to non-admins and usually names the file's full path: subtitle conversion (409) and a stream that fails to start (503). Log it and say something generic to non-admins.
- [ ] When guests are full, refuse new ones (or evict only guests idle for hours) rather than the one seen least recently.
- [ ] Argon2 work behind a small semaphore, failing fast with 429. Merge repeated failed-login entries.
- [ ] `POST /api/auth/guest` and `/api/auth/logout` take no body, so another site's form can switch a visitor to a new guest or sign them out. Require `Content-Type: application/json`, or check `Sec-Fetch-Site`.
- [ ] `/api/auth/setup` checks and then updates outside a transaction, and opens again if no account has a password (an admin who only signs in with another account). Make it one conditional update, and keep it closed once any admin exists.
- [ ] Guests can trigger the transcoding benchmark (once per kind of source per run). Skip it for guests, or run it before the demo opens.
- [ ] `GET /api/people/{id}` asks TMDB on first view and retries failed lookups on every request, ahead of scans. A per-user limit, or background priority for non-admins.
- [ ] Event stream: each SSE connection polls SQLite every 500 ms, with no limit per user. Non-admins still get `activity.added` for admin-only entries, which says when they happen but not what they say.
- [ ] `Secure` on cookies depends on `X-Forwarded-Proto`; set it whenever `CABINET_PUBLIC_URL` is https. `X-Forwarded-For` takes the leftmost entry, which a client can set behind proxies that append.
- [ ] The request trace logs full URIs at debug level, with `?apikey=` and `?media_token=`. Log the path only.
- [ ] `?sign_in_error=` shows any text on the login page (as text, not HTML). Map codes to fixed messages.
- [ ] Pairing allows 10 wrong codes per user, and guests are free; count per address too.
- [ ] Incognito covers watches from when it's turned on; older ones stay visible for 90 days. Clear them when it's turned on, or say so.
- [ ] Containers run as root (`Dockerfile`, `Dockerfile.release`). Add a user and document `user:` for compose.
- [ ] Webhooks post to any address an admin enters, internal ones included, and follow redirects. Admin-only.
- [ ] No dependency audit yet: `cargo audit` and `pnpm audit` in CI.

## Running the demo

- Finish setup, or import settings, before the port is reachable: until an account has a password, anyone can claim the admin. `seed-demo` makes accounts without one.
- A long random admin password and a name that's hard to guess.
- Incognito on for the admin, then clear its watch history (`DELETE /api/activity/mine/watch`), or seed again.
- `CABINET_PUBLIC_URL` set; the proxy sends `X-Forwarded-Proto`, overwrites `X-Forwarded-For`, adds HSTS and leaves query strings out of its logs.
- No updater service and no Docker socket.
- `RUST_LOG` at info.
