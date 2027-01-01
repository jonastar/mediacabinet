# Media states

Dec 14, 2026 · Jonas

How we describe where a movie or episode stands: whether we have it, whether it can exist yet, whether something is fetching it, whether we want it, and how requests and problem reports fit in. Status: design, not built. It replaces the single `availability` value and fills in Requests and Flagged, which are placeholders today (`web/src/lib/reports.ts`). It also carries a few schema cleanups found while reviewing (see "Schema cleanup"), and ends with the plan for building it all.

## The short version

Four independent things, only one of them a setting:

| Axis | Values | Kind |
| --- | --- | --- |
| **Presence**: do we have it? | `present`, `offline`, `absent` | derived from files |
| **Release**: can it exist yet? | `released`, `upcoming`, `unannounced` | derived from `airs_at` |
| **Acquisition**: is something fetching it? | a state reported by a tool, or none | reported, expires |
| **Intent**: do we want it, and how good? | monitoring and quality profile | stored |

**Wanted** is derived from all four, as it is today. **Requests** and **flags** aren't states of an item. They are records that change intent (a request) or point at a problem (a flag), and some of them end up as a wanted reason.

## Presence

Per episode and movie, from its linked files:

- `present`: at least one linked file is present. A rejected file (below) still counts: it plays until it's replaced.
- `offline`: it had a file, none is present, and at least one is `missing` (a disk or share that's gone, or a file deleted outside Cabinet).
- `absent`: no present or missing linked files.

This is today's `available` / `missing` / `not_acquired`, with names that don't clash with the file status `missing`. The Watch mode wording ("Ready", "File offline", "Not in library") stays.

`media_file.status` is unchanged: it's what the scanner saw on disk (`present`, `missing`, `removed`, `ignored`).

## Release

- `released`: `airs_at` is in the past.
- `upcoming`: `airs_at` is in the future.
- `unannounced`: no `airs_at`.

Today `upcoming` and `unknown` are values of availability, so an upcoming episode with a file (an early release) or a file with no air date had to pick one. With two axes it's both: `present` and `upcoming`. The badge picks the wording from the pair.

## Acquisition

Cabinet doesn't download or rip; other tools do, and report through the `acquisition` table (`PUT /items/{ref}/acquisition/{source}`), one row per item and tool. Each report has a fixed **state**, so the server can reason about it, not only show it:

- `queued`, `active` (downloading, ripping, recording), `importing`, `complete`, `failed`

An optional `message` is the tool's own words ("Ripping disc 2"), shown in place of the state's name, and `detail` holds things like progress. `group` ties together items a tool gets in one go, such as a season. Reports expire (an hour unless the tool says otherwise), so a crashed tool can't leave "downloading" forever; a stale report counts for nothing.

What uses the state: `queued`, `active` and `importing` are in progress. Wanted shows the state per row and can hide items in progress; Manage → Overview counts in progress and `failed`; Manage → Incoming lists every report (`GET /acquisitions`), whether the item is wanted or not; gaps don't count episodes in progress as missing. `complete` counts for neither.

Rows are cleared by an hourly job: `complete` ones a day after their last report, kept that long to see what a tool did, and any other a week after it went stale. Those of a group stay while the tool is working on any of it.

Cabinet's own inbox and import tool may report `importing` through the same table later.

## Intent

### Monitoring

Monitoring is stored per episode and movie, not inherited: `monitor` has a row for every episode, with `monitored` 0 or 1, and for movies that were ever monitored (no row is not monitored). What's monitored is a plain read of that table. Even the largest series is about a thousand rows.

- **Movie**: its own row, monitored or not, plus its quality profile.
- **Episode**: its own row, monitored or not. No quality profile; it uses its series'.
- **Series**: a **mode**, `none`, `all` or `future`, plus the quality profile. The mode is the rule for episodes that get a row later.

The mode is applied at two moments:

- **When the mode changes**, it rewrites the series' episodes once: `all` monitors every episode; `future` monitors episodes that haven't aired yet (or have no air date) and unmonitors the rest; `none` unmonitors every episode. This overwrites per-episode changes, which keeps it predictable.
- **When episodes are added** (adding the series, a metadata refresh), each new episode gets a row: monitored if the mode is `all` or `future`, not if it's `none`.

Changing a single episode only changes its row; the series keeps its mode. Season actions ("monitor season 3") are bulk writes of that season's episodes in an ordering, as today. Future is per series only; per-season rules would need seasons to be items (`decisions.md`), and we'll revisit that if it's missed.

### Quality

Unchanged: a profile with an optional resolution cutoff. A profile with a cutoff wants upgrades until a file reaches it; `Any` (no cutoff) never wants an upgrade. Monitored with `Any` is the "fixes only" setup: Cabinet asks for a file when there's none, or when the one we have is rejected, and never for a better one.

## Rejected files

A file someone has confirmed is broken (won't play, wrong audio, burned-in foreign subtitles). New columns on `media_file`:

- `rejected_at`, `rejected_reason`: set by an admin from Manage or when resolving a flag; cleared by un-rejecting.

They're kept apart from `status` because status is the scanner's view of the disk and gets overwritten by scans, and a rejected file can also go offline. A rejected file:

- still plays and still counts as `present`, so nobody loses an episode while waiting;
- makes its item wanted with reason `replace` if the item is monitored, and as long as the item has no present file that isn't rejected (the reject dialog offers to turn monitoring on);
- isn't deleted by Cabinet, except by an import with `replace` or when an admin deletes the file; otherwise it shows as "replaced" in Manage, next to a delete action.

This also covers "delete to allow re-fetching" from `work/todo/better_episode_management.md`: reject instead of deleting.

## Wanted

The `item_wanted` view keeps its shape. Reasons become:

| Reason | When |
| --- | --- |
| `absent` | monitored, released, no files |
| `offline` | monitored, its files are missing, whatever the date (having had a file, it's out) |
| `replace` | monitored, every present file is rejected |
| `upgrade` | monitored, present, best file below the profile's cutoff |

Absent items that aren't out yet are never wanted. The playlist filter (`wanted_playlist_id`) still applies. The \*arr lists (`/wanted/sonarr`, `/wanted/radarr`) list items, not reasons, so they didn't change.

## Requests

A request is someone asking for a movie or series, and an admin's decision. It's a record that drives monitoring, not a state of the item.

- **Where**: a request is for a library: the one it's asked from, or the one picked first on the Requests page. That decides what's searched. The admin can pick another when approving, for the title's kind or any folder library, and is told when the title is in a different one already. A folder library holds what's on disk, so approving into one adds and monitors nothing, and an admin marks the request as ready by hand (`ready_at`).
- **In someone's own words**: how a folder library's requests are made, as it has no provider to search.
- **What**: a movie or series, by provider ID; linked to the item once it's in a library (it may not be when asked).
- **Scope** (series): `all`, `future`, or a list of episodes. "Season 2" is turned into that season's episodes in the series' default ordering when it's approved.
- **People**: one request per title and scope. Everyone but guests sees every request, can vote for it while it's waiting (asking for the same thing is a vote) and can comment on it at any time. The most votes come first. Only admins see who asked; to others their comments say "Who asked".
- **State**: `pending`, `approved`, `declined` (with a reason). "Available" isn't stored: it's an approved request whose scope is all present.

Adding a title by hand approves the pending requests whose whole scope it monitors.

Requests and Manage → Requests show the same list (`web/src/pages/RequestList.tsx`), with an admin's controls in it for admins; so does a request's own page. Manage adds the rules.

Approving adds the item if needed and sets monitoring for the scope:

- movie: monitored;
- `all`: series mode all;
- `future`: series mode future, unless it's already all (switching would unmonitor episodes someone wanted);
- episodes: each episode set to monitored.

Each library has a default quality profile (`library.quality_profile_id`, 1080p unless changed) for titles that are approved or added by hand; the admin can pick another, or none, while doing so. It's copied to the title, so changing the default later doesn't touch titles already there. A title that's already monitored keeps its own profile, even if that's none; one a scan found and nobody has monitored gets the default.

A title without any files, approved or added by hand, is in its library for everyone, with a grey poster (an offline file still counts as having one). On Home, a library's row starts with what was added last: a show moves to the front when an episode gets its first file, a movie when it gets its own. Other versions of something that was there don't count, and titles without files are last.

So approved requests appear in Wanted through normal monitoring, with no separate path. The request remembers what it asked for, so My requests and the notification ("Season 2 is ready") can work it out from presence.

Unmonitoring later doesn't touch the request. Whether the requester sees that is an open question.

## Flags

A flag is someone reporting a problem with a title, usually while watching. It records the item, and the file being played when there was one, plus reason, note, app, position, who and when. One flagged entry per item collects all its reports, as the placeholder shows.

The reason decides where it leads:

| Reason | Fix actions |
| --- | --- |
| `wont_play`, `audio_subs` | reject the file (→ wanted `replace`), re-probe, try another version if there is one |
| `wrong_match` | open the item's files in the review queue to relink |
| `wrong_details` | refresh metadata, edit and lock fields, choose artwork |
| `other` | any of the above |

Reports are kept in `flag_report`; `flag` holds one open flag per item, so reports join it until it's closed, and a report after that opens a new one. Anyone who can see the item sees its open flag as a notice (reasons and how many reports, not who or their notes); admins see everything in Manage → Flagged. From the player the report also records the file and the position; the app comes from the device's name or the browser.

States: `open`, `resolved`, `dismissed`. A flag resolved by rejecting a file stays "waiting for a replacement" until a present, non-rejected file is linked, and only then tells the reporters. Flags don't add a state to the item; they feed wanted, matching or metadata.

## Schema cleanup

A review of the whole schema (Dec 14, 2026) found more places where a simpler model fits. They're built alongside the state changes (see Plan).

1. **Monitoring per item**, as above. Episode rows lose `quality_profile_id`.
2. **Quality profiles get a column.** `quality_profile.rules` (JSON with one key) becomes `cutoff_height INTEGER`, null for no cutoff. `item_wanted` stops decoding `'1080p'` strings with a `CASE`.
3. **Roots: read-only and where new items go.** `library_root.write_policy` and `is_import_target` become `read_only` (boolean) and `library.new_items_root_id`. That drops the CHECK and the one-import-target index. `library-management.md` kept the old columns to keep the API additive; nothing is published yet, so that isn't needed. An API import that doesn't say how to name files renames to the layout.
4. **Layouts: null means inherit.** `library_root.layout_template`, `inherit_top` and `inherit_file` become `layout_top` and `layout_file`, each null when the root uses the library's part. Today a root stores a template that's ignored while its inherit flag is set. A read-only root always stores both parts (it never inherits). `library.layout_template` stays one string: it's always set in full, and splitting it bought nothing.
5. **Users have one role.** `app_user.is_admin` and `is_guest` become `role` (`admin`, `user`, `guest`); today nothing stops a user being both admin and guest.
6. **Small cleanups.** `auth_setting` (a second single-row settings table) merges into `server_setting`; `ignored_folder` becomes `STRICT` like every other table.

Kept as they are, on purpose:

- The `library_id` and `kind` columns repeated on `file_link`, `external_id`, `series_location`, `match_candidate` and `media_file`, with their composite keys. They let the database guarantee that a file only links to items in its own library, and that a parent is a series. Checking that in code would be shorter and easier to break.
- `ignored` as a file status. It describes the file rather than the disk, but scans already leave ignored rows alone (they're never marked missing; `scan/plan.rs`), and an ignored file is never linked or played, so a column would add nothing.
- `wanted_snapshot`: stored derived state, but only to tell what changed for events.
- `acquisition` (was `item_status`) with expiry, `series` as an extension of `item`, `link_rejection`.

## What changes

- **Migrations** (one per step of the plan, converting existing databases, not resetting them): `monitor.mode` (series rows); a row for every episode, filled from today's inherited value, and episode rows' `quality_profile_id` cleared; `media_file.rejected_at`, `rejected_reason`; `acquisition` with a state; the cleanups above; new tables for requests (and the people on them) and flags (and their reports). `item_state` and `item_wanted` are recreated with `presence` and `release` in place of `availability`.
- **Docs**: `decisions.md` (resolved monitoring stops being a view; done in A2) and `library-management.md` (Changing over).
- **Rust**: `catalog::rules::Availability` splits into `Presence` and `Release`; gaps use presence and release. Metadata refresh and adding a series write monitor rows for new episodes; the series monitoring endpoint applies the mode.
- **API** (breaking, allowed before the stable release): `availability` is replaced by `presence` and `release` on episodes, movies and wanted rows; wanted reasons are renamed and gain `replace`; the series monitoring endpoint takes a mode. Web, Android (`Wording.kt`, models through `pnpm api:types`) and the TV app change in the same commit.
- **API, cleanup**: roots take `read_only` and libraries `new_items_root_id` (`write_policy`, `is_import_target` and `force` go); layouts are two nullable parts; users have `role`; quality profiles have `cutoff`. Matcher, scan, organise, import and auth code follow the new columns.
- **Auth**: making a request and reporting a flag are a user's own changes (`is_own_change`); deciding requests and handling flags are admin-only.
- **Events**: `request.created`, `request.decided`, `flag.created` (a new flag), `flag.reported` (a report joining an open one), `flag.resolved`, `flag.dismissed`, for webhooks and notifications.

## Not decided yet

- Should a requester see that the request's title was unmonitored or removed later?
- Request rules per server and user (auto-approve, limits): a separate design when requests are built.
- A season asked for while it's airing: only the episodes known when it's approved are monitored, so ones the provider adds later aren't. A mode per season, or the request itself, would have to cover them.
- How do people learn about an answer to their request? Comments show live on an open page, but nothing says there's a new one (B4).
- When is a request for a whole series "available"? The prototype counts released episodes only, so it can go back to approved when a new one airs. New episodes only (`future`) never is.
- Can someone other than an admin reject a file directly, or only through a flag?
- Should the inbox and import tool report their own `importing` state, or is the task list enough?

## Plan

Two parts. Part A changes what already exists: the schema, the state names and the API. It goes before the test release, because once testers have databases and apps, every breaking change needs raised minimum versions (`releasing.md`), and the players are being brought to parity now, so they should be ported to the new names once. Part B adds requests and flags. Those are new features, so they wait until after the test release, as the roadmap says.

Each step is one commit with its own migration, and changes the server, web, `pnpm api:types` (Android models) and the players together, so every commit leaves everything working. Several small migrations are easier to review and to bisect than one large one, and breaking the API more than once costs nothing before the release.

Every step:

- Tests first for the behaviour it changes, in `crates/core/tests` (and `pnpm test` where the web changes).
- Runs the migration on a copy of a real database (`data/cabinet.db`) and checks that counts, wanted and monitored items come out the same where they should.
- `cargo test`, `cargo clippy --all-targets`, `pnpm lint`, `pnpm test`, `./gradlew :core:testDebugUnitTest`; a look in the UI with the test server or demo data.
- Updates the docs it makes wrong, and a changelog line if anyone would notice.

### Part A: before the test release

Ordered so the small, contained steps go first and the ones that touch every app go together in the middle.

- [x] **A1. Quality profile cutoff column.** `cutoff_height`; `item_wanted` drops the `CASE` (migration 0038). The API only shows profile names, so nothing else changed.
- [x] **A2. Monitoring per item.** Migration 0039: `monitor.mode` on series rows, a row for every episode with its inherited value, episode profiles dropped; metadata import gives new episodes a row from the mode (`wanted::monitor_new_episodes`); the mode endpoint sets every episode when it changes; the series Manage panel has a Monitor choice.
- [x] **A3. Presence and release.** Migration 0040: `item_state` and `item_wanted` with `presence` and `release`; wanted reasons `absent`, `offline`, `upgrade`; series counts `present`, `offline`, `absent`, `upcoming`, `unannounced`. The release enum is `ReleaseState` in the API (`Release` was taken by app updates), and a movie's release date became `released_at`. Web (`stateOf` in `wording.ts`) and Android follow; the TV app reads none of it.
- [x] **A4. Roots, layouts and new items.** `read_only`, `library.new_items_root_id`, `layout_top` and `layout_file`; scan, organise, import, inbox and layout code; Manage library pages. The largest server change (about 25 files); updates `library-management.md`.
- [x] **A5. Users and settings.** Migration 0042: `app_user.role` (a user who was both admin and guest became a guest); `auth_setting` merged into `server_setting`; `ignored_folder` made `STRICT`, and a test checks every table is. The users API takes `role`; activity entries already recorded keep `is_admin` in their details, so new ones do too. The players read nothing of it.
- [x] **A6. Acquisition.** Migrations 0043 and 0044: `item_status` became `acquisition`, with a required `state` (`queued`, `active`, `importing`, `complete`, `failed`) and an optional `message` in place of the free-text status; the endpoint is `/items/{ref}/acquisition/{source}` and the event `acquisition.changed`. Wanted colours failed rows, counts and can hide items in progress (`in_progress` filter); Overview counts failed; gaps skip episodes in progress; an hourly job clears old rows. No tool reported yet, so the API changed without keeping the old one.

### Part B: after the test release

- [ ] **B1. Rejected files.** `rejected_at`, `rejected_reason`; reject and un-reject in Manage; wanted reason `replace`; "replaced" files listed for deletion. Useful alone (`work/todo/better_episode_management.md`), and flags need it.
- [ ] **B2. Flags.** Tables, reporting from the player and title pages (web and players), Manage → Flagged with the fix actions per reason, events. Built ahead of B1 (migration 0045): reporting from the web, the notice on movies and episodes, Manage → Flagged with resolve and dismiss, the events, and the fixes that exist (Edit mode, refresh). Left: reporting from the Android and TV apps; "Replace file" (needs B1) and "Check the file"; "waiting for a replacement"; telling reporters (B4).
- [ ] **B3. Requests.** Migrations 0050 and 0051: making requests, votes, comments, plain text requests, approving into monitoring, Manage → Requests, the Requests page and events; adding titles by hand. Left: request rules per server and user (their own short design first), bulk decisions, `request.available`, and asking from the Android and TV apps.
- [ ] **B4. Telling people.** When a request is available or a flag resolved; depends on how notifications are delivered, which isn't designed yet.

