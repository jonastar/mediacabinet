# Fixes from the December 2026 code review

What the review of 25 December 2026 found and what to do about it, in the order to do it. Tick items as they land, one commit per fix, with a test where practical and a changelog line when users will notice. Line numbers are from commit `c957879` and will drift.

Sizes are estimates without tests: **XS** up to 10 lines, **S** 10–50, **M** 50–200 or a design choice, **L** a refactor of 200 or more.

Findings are from reading the code unless marked *reproduced* or *not confirmed*.

## Step 1: Stop losing data (before the test release)

- [x] **S: Keep the resume position.** Three places to fix:
  - "Try again" after a failed first load sends 0 as the start, and the next progress report saves it. Leave the start out when nothing has loaded yet, so the server uses the saved position; keep a start the viewer asked for. `web/src/pages/PlayerPage.tsx:945`, `retry` in `web/src/core/session.ts:207`, `retry` in `PlaybackSession.kt:261`.
  - `onTimeUpdate` in `PlayerPage.tsx:540` sets the position to 0 while the stream is being changed. Ignore it when `readyState` is 0, as `session.ts` does.
- [x] **S: Clean up abandoned ffmpeg jobs** (*reproduced*). When a play request is dropped before the stream is ready, its ffmpeg job stays until the server restarts, and holds back heavy tasks and automatic updates. Add a guard in `attempt` (`crates/server/src/transcode.rs:763`) that stops the job unless it's handed over. Test: abort a start, then expect no jobs or folders.
- [x] **S: Finish imports and moves when the request is dropped** (*not confirmed*). Run the work in its own task in `crates/server/src/api/organize.rs`, so closing the tab can't stop it between the disk and the database.
- [x] **S: Safe copying between disks.** `copy_checked` (`crates/core/src/organize.rs:66`) writes straight to the final name. Copy to a temporary name the scanner ignores, flush to disk, then rename without overwriting. Delete the source of a move only after that. Clean up leftover temporary files.
- [x] **M: Safe "Replace"** (`import_file`, `crates/core/src/organize.rs:771` and `:846`). It deletes every file linked to the imported items. Needed:
  - [x] Keep files that also hold other episodes (replacing E01 deletes E01+E02)
  - [x] Keep other parts of the same movie (importing CD2 deletes CD1)
  - [x] Never delete from read-only folders (`docs/library-management.md`)
  - [x] List the old files' subtitles before copying, so new ones with the same name aren't deleted
  - [x] Delete after the database commit, not before
  - [x] List what's kept in the preview (`existing`)
  - [x] A test for each case

Decided: a replaced file that also holds other episodes is kept, and listed in `existing`. It's deleted once each of its episodes has been replaced, by the import that replaces the last one (`file_link.replaced`). Without `replace`, every file is kept and the newest import plays first (`file_link.preferred`).

## Step 2: Quick fixes

- [x] **XS: Limit sample counts from damaged MP4s**, which can use up memory. `crates/core/src/index/keyframes.rs:668`, `sample_ranges` in `crates/core/src/mp4.rs:201`.
- [x] **XS: Find a renamed ordering on refresh.** On a name clash `write_ordering` stores `name (source)` but looks up the plain name, so later refreshes fail. `crates/core/src/metadata/import.rs:749`.
- [x] **XS: Forget the added title in `reassign`**, or an import can go under the previous title after "Change show". `web/src/pages/libraries/ImportPage.tsx:331`.
- [x] **XS: Let an unreachable sign-in provider be turned off.** Test the issuer only if the provider is on or its address changed. `web/src/pages/manage/ProviderForm.tsx:392`.
- [x] **XS: Renew the browser cookie** (*reproduced*). It ends 30 days after sign-in, not after last use as `docs/decisions.md` says. Send it again from `/auth/status`, only to cookie sessions. `crates/server/src/api/accounts.rs:78`.
- [x] **XS: Ignore outdated move previews**, so the plan shown is the one that runs. `web/src/pages/series/LocationActions.tsx:34`.
- [x] **XS: Fix the web player's retry limit.** It resets whenever the position is past 5 seconds, so a resumed video that fails at one spot restarts forever. `web/src/pages/PlayerPage.tsx:545`.
- [x] **XS: Refuse to release from other branches** than `main` and `release/<app>/*`. `scripts/release.sh:56`.
- [x] **XS: Run all Rust tests in CI even if one fails** (`cargo test --no-fail-fast`).
- [x] **S: Send only "stopped" when leaving the player.** It already ends the session; the delete sent alongside can win and lose the last position. `leave` in `PlayerPage.tsx`, `destroy` in `session.ts:216`, `release` in `PlaybackSession.kt`.
- [x] **S: Sign out on "Change server" in the web TV app.** `players/web/src/App.tsx:184`; `signOut` in `players/web/src/api.ts:205` has no callers.
- [x] **S: Forget the Android token at once** on "Change server". It's kept until the sign-out request ends, so it could be sent to the new server. `endSession` in the phone's `AppModel.kt:105`; check the TV app's too.
- [x] **S: Block preview frames and subtitles of unlinked files.** Do it with the subtitle item in `docs/security.md`, and cover `file_trickplay` and sidecar subtitles. `crates/server/src/api/playback.rs:693`.
- [x] **S: Save an admin's change to a user all or nothing.** `update_user` in `crates/server/src/api/accounts.rs` saves the email before the rest is checked.

