# Media Cabinet — Roadmap to v1

v1 is a self-hosted library manager and streaming server for movies and TV, used through its own web UI. It tracks what you have and want, works with today's \*arrs, and plays your library in the browser.

The web UI is built early and grows with the backend: Phase 2 lays the foundation against seeded data, and every later phase ships the screens for what it adds. Backend phases follow the build order in the handoff README.

Tick items as they land. Open questions from the spec are listed in the phase that needs the answer.

## Current focus — the first test release

Set Dec 1, 2026. The server and web UI are close to v1; what's missing is polish, players that work away from the browser, and a way for people to try it. New server features wait until this is done. Items that already exist further down are linked, not repeated.

### Stage 1 — polish and players

UI first, then the players, so the players are ported once.

- [x] Top bar, like Plex's: running tasks, and room for a cast and remote button
- [ ] Casting: AirPlay in Safari; Chromecast with the default receiver and media tokens (a custom receiver needs a Cast developer registration)
- [ ] Remote control of another device's session: needs a command channel to the players, so a design (`docs/remote.md`) comes first. It uses a WebSocket, sharing code with plugins (`docs/plugins.md`)
- [ ] Player UI adjustments
- [ ] A pass over the other screens
- [ ] Hide unfinished features behind one feature flag (on in dev, off in builds) instead of showing them disabled; update the rule in `CLAUDE.md`. Hide the Requests and Flagged placeholders first
- [ ] A short wording guide in `CLAUDE.md` from real examples, then a pass over the UI text (`lib/wording.ts` and the screens), changelogs and docs to drop text that sounds machine-written
- [ ] Media states and schema cleanup, part A (`docs/media-states.md`): before the players are ported further, since it renames what they read
- [ ] Schema refactor (`docs/schema-refactor.md`): watch position per file, then one review queue for library files, folders and inbox files
- [ ] Players at parity with the web UI's Watch mode (Manage stays web-only): Android phone, then the TV app (`players/web`, packaged for Tizen and webOS). See Device players below
- [ ] Start Samsung and LG seller registration now; review is slow

### Stage 2 — test release

- [ ] Release prerequisites from Phase 9: published Docker image and binaries, install and \*arr setup docs, upgrade test
- [ ] Release the server, web UI and the Android, Tizen and webOS players (`docs/releasing.md`)
- [ ] Offer the source of the bundled jellyfin-ffmpeg build (GPL) next to the release
- [ ] Feedback without a GitHub account (`docs/feedback.md`): built in the web UI, the server and the website; to do: putting it online, Android and the TV apps
- [ ] Demo server: guest access, public domain and openly licensed content (Internet Archive films, Blender open movies with credit), transcoding limited, TMDB attribution. First the "Before the demo goes public" items in `docs/security.md`
- [ ] Website
- [ ] Google Play closed test: new personal accounts need 12 testers for 14 days before production, so start it early
- [ ] Samsung and LG: no invite-only beta like TestFlight; testers use TV mode (`/tv-mode/`) in the TV's browser, or developer mode (Samsung certificates are tied to each TV) until the stores accept the apps

### Before v1 — enough to switch from Plex or Jellyfin

Set Dec 26, 2026. Needed for v1, not for the test release. In this order:

- [ ] Use it as the main player at home for a few weeks, on a phone, a TV and in the browser, and fix what gets in the way
- [ ] Import watch history from Jellyfin and Plex; after the schema refactor, which changes how progress is stored
- [ ] Library access per user: which libraries each person sees. Checked in one shared place, and it covers search, home, people, playlists, activity, live events, artwork, subtitles and streams; a test tries every endpoint as a restricted user
- [x] Invite links: one account each, for a week; and links to choose a new password (`docs/invites.md`)
- [ ] Invite links with chosen libraries (needs library access)
- [ ] Limits on streams, for the server and per user (`docs/security.md`)
- [ ] Quality at home and away: a default for each per device, and a limit admins set for remote streams. First make telling them apart reliable: `X-Forwarded-For` can be forged behind proxies that append (`docs/security.md`), and Tailscale and public IPv6 addresses at home count as remote
- [ ] Skip intro and credits, from chapters named so; finding them by sound can wait
- [ ] Missing subtitles: search OpenSubtitles, or decide that Bazarr covers it
- [ ] Servers behind a forward auth proxy (Authelia, Authentik): document letting `/api` past the proxy's login, once unauthenticated endpoints have rate limits, and have the apps recognise a proxy's login page and say what's wrong. Later, see whether the proxies' own support for bearer tokens is enough, rather than inventing a standard