## Step 3: Needs more care

- [x] **M: Stop scans overwriting imports and moves made while they run** (*not confirmed*). Proposed: `apply` (`crates/core/src/scan/mod.rs:136`) rechecks rows that changed since the scan read them. A lock per folder would make imports wait for long scans.
- [x] **S: Lift the inbox limit.** Only the first 1,000 videos are seen, handled ones included. Skip handled files before the limit. `crates/core/src/imports.rs:523`, `crates/core/src/inbox.rs`.
- [x] **S: Android: save the address a server redirects to** (*not confirmed*), so sign-in works when HTTP redirects to HTTPS. `Api.kt:188`. Tested with a mock server; still to try against a real proxy.
- [x] **S: Android: don't start playback in the background** (*not confirmed*). `PlaybackSession.kt:410`. Builds; still to try on a phone and a TV.
- [x] **S: Fix the intermittent benchmark test.** `measures_each_preset_on_a_file_of_each_kind` failed in 2 of 9 runs under load with "ffmpeg reported no progress". ffmpeg could finish before its second progress report; the whole run is measured then. 12 of 12 runs under the same load pass since. `crates/core/tests/benchmark.rs:124`.
- [x] **S: Write session use to the database less often.** Every signed-in request writes, which may slow pages during a large scan (not measured). Every few minutes is enough. `session_user` in `crates/core/src/accounts.rs:543`.
- [x] **S: Don't let polling discard slow answers.** Skip a poll while the last one is still running. `web/src/lib/poll.ts`, `web/src/api/useApi.ts`.
- [x] **S: Reload after the event stream reconnects.** After an error response, `web/src/lib/live.ts:80` starts a new stream and misses the events in between.

## Step 4: One playback session

The web player, the TV web app and Android each have their own playback logic, and the session logic has no tests. Fits with player parity in the roadmap.

- [x] **M: Tests for `web/src/core/session.ts`**: start, retry, seek, stream change, leaving. Do this first.
- [x] **L: Move `PlayerPage.tsx` onto it.** Roughly 400–700 changed lines.
- [x] **M: The same cases as tests for Android's `PlaybackSession.kt`.**

## Check first

Reported in the review but not confirmed. Confirm, then size or drop.

- [x] Organise undoes names Import gives to movie parts and multi-episode files (`crates/core/src/organize.rs:1063`)
- [x] The "Up next" countdown keeps going after seeking back (`PlayerPage.tsx:346`, `:575`)
- [x] Some web actions fail without a message (`EpisodePage.tsx:122`, `SeriesPage.tsx:199`, `:226`, `:234`)
- [x] Seeking back while a new stream is requested jumps forward or leaves the spinner, in growing playlists (`PlaybackSession.kt:220`, `session.ts:178`)
- [x] The web TV app reuses a media token about to expire (`players/web/src/screens/Player.tsx:182`)
- [x] Release workflows don't wait for CI, and the server's runs no tests
- [x] The updater ignores a container's mounts, so one with `/data` only in an anonymous volume would restart empty (`crates/updater/src`)

## Not reviewed

`players/apple`, `matcher/parse`, `split.rs`, `monitor.rs`, most of `updates.rs` and `crates/core/src/playback.rs`, and many smaller web, phone and TV screens. Nothing was run on a phone or TV.