## Phase 0 — Foundations

- [x] Choose the stack (`docs/decisions.md`)
- [x] Scaffold the Cargo workspace, server, web app and Docker image
- [x] Enforce code style (rustfmt, oxfmt, oxlint, pre-commit hook)
- [x] Initial schema migration with constraint tests
- [x] Backup before migrating an existing database
- [x] Fixture library generator (`scripts/make-fixtures.sh`)
- [x] CI: format, lint, test and build on every push and pull request (`.github/workflows/ci.yml`)
- [x] Choose a licence: MIT

## Phase 1 — Scanning core

- [x] Discover: walk roots, skip junk, record files
- [x] File identity across renames, swaps and cross-device moves (inode, path, content hash)
- [x] Missing and restored files; unreachable, empty and unreadable roots change nothing
- [x] Probe: ffprobe streams into `media_stream` for new and changed files
- [x] Sidecars: associate subtitles, `.nfo` and artwork with their videos

## Phase 2 — Web UI foundation

Real API, seeded data. Seeing and testing the design early.

- [x] Dev seed command: the mockups' sample series, episodes, orderings, files and watch state
- [x] Read API for the UI: series list, series detail with episodes per ordering, home rails
- [x] Simple availability and next up in the read API (replaced by Phase 5's derived views)
- [x] Routing and data fetching conventions; API types generated from OpenAPI
- [x] App shell: sidebar, Media Cabinet branding, a Manage menu for admins with a tab per section, and a remembered Edit mode switch on media pages
- [x] Shared components: segmented controls, state badges, cards, rails, posters, progress bars
- [x] Series page: hero (Watch and Manage), ordering switch, wording per mode
- [x] Series page, Manage: counts per state, technical lines, monitor checkboxes, gaps
- [x] Home: hero, keep watching, coming this week, TV shows; needs attention is the Manage overview
- [x] Home has a section per library; series and movies live only under their library (`/library/:id/...`), no `/tv` or `/movies` pages
- [x] Responsive layout down to phone width; focus states

## Phase 3 — Library management

- [x] Library and root management API (create, edit, remove; write policy; import target)
- [x] Layout templates: parse and validate, and propose one from existing folders
- [x] Group: find each file's series folder from the template; grouping levels as hints
- [x] Scan orchestration: one scan per root at a time, scheduled scans, scan on demand
- [x] Filesystem watching (notify) to rescan changed paths quickly
- [x] Large-library test: scan time and memory for ~50k files (`docs/benchmarks.md`)
- [x] UI: Libraries and roots (write policy, coloured template, offline state, "where would a new file go")
- [x] UI: scan progress and results
- [x] Folder libraries: browse folders as they are, no metadata (`docs/folder-libraries.md`)

## Phase 4 — Metadata and matching

- [x] Provider client: TMDB (series, seasons, episodes, episode groups, movies)
- [x] Import a series: items for every episode, orderings (aired default, DVD, absolute), external IDs
- [x] Import a movie
- [x] Cross-reference secondary provider IDs where they map cleanly
- [x] Refresh: match by primary ID, reconcile by position, title and date, never duplicate
- [x] Refresh: new episodes, provider-deleted episodes flagged (`removed_upstream_at`), locked fields kept
- [x] Refresh scheduling: ended and cancelled series less often
- [x] Offline behaviour: cached metadata, refresh retries when providers are unreachable
- [x] Item tags from external sources (filler lists), set through `PUT /items/{id}/tags`
- [x] Identify series: explicit ID in path, `.nfo`, provider search with year hints
- [x] Folder → series proposals in the review queue when unsure
- [x] Filename parser (S/E, `1x01`, absolute, multi-episode, year, edition, part), test-first on a name corpus
- [x] Resolve parsed numbers against orderings (root or series setting, default, then others)
- [x] Sanity checks: runtime vs expected, episode title in the filename
- [x] Accept above threshold as `file_link`, otherwise `match_candidate`
- [x] Movies: editions, multi-part files, versions (4K and 1080p of one film)
- [x] Extras and junk: samples, trailers, featurettes ignored or linked as extras
- [x] Pinned links and user decisions survive every rescan
- [x] Review queue actions: accept, accept and pin, reject, pick another candidate, ignore file or folder
- [x] Decide: match confidence thresholds global, per root or per source
- [x] UI: Review queue (path segments by template token, fact tiles, candidates with confidence)
- [x] UI: Series Manage panels for metadata and orderings (edit details, lock fields, change match)
- [x] UI: Movies library and movie page
- [x] UI: real artwork (hero backdrop with scrim, posters, thumbnails)
- [x] UI: search

## Phase 5 — Derived state

- [x] Availability per item (available, missing, not acquired, upcoming, unknown); since split into presence and release (`docs/media-states.md`)
- [x] Monitor inheritance (series → episode) and quality profiles; since replaced by per-episode monitoring and a series mode (`docs/media-states.md`)
- [x] Wanted: monitored and not available, or below cutoff; `item.wanted` and `item.unwanted` events
- [x] Gaps within an ordering or playlist
- [x] Next airing, in the user's time zone
- [x] Custom status from external tools, with expiry and stale display
- [x] Decide: own quality profiles fully, or share with the \*arrs
- [x] Decide: can wanted follow a playlist (monitor only no-filler episodes)
- [x] UI: switch the Series and Home pages to the derived views
- [x] UI: Series Manage panel for monitoring (quality profile, wanted follows)
- [x] UI: Wanted and Calendar screens

## Phase 6 — Integration API and events

- [x] Item addressing: `item:<id>` and provider position (`tvdb:123`, ordering, S02E05)
- [x] `GET /wanted`, `GET /items/{ref}`, `GET /series/{ref}/gaps`, `GET /calendar`
- [x] `PUT /items/{ref}/acquisition/{source}`: tools report a state and message (`docs/media-states.md`)
- [x] `POST /series` (add by provider ID) and the movie equivalent
- [x] `GET /events` stream (SSE) from a cursor
- [x] Webhooks: subscribe, deliver with retries, resume from cursor, signed payloads
- [x] \*arr compatibility: `/wanted` in the custom import list format
- [x] \*arr compatibility: accept Connect webhooks and rescan affected paths
- [x] `POST /imports`: match, place by write policy, link
- [x] Placement: resolve `series_location` once; adaptive and managed policies; read-only roots never written
- [x] Managed roots: rename and move existing files to the template
- [x] Move a series between roots or folders (explicit action)
- [x] Fix a wrong provider ID in a series folder's name (read-only roots only when confirmed)
- [x] API keys for external tools
- [x] Decide: write `.nfo` or embedded tags back out (default or opt-in): not in v1; opt-in later
- [x] UI: Series Manage panel for location (move series)
- [x] UI: live updates from the event stream
- [x] UI: Settings for API keys and webhooks

## Phase 7 — Users and playback

- [x] Local users and login (no external account), admin role
- [x] Watch state: position, played, play count; mark watched or unwatched
- [x] Per-user ordering or playlist for each series; next up
- [x] Playlists: manual and smart (no filler)
- [x] Direct play over HTTP range requests
- [x] Client capability detection (codecs, HDR, containers) to choose direct play or transcode
- [x] Transcoding to HLS with ffmpeg, including HDR tone mapping
- [x] Version picker, audio and subtitle tracks (embedded and sidecar)
- [x] Subtitle offset, remembered per user and track, in the web, TV and Android players (`docs/playback-preferences.md`)
- [ ] After v1: subtitles normalised to WebVTT, and synced automatically from the sound
- [x] Hardware acceleration (VAAPI, NVENC, QSV) where available, with a self-test that falls back to software; now found on its own (see Transcoding qualities). NVENC verified on an RTX 2070; VAAPI and QSV not yet on real hardware
- [x] Decide: remote access via the user's reverse proxy or VPN, or an optional relay (decided: reverse proxy or VPN; see decisions)
- [x] UI: login and user management
- [x] UI: Player (version and track picker, direct play or transcode hint, resume)
- [x] UI: Player stats (download rate, bitrate, buffer, frames, stalls; ffmpeg speed and command from `GET /play/{id}`)
- [x] UI: playlists, mark watched

### Transcoding qualities

Design: `docs/transcoding.md`.

- [x] Quality presets in `decide()` and the player menus; `max_height` maps onto them
- [x] `hdr_formats` means "plays correctly" (shown or converted by the client): send HDR as it is to clients that tone map themselves
- [ ] Check each player with the HDR10 and HLG samples, and narrow its `hdr_formats` where it converts badly
- [x] Benchmark task: real-time multiple per source type and preset; presets the server can't sustain shown disabled; Manage → Transcoding
- [x] Hardware found by trying it (`CABINET_HWACCEL=auto`), and a stream that fails to start tried again with less on the GPU
- [x] Manage → Transcoding: pick the encoder, tone mapper and GPU decoding, tested before saving
- [ ] Decode and scale SDR video on the GPU too
- [x] Tone mapping and decoding on the GPU with libplacebo (Vulkan), with self-tests; `tonemapx` on the CPU where ffmpeg has it
- [ ] The image: `mesa-vulkan-drivers` (and VA drivers) for tone mapping on Intel and AMD GPUs
- [x] Audio: DTS and TrueHD played directly, conversion to 5.1 (E-AC-3 or AC-3), an audio quality choice, rate by preset, a Stereo option
- [ ] A stereo downmix with clearer dialogue
- [ ] Automatic quality by the client's measured bandwidth, lowering the audio before the video, also for direct play
- [ ] Try DTS and TrueHD copied into fMP4 on Android, with a receiver
- [ ] 10-bit HEVC output with HDR tags for clients that tone map but can't decode the source
- [ ] HEVC output to save bandwidth, picked from the client's codecs; presets with a bitrate factor per codec, speeds measured per codec
- [ ] AV1 output where the encoder makes it in hardware, for tight bandwidth

### Playback sessions

Design: `docs/playback-sessions.md`.

- [x] One session registry for direct play, remux and transcode (`NowPlaying` and the session half of `Transcoder` merged), with session routes for streams, HLS files, progress, stats and stop; every player changed in the same commit
- [x] Activity's Now playing and byte counts by session
- [x] `PUT /sessions/{id}/plan` with generations for quality, audio and version changes and seeks past what's converted
- [x] Sessions end after 2 minutes without requests or reports; ffmpeg lives as long as its session

### Full-length playlists

Design: `docs/streaming.md`.

- [x] Transcoded video: the server writes the whole playlist, keyframes forced at segment boundaries, segment requests wait, a seek far ahead restarts ffmpeg, and ffmpeg stops after a minute without requests
- [x] A main playlist with one variant and its attributes (`CODECS`, `RESOLUTION`, `BANDWIDTH`, `VIDEO-RANGE`), and `EXT-X-START` at the resume position in place of `offset_seconds`
- [x] `FRAME-RATE` in the main playlist: stored at scan time with the keyframe lists
- [x] Chapters: stored at scan time, shown in every player's controls, and listed for Apple through `EXT-X-SESSION-DATA`
- [x] Keyframe lists from MKV Cues and MP4 indexes at scan time, with a check for Cues that list every frame
- [x] Copied video: full-length playlists from the keyframe list, cut by the server (ffmpeg's cuts didn't match)
- [ ] Dolby Vision's own codec string (`dvh1…`) and `SUPPLEMENTAL-CODECS` for copied Dolby Vision
- [x] Open GOP: flag files at scan time, transcode for clients that can't start a segment on a CRA, no `independent_segments` for those copies
- [x] Trickplay (`docs/trickplay.md`): the task, the API and scrub previews in the players, with keyframes for files without an index from the same pass

## Phase 8 — Tasks and activity

Designs: `docs/tasks.md`, `docs/activity.md`.

- [x] Task runner extracted from the scan service; scans become the first task kind (`scan_run` → `task`)
- [x] Metadata refresh of a whole library on request, as a task (`metadata_refresh`, library scope)
- [ ] Metadata refresh as a scheduled task
- [x] Task outcomes and task-scoped logs (tracing span per task)
- [x] Heavy lane: one task at a time, waits while transcodes run
- [x] Thumbnails task
- [x] Index task: keyframes and open GOP read after the scan, with probe and index versions instead of migrations that probe again
- [x] Trickplay task
- [ ] Storage settings: artwork quality and generated thumbnails, each can be turned off (default: high quality, thumbnails on; `docs/metadata-storage.md`)
- [x] UI: Tasks tab in Manage and task inspector
- [x] Activity: table, per-viewer audience filter, library additions from the event outbox
- [x] Play sessions and watch activity; incognito setting
- [x] Activity for users, logins, configuration changes and task results (admins)
- [x] UI: Activity screen, Home feed, inspector Activity and Events tabs
- [x] Now playing on Activity (incognito only shown to admins), with how each stream is sent for admins; bandwidth and CPU graphs; a count on the Activity link

## Sign-in with other accounts

Design: `docs/sign-in.md`.

- [x] OIDC code flow with PKCE, written by hand; HTTPS issuers only
- [x] Any number of providers, from the UI or `CABINET_OIDC_*`; env providers read-only until taken over
- [x] New people pending until an admin lets them in, or let straight in; allowed groups and an admin group
- [x] "Is this you?" for a verified email that matches an account; linking and unlinking from Account
- [x] Users turned off instead of removed; Manage → Users tab with a waiting count
- [x] Checking and trying a provider's settings before saving
- [x] GitHub, Discord and other plain OAuth2 providers
- [x] A list of known providers with setup steps for each, Sign in with Apple included
- [ ] Library access from groups (needs library access per user, see Before v1)

## Library management rework

Design: `docs/library-management.md`.

- [x] Roots are writable or read-only; `read_only` in the API; no `force` override
- [x] "New items go to" on the library instead of "Make import target" on a root
- [x] Organise on any writable root, scoped to a library, root, series or movie, with a per-change preview, applied in batches
- [x] Import tool in the web UI: match, copy/hardlink/move (copy by default from outside the roots), rename or keep names
- [x] Inbox folder per library: skip unfinished files, wait for files to settle, probe before filing, needs-attention list
- [x] Inbox transfer setting (hard link, copy or move), and what each import did; files dealt with are remembered, also when renamed in the inbox
- [x] Inbox adds new series and movies the metadata provider is sure of (a library setting, on by default); what it can't place waits in the review queue
- [x] Import tool laid out like the review queue, sharing its "what is this file" panel: provider results, search, adding a series or movie, several episodes, replace or keep both
- [x] One file and folder picker for library folders, inboxes and the import tool: places (mounted volumes or disks, with free space), the full path as a breadcrumb, library folders and inboxes marked
Import sheet and picker dialog, in this order (design: `docs/library-management.md`, "The import tool" and "Picking folders and files"):

- [x] 1. The picker as a dialog, reusable wherever a server folder or file is chosen (adding a library folder, the inbox, the import tool)
- [x] 2. Import check returns groups: files grouped by the title their path says, one provider search per group, the group's destination folder, its episodes (from the provider for a new title, without adding it) and what needs a look; a new title is added when the import runs
- [x] 3. Import sheet in the web UI: a row per file under its group line, an episode dropdown (Type becomes one with step 5), select a whole group, filters (All, Needs a look, Ready), import the ready rows and keep the rest; replaces the Preview step
- [x] 4. Change show (or movie) for a group, Move to show for selected rows; episodes worked out again, except rows set by hand
- [x] 5. Subtitles, extras and movie parts as their own rows: found next to the videos, language and "forced" from the name, paired with their video
- [ ] Later: inbox files that need a person shown in the import sheet, in the review queue

## Device players

Samsung and LG TVs, Android, Android TV, iOS and Apple TV, for browsing and watching. Designs: `docs/clients.md`, `docs/design-language.md`.

### Pre-work

- [x] Decide: the apps follow v1 as 1.x; Android might be ready for 1.0, but 1.0 doesn't wait for it
- [x] Decide: Samsung and LG apps are packaged, not loaded from the server
- [x] Decide: one small Preact app for all Samsung and LG TVs, which is also the reference for Android TV and tvOS
- [x] Folders with READMEs: `players/` (with `players/web`, the shared TV app), `design/`, `web/src/core/`
- [x] Choose a licence with the App Store in mind: MIT, which the App Store allows
- [x] Device tokens: `Authorization: Bearer`, device names, a year from last use
- [x] Pairing: start and poll from the app, approve on the web at `/pair`, for passwords and every provider
- [x] UI: signed-in devices in Account, with sign out
- [x] Capabilities: HDR formats and audio channels; remuxing honours `audio_codecs`
- [x] Play reasons worded for any client, not just browsers
- [x] `GET /api/server-info`: name, version, minimum version of each app
- [x] Rule for API changes: additive, removals wait for a minimum version
- [ ] Generate Swift and Kotlin API clients from the OpenAPI spec (Kotlin models done: `scripts/generate-api-clients.mjs`)
- [ ] Git remote and macOS CI: build, sign, upload to TestFlight
- [ ] Spike on a rented Mac: AVPlayer plays direct, remuxed and transcoded streams with the cookie, on an iPhone and an Apple TV
- [ ] Spike: Media3 plays the same streams on an Android phone and TV
- [ ] Register as a seller with Samsung and LG, and find out which TVs a new app can reach; this sets the store floor
- [ ] Spike: an ES5 build with `@vitejs/plugin-legacy` plays a stream using Preact, the playback session and hls.js, on the oldest TV available (goal: Samsung 2017, LG 2016); sets how far back the app runs. The app for it is built (`players/web`, "About this TV" shows what the TV reports); running it on TVs remains
- [ ] Spike: a packaged app on a Samsung and an LG TV reaches a plain HTTP server and plays direct, remuxed and transcoded streams, with HDR on newer models; compare `<video>` and AVPlay on Samsung; note what `Origin` each sends, and narrow the CORS list to that
- [ ] Read Samsung's and LG's store requirements, including apps that need a person's own server
- [x] CORS on `/api` without credentials, for packaged TV apps
- [x] Media tokens: short-lived, read-only, media paths only
- [x] Fall back when playback fails: ask again without what failed, down to H.264 and AAC, and remember it per device
- [x] Design tokens: `design/tokens.json`, generated CSS, Swift and Kotlin (`docs/design-language.md`)

### Samsung and LG TVs

- [ ] Web: a configurable server address behind one base URL
- [x] `players/web` project: ES5 build, polyfills, fixed-value CSS, `@core` alias, a check that fails on CSS older TVs can't use, and lint and format in the pre-commit hook
- [ ] Web: `src/core/` with the API client, playback session, fallback, capabilities and wording; a lint rule keeps React and CSS out
- [x] Host the TV build at `/tv-mode/` on the server, for TV browsers with no install, linked from the web UI as TV mode
- [x] Spatial focus navigation and remote keys, and LG's Magic Remote pointer
- [ ] TV: connect to a server, pairing by code or QR code
- [x] TV: home, shows, movies, series and episode pages, search (episodes are rows on the series page), and a sidebar for the libraries
- [x] TV: player with versions, tracks, subtitles, resume, next episode
- [ ] `players/webos`: manifest, icons, platform adapter (capabilities, HDR, keys), packaging
- [ ] `players/tizen`: manifest, icons, platform adapter (capabilities, HDR, keys), packaging

### Android and Android TV

- [x] Project in `players/android`: API client, data layer, playback logic
- [ ] Connect to a server, including plain HTTP on a home network
- [ ] Sign in: password, pairing through the browser
- [x] Phone: home, shows, movies, series and episode pages, search
- [ ] Phone: player with custom controls, versions, tracks, subtitles, resume, next episode
- [x] Phone: a media session for headset, Bluetooth and Assistant controls, and picture in picture
- [ ] Recover from ended sessions and lost connections
- [ ] TV: pairing by code or QR code
- [ ] TV: the same screens with D-pad focus and scrubbing

### iOS and Apple TV

- [ ] Project in `players/apple`: API client, data layer, playback logic
- [ ] Connect to a server: home network, Tailscale, HTTPS
- [ ] Sign in: password, pairing through the browser
- [ ] iPhone and iPad: home, shows, movies, series and episode pages, search
- [ ] iPhone and iPad: player with custom controls, versions, tracks, subtitles drawn by the app, resume, next episode
- [ ] AirPlay, picture in picture, background audio
- [ ] Recover from ended sessions and lost connections
- [ ] Apple TV: pairing by code or QR code
- [ ] Apple TV: the same screens with focus and Siri Remote scrubbing

### Testing and stores

- [ ] Playback test on real devices: codecs, HDR, surround, subtitles, long pauses, lost connections
- [ ] Remote access test through a reverse proxy
- [x] Guest access, for a public demo and store review (`docs/guests.md`)
- [ ] Public demo server with openly licensed films, for store review
- [ ] App icons, screenshots and store listings (`docs/store/`): TV screenshots, Play, Samsung and LG graphics and the listing text made; phone screenshots, the player and Apple to come
- [ ] Google Play: closed test with 12 testers for 14 days, then production
- [ ] App Store: TestFlight beta, then review for iOS and tvOS
- [ ] Samsung and LG: seller registration, then store review

## Phase 9 — Release

- [ ] Keyboard navigation and accessibility pass across all screens
- [x] Episode inspector (every link, number in each ordering, event history)
- [x] Stream inspector: a file's probed streams and sidecars (`GET /files/{id}/probe`)
- [ ] Published Docker image and release binaries
- [x] Image tags `latest`, `YEAR` and `YEAR.N` moved on publish, and a `HEALTHCHECK` (`docs/updates.md`)
- [x] Update check against GitHub releases, `GET /api/updates`, Updates in Manage → General
- [x] Database backups named by migration, restored by an older version within an hour
- [x] Updater container (`media-cabinet updater`): replace with rollback, Update now, automatic updates in a window
- [ ] Signed images, checked by the updater
- [ ] Smaller image (static ffmpeg)
- [x] ffmpeg in the release archives and image: a pinned jellyfin-ffmpeg build (`scripts/fetch-ffmpeg.sh`)
- [ ] Our own ffmpeg builds (a fork of jellyfin-ffmpeg, or a standalone build repo) instead of jellyfin-ffmpeg's releases
- [ ] Upgrade test: migrate a large database from an older version, with backup
- [ ] Install, configuration and \*arr setup docs
- [ ] API reference from the OpenAPI spec

## Later stage — more metadata providers

TMDB is v1's only provider. These plug in behind the same `Provider` interface.

- [ ] TVDB client (season types as orderings; needs a subscriber or project key)
- [ ] AniDB client (its own episode numbering as an ordering)
- [ ] Choosing the primary provider per library or series

## Later stage — people and richer metadata

Design: `docs/people.md`.

- [x] People and credits from TMDB: cast, guest stars, key crew, creators
- [x] Networks, studios, tagline, age rating per region
- [x] Ratings: TMDB, and IMDb, Rotten Tomatoes and Metacritic from OMDb
- [x] UI: cast rails, crew and companies on media pages; a page per person
- [ ] Search people by name
- [ ] Choose artwork in Edit mode: pick a poster or backdrop from all of TMDB's images for a movie or series, kept across refreshes like a locked field (TMDB's top backdrop for many movies is the poster's key art laid out wide)

## Manage redesign, requests and flags

States, monitoring, requests and flags: `docs/media-states.md`.

- [x] Manage as its own mode: grouped sidebar, library pages with tabs, jobs as header buttons
- [x] Library layouts that folders inherit or override, part by part (`docs/library-management.md`)
- [x] Overview counts that link to their lists; Gaps and Files missing pages
- [x] Task history grouped by run; Schedules with Run now
- [x] UI placeholders with sample data for Requests, Flagged and what viewers see (`web/src/lib/reports.ts`)
- [x] Requests: make, vote and comment, approve or decline, approved ones in Wanted, webhook events (web)
- [ ] Requests: rules per server and user, bulk decisions; asking from the Android and TV apps
- [x] Flags: report from the player and title pages (web), resolve or dismiss, webhook events
- [ ] Flags: report from the Android and TV apps; fix actions that need rejected files (replace) or a file check
- [ ] Telling users when a request is available or a flag is resolved

## After v1

- Plugins: separate programs that connect to the server, starting with fetchers for wanted items (`docs/plugins.md`). Started early, Dec 30, 2026: all but `wanted.changed` is built
- Jellyfin-compatible API so existing apps work
- Optional AI matching (embeddings for fuzzy titles, a local LLM as tie-breaker)
- Other optional LLM uses, such as suggesting a folder's layout: ideas are collected in `docs/llm-uses.md`
- Light theme
- Music and books
- Localized titles, collections
- A "work" identity built from external IDs, shared by the copies of a title in different libraries: watch history synced across libraries, and a stable key for third-party integrations. Watch history stays on `item_id` until then.
