# Changelog

Changes to the server and web UI that matter to people running Media Cabinet or
using its API: features, fixes, changed behaviour, migrations and anything to do
when upgrading. Newest first. The player apps have their own, in `players/*/`.
How versions and releases work is in `docs/releasing.md`.

Keep entries brief: one line each, saying what changed for the user, not how.
Details belong in the commit, docs or API reference.

## 2026.4.0 (unreleased)

- Security: fixed a way to crash the server without signing in. Update if others can reach yours.
- Fixed: a damaged video that claims to be thousands of years long could crash the server while making preview frames or playing.
- Fixed: importing a symlink put the link in the library, where scans don't see it, and replacing could lose the movie or episode. The video it points to is imported now; moving removes only the link.
- API: `POST /api/imports` refuses files that are already in a library folder, as `POST /api/imports/file` does, and links to anything but a video.
- What you watched shows up in Activity as soon as you close the player, instead of 10 minutes later.
- Moving subtitles earlier or later is remembered for that file, per user and on every device. It also works for picture subtitles, goes in steps of 0.1 or 1 second, and has shortcuts: G and H, with Shift for a second.
- Fixed: moving one subtitle track moved the others in the file too, and lines could be missing when a stream started partway in.
- API: `PUT /api/me/subtitle-delay`, and `delay_ms` on a plan's subtitles. Subtitles are now timed as the file: their `offset` parameter is gone, so apps take off the plan's `offset_seconds` themselves.
- Account no longer has an empty My requests section; your requests are in the menu under your name.
- What you sign in with is called Username everywhere, instead of Name.
- The audio and subtitles you pick are remembered for the library, or only for the show or movie with the checkbox in the player's menus, and follow you between devices.
- API: `PUT /api/sessions/{id}/tracks`. When asking for a plan, leaving out `audio_stream` or `subtitle` now gives what was last picked, and `subtitle: "off"` gives none.
- Web player: the quality you pick is remembered in this browser, as the most to send for the next videos.
- With several files, a lower quality plays the file that fits it instead of converting the best one.
- API: `quality_limit` when asking for a plan.
- Invite people with a link that works once, from Manage → Users: they choose a password or use one of your sign-in providers, and don't wait for approval. You can add a message for them to the invite.
- Admins can make a link for someone to choose a new password themselves, under ⋯ in Manage → Users.
- API: `/api/invites`, `POST /api/users/{id}/password-link`, `POST /api/auth/link`, `POST /api/auth/link/accept` and `POST /api/auth/oidc/{key}/invite`.
- Adding a folder shows how many shows, seasons or movies it found, and explains matching and naming separately.
- Libraries can be put in any order, for everyone, with the button beside Libraries in Manage's sidebar; new ones go last.
- API: `PUT /api/libraries/order`, and `/api/libraries` and the home page list libraries in that order instead of by name.
- Manage's overview has smaller tiles, and shows how much is in the libraries: titles, total runtime and size, and how much was watched in the last 30 days.
- API: `GET /api/libraries/stats` and `GET /api/activity/stats`, for admins.
- Fixed: a movie with more than ten minutes left after 90% could be logged as watched twice.
- Web player: resuming shows right away in what's playing now, as pausing did.
- Activity includes anything played for 30 seconds or more, instead of five minutes.
- First-run setup: libraries collapse, adding another library is easier to spot, and the Next button says where it goes.
- Send feedback to the developers from the menu under your name, and follow it in My feedback: replies, and whether it's planned, in progress or fixed. Admins can turn it off in Manage → General.
- API: `/api/me/feedback`, the event `feedback.changed`, and `feedback` in `/api/server-info` and `/api/server-settings`.
- Making preview frames and thumbnails pauses between files for more important tasks, and tasks started by hand go first.
- Fixed: starting a task by hand while an automatic one was queued didn't try failed files again.
- Ask for movies and shows that aren't on the server, from a library, Search or Requests; admins approve or decline right there or in Manage, and approved ones go to Wanted.
- Everyone but guests sees all requests in Requests, and can vote and comment on them; only admins see who asked. Adding a title by hand approves the requests it covers. A request is for one library; for folder libraries you describe what you want.
- Titles without any files yet are grey in the library.
- Admins can add a show or movie to a library by hand, before it has files, with the button at the top of the library.
- "Add and search" adds a title and searches your plugins for it right away; it goes in Wanted once you've picked something or closed the search.
- Adding a title that isn't out yet says it goes in Wanted when it is.
- Find is on movies without a file for admins, also outside Edit mode.
- API: `released_at` on titles from `GET /api/me/requests/titles`.
- Libraries have a default quality profile for titles that are requested or added by hand, under New items & inbox in the library's settings: 1080p unless you change it. Titles you already have keep theirs.
- API: `quality_profile_id` on `/api/libraries`. When adding a title or approving a request, leaving it out now uses the library's default for a new title, and null means none.
- API: `/api/me/requests`, `/api/requests`, and the events `request.created`, `request.voted`, `request.commented`, `request.withdrawn` and `request.decided`.
- Refreshing a library's metadata by hand and importing from the inbox no longer wait behind scans and scheduled refreshes.
- Fixed: password managers' pop-ups had a large white box around them. The sign-in and change password forms also work better with password managers.
- Movies and folder library videos you've started are in Up next on the home page, along with series.
- Home has a Recently added row for each library, in place of one for all of them and rows by title. A show moves to the front when it gets a new episode; a new version of something you have doesn't count.
- API: `added_at` on series and movies, and the libraries in `/api/home` are sorted by it.
- API: `keep_watching` and `hero` in `/api/home` include movies: `item_id`, `title`, `runtime_seconds` and `artwork` are for either, `series_id` and `episode` are null for a movie, and `series_title` is gone.
- Fixed: a folder whose name has an ID the metadata provider has since removed is identified by its other IDs, or goes to review with what a title search finds; if nothing is found, the scan says which folder it is.
- Layouts can put the TMDB, TVDB or IMDb ID in folder names, as `[tmdbid-{tmdb}]`, `[tvdbid-{tvdb}]` and `[imdbid-{imdb}]`, or `{tmdb-{tmdb}}`.
- The layout preview shows where your files are now, with their folders, instead of only their names.
- API: the examples from `POST /api/templates/check` have `current`, the file's path now.
- Adding a folder detects TMDB, TVDB and IMDb IDs in its folder names, and suggests a layout that has them.
- Organise renames series folders to match the layout, with everything in them. IDs already in a name stay when the layout has none.
- API: `folder` on groups from `POST /api/organize/preview`, `folders` in `POST /api/organize/apply` and on the plan from `POST /api/items/{id}/organize`.
- Fixed: a layout with `{letter}` couldn't make the folder of a new series.
- Fixed: replacing a file that holds two episodes with one file for each left the old file behind.
- Plugins: programs you run yourself that get wanted episodes and movies, added in Manage → Integrations. An example that imports from a folder is in `examples/watched-folder/`.
- Find on Wanted, and on episodes and movies in Edit mode, searches your plugins and gets the result you pick.
- Find shows the audio and subtitle languages of a result, when the plugin says.
- Find shows season packs and whole series, and asks whether to get only the missing episodes or all of them.
- Getting something you already have asks whether to keep both files or delete the old one. When both are kept, the newest import plays first.
- Episodes with several files have a list to choose from on their page, as movies do. Edit mode can set which one plays first, and delete a file from the disk.
- Fixed: a second version of an episode or movie couldn't be imported when the layout gave it the same name. It now gets its resolution or a number added.
- Fixed: subtitles that came with an imported file weren't listed until the next scan.
- Fixed: moving or replacing a file could take the subtitles of another version whose name starts the same.
- Find missing episodes, on a series and each of its seasons in Edit mode, looks for all of them at once.
- Incoming in Manage lists what plugins and other tools say they're getting, what failed, and what's done in the last day. A pack is one row.
- An item a tool is getting says "In progress" instead of "Downloading", unless the tool sends its own words.
- API: `/api/acquisitions`, `/api/plugins`, `/api/plugin/connect`, `/api/items/{id}/fetchers/{plugin}/search`, `/pick`, `/cancel` and `/retry`, `/api/series/{id}/fetchers/{plugin}/search` and `/pick`, `/api/fetchers/{plugin}/cancel` and `/retry`, `source_name` on acquisitions a plugin reported, and `group` for items a tool gets together.
- API: `DELETE /api/files/{id}`, `PUT /api/files/{id}/links/{item}/preferred`, and `preferred` on an item's files.
- A movie a tool is getting says so on its page, with the progress, and movie and episode pages update as it goes. In Edit mode, episodes show it in place of "absent".
- API: `acquisitions` on `GET /api/movies/{id}`.
- When getting something fails, admins can read all of the reason, on its page and in Incoming, Wanted and Find.
- Retry on what failed, or on all that failed of a pack, for plugins that can go on from there.
- API: the `message` of a failed acquisition is only for admins.
- Fixed: when a file can't be imported, moved or deleted because of permissions, a full disk or a read-only disk, the error says so and names the folder, instead of "internal error".
- Integrations in Manage has tabs for apps and plugins, API keys and webhooks, with setup in side panels, and a dot on Webhooks when one is failing.

## 2026.3.2 (2026-12-27)

- The first published 2026.3 release: 2026.3.0 and 2026.3.1 were tagged but never published, and everything listed under 2026.3.0 in [the changelog](https://github.com/jonastar/mediacabinet/blob/main/CHANGELOG.md) is new since 2026.2.0.

## 2026.3.1 (2026-12-26)

- Never published; the same as 2026.3.0.

## 2026.3.0 (2026-12-26)

- Fixed: DTS and TrueHD play as they are on devices that support them, instead of always being converted to stereo.
- Surround sound that has to be converted stays 5.1 where the player takes Dolby Digital or Dolby Digital+, instead of becoming stereo.
- The audio menu has an audio quality: the original, 5.1 or stereo, for a slow connection.
- Picking 720p or 480p also makes the sound stereo, and lossless sound is only kept at Original.
- API: `audio_quality` when asking to play, and `audio_quality` and `audio_qualities` on the play response.
- Fixed: seeking back stops the Up next countdown, and seeking while the quality changes goes where you asked.
- Fixed: on a slow connection, pages that refresh by themselves keep updating, and they catch up after the server was unreachable.
- Fixed: the transcoding benchmark no longer fails on videos that convert in under half a second.
- Fixed: an inbox with more than 1,000 videos already dealt with still imports new ones.
- Fixed: a file imported, moved or renamed while a scan runs is no longer put back as the scan first saw it.
- Fixed: importing after Change show can't use the previous show, a sign-in provider that can't be reached can be turned off, and a move preview always matches what's applied.
- Fixed: browsers stay signed in for 30 days after the last visit, not after signing in, and a refused change to a user no longer saves half of it.
- Subtitles and preview frames can only be read for files that belong to a movie or episode.
- Fixed: refreshing a series no longer fails when two of its orderings have the same name.
- Fixed: a damaged MP4 can't make the server run out of memory.
- Fixed: closing the player always saves where you were, and a video that keeps breaking at the same spot stops with an error instead of restarting forever.
- Fixed: Try again in the player, after a video that couldn't start, no longer loses your place, and neither does changing quality at the wrong moment.
- Imports and moves finish when the browser tab is closed halfway.
- Fixed: leaving a video while it's still starting no longer leaves its conversion behind, which held back updates and heavy tasks until a restart.
- Fixed: replacing a file on import no longer deletes files that also hold other episodes, a movie's other parts, anything in a read-only folder, or the subtitles just imported.
- Fixed: a crash or power cut while importing or moving a file between disks no longer leaves half a video, or loses the original.
- The player's audio button says Stereo when surround sound is converted to stereo, not the track's own 5.1.
- Fixed: a file whose sound is converted for the player no longer fails to start from the beginning on Android.
- Account has playback settings for this device: every format, with what this browser plays; turn off a codec, MKV or an HDR format that plays badly here so the server converts it, try again one that didn't play, or convert surround sound to stereo.
- TV mode has a sidebar with search, Home and each library, a page for each library and each movie, and marks episodes and movies watched.
- API: operation IDs in the OpenAPI document are unique: `list_activity`, `list_flags`, `list_playlists`, `list_tasks`, `list_wanted` and `search_metadata` were each `list` or `search`, which made generated clients mix them up.
- Home has a section for each library, in the sidebar's order, instead of one for all movies and one for all shows (in TV mode too); the `/tv` and `/movies` pages are gone, and every series and movie page is under its library.
- API: `GET /home` returns `libraries`, each with its `series` or `movies`, in place of `shows` and `movies`; `library_id` is always set on series and movies, and is also on up next, coming up, search episodes, the calendar, wanted items, the player's context and now playing.
- One folder picker, a dialog, for library folders, inboxes and the import tool: the full path, which can be typed in, places to start from (the volumes mounted into a container, or the disks, with free space), library folders and inboxes marked; the import tool can take a single video.
- The import tool is a sheet: choosing a folder checks it straight away and lists every file under its series or movie, with the folder it goes to, its episode (a dropdown), and what needs a look; filter by what needs a look or is ready, and import the ready files while the rest stay. A new series or movie is added when the import runs.
- In the import sheet, choose another series or movie for a group (Change show…), or select files and move them to one (Move to show…); their episodes are worked out again, except those chosen by hand.
- The import sheet lists subtitles under their video (also from `Subs` folders), with their language and "forced", to bring along or leave; samples and other extras are shown but left out; a movie split over files is imported part by part.
- API: `POST /imports/list` also returns `groups`: the files by series or movie (`library`, `new`, `unsure` or `unknown`), each with its destination folder, its episodes to choose from and per file the episodes and what needs a look (from the metadata provider for a title that isn't added yet); nothing is added to the library.
- API: `POST /imports/list` lists extras (`extra`), a movie's `part`, `subtitles` with the video each belongs to, and subtitle `languages`; `POST /imports/file` takes `subtitles` (named by language) and `part`.
- API: `POST /imports/plan` plans files as a series or movie chosen by `item_id` or `provider_id`, like a group from `/imports/list`.
- API: `GET /folders` lists `entries` (folders, and videos with `videos=true`) with `crumbs`, marks and `within`; `GET /folders/places` replaces `/folders/mounts`; `POST /imports/list` takes a video as well as a folder.
- A library's inbox can hard link (the default), copy or move files, and lists what it imported and how; it adds series and movies that aren't in the library yet when the metadata provider is sure of them (a setting), and what it can't place waits in the review queue instead of on the library's page.
- The import tool is laid out like the review queue: select a video to see what it is, look it up at the metadata provider and add the series or movie, choose several episodes, and replace an existing file or keep both.
- API: `GET /review` has `inbox`, decided with `POST /review/inbox/{id}/import` and `/ignore`; libraries have `inbox_transfer` and `inbox_adds`; `POST /imports/identify` and `POST /imports/add`; import results have `transfer` and `existing`, guesses `has_file`, candidates `hints`; the inbox's `recent`. In the settings file, a library takes `inbox_transfer` and `inbox_adds`.
- Report a problem with a movie or episode from its page or the player (which sends where you were); flagged titles show a notice until an admin resolves or dismisses the report in Manage → Flagged.
- API: `POST /items/{id}/flags` reports a problem; movies and episodes carry an open `problem`; `GET /flags` and `PUT /flags/{id}` for admins; Overview's attention has `flagged`; events `flag.created`, `flag.reported`, `flag.resolved`, `flag.dismissed`.
- Wanted can hide what's already being downloaded; failed downloads are counted in Manage → Overview and marked on the episode; an episode being downloaded no longer counts as a gap.
- API: tools report through `PUT /items/{ref}/acquisition/{source}` (was `/status/{source}`) with a `state` (`queued`, `active`, `importing`, `complete`, `failed`) and an optional `message`; items list `acquisitions` (was `statuses`), the event is `acquisition.changed`, `GET /wanted` takes `in_progress`, and Overview's attention has `failed` and `in_progress_sources`. Finished reports are cleared after a day, others a week after they go stale.
- API: users have a `role` (`admin`, `user` or `guest`) instead of `is_admin` and `is_guest`; `POST /users` and `PATCH /users/{id}` take `role` (`admin` or `user`).
- An import through the API that doesn’t say how to name files now renames them to the layout, whatever folder it goes to.
- API: roots have `read_only` only (`write_policy` and `is_import_target` are gone); the folder new items go to is the library's `new_items_root_id`, set with `PATCH /libraries/{id}`; a new root takes `new_items`; series locations have `read_only`. In the settings file, a root's `write_policy` is now `read_only: true`.
- Episodes and movies are now present, offline or absent, and separately released, upcoming or unannounced, so an early release counts as both present and upcoming. Wanted shows Absent and Offline instead of Not acquired and Missing.
- API: `availability` is replaced by `presence` and `release` on episodes, movies, wanted and calendar entries and item views; wanted reasons (also in `item.wanted` events) are `absent`, `offline` and `upgrade`; series counts are `present`, `offline`, `absent`, `upcoming` and `unannounced`; a movie's release date is `released_at`.
- A series monitors all episodes, only those yet to air, or nothing (Monitor in the series' Manage panel). Changing it resets the episodes' own choices; specials are left out. Existing series keep what they monitored.
- API: a series' monitoring is `mode` in `PUT /items/{id}/monitoring` and `monitor_mode` on the series; `PUT /items/{id}/monitor` is for episodes and movies only and no longer takes null. Episodes have no quality profile of their own.

## 2026.2.0 (2026-12-13)

- Preview frames while scrubbing: hovering or dragging the timeline shows a picture of that point. A new Preview frames task makes them, about 2 to 3 MB per hour of video; turn it off in Manage → General.
- API: each version has `trickplay` (the frame layout and the sheets' URL, served at `/files/{id}/trickplay/{n}.jpg`), and the server settings have `trickplay`.
- Converted and repackaged video have a full-length timeline: seek anywhere in it without restarting playback, and the player shows the real duration from the start. Repackaged TS and M2TS files get it once their preview frames are made.
- API: a converted or repackaged stream's plan has `full_length` and a `main.m3u8` URL listing the whole file, timed as the file, with `offset_seconds` 0; seek in it rather than asking for a new plan. Repackaged files without a keyframe index (TS, M2TS) keep the growing `index.m3u8`.
- Chapters in the player: marks on the timeline, the chapter playing next to the time, a list to jump to one, and Shift+←/→ for the previous or next. Apple's players get them through the stream too.
- API: each version lists its `chapters` (start, end and title; no title when the file only numbers them).
- Seeking in repackaged open-GOP video (most x265 encodes, a few H.264 ones) no longer stalls in Firefox before 164, or in Chrome before 149 for H.264: those browsers get it converted.
- API: a player lists the video codecs whose open-GOP keyframes it can start on in `open_gop` of its capabilities; repackaged open-GOP video of other codecs is converted.
- Upgrading probes every file again for its frame rate and chapters, and indexes it, to read where its video can be cut and whether it's open GOP; the first scan after it takes longer.
- Scans finish sooner: where each video can be cut is read afterwards by a new Video index task, under Manage → Tasks. API: `index` is a task kind, and `POST /tasks/run` takes it.
- With NVENC or Quick Sync, converted streams start sooner: the first segments are one second long, as with other encoders.
- Every play is a playback session, direct or converted: Activity shows one entry per viewing on each device, with its own bitrate, and a long pause no longer ends a converted stream.
- API: playback moved to sessions. `POST /api/items/{id}/play` always returns a `session_id`; `PUT /api/sessions/{id}/plan` changes quality, audio, version or start; the stream, progress (`PUT …/progress`), stats and stop are under `/api/sessions/{id}`. `/api/files/{id}/stream`, `/api/play/…` and `PUT /api/items/{id}/progress` are gone.
- The player's quality menu shows how a converted or repackaged stream is keeping up: its speed, how far ahead it is, and a warning when it falls behind.
- Less helper text: hints, subtitles and badges that repeated what's already on screen are gone across the web UI.
- Video sizes count the width as well as the height, so a 3840×1600 film shows as 4K rather than 1440p; Original in the player's quality menu shows its bitrate.
- Security: after 10 wrong passwords in 15 minutes, an account's password sign-in (web, devices, confirming another account, changing the password) is refused for a while with 429, even with the right password.
- Changing an account (from Account, Manage → Users or a settings file) is all or nothing: a refused change, such as a taken name, no longer keeps the other fields it came with.
- `DELETE /api/items/{id}/status/{source}` takes a reference such as `tmdb:123` and `?ordering=&episode=`, as `PUT` does.
- The web UI loads the list of libraries and the server's details once and shares them, instead of on every page; live events keep them current.
- Import shows file sizes in the same units as the rest of the app.
- Identifying from a `.nfo` file ignores IDs that aren't plain letters and digits.
- Ignoring a folder, and other folder lookups, match that folder exactly: `Night_Harbor` no longer also catches `NightXHarbor`, nor `Movies` catch `movies`.
- Layout examples work for templates that use `{letter}`, and proposing a layout for a folder whose name has `{` or `}` no longer fails.
- An episode listed twice in a playlist shows its files both times.
- Deleting a playlist that a series' wanted episodes follow tells Sonarr, Radarr and webhooks at once.
- Webhooks no longer skip an event that arrives while the server is looking for the next one to send.
- Names can use up to 64 characters in any script; non-Latin names were cut off sooner.
- `PATCH /api/me` changes nothing when the current password is wrong; before, the email and incognito setting were saved anyway.
- The updater waits for a new container to be running for 30 seconds before calling it healthy, counted from when it starts running.
- The web UI no longer shows an older answer over a newer one when two requests finish out of order, and live updates come back after signing in again.
- A malformed link shows Not found instead of a blank page, and a cover that fails to load no longer hides the next one.
- Errors are shown, instead of nothing happening, when marking a movie watched, changing monitoring, testing or changing a webhook, checking for updates, scanning all libraries or loading your account's devices; an error applying Organize stays on screen.
- Search: searching from the top bar updates the search box on the page.
- Episodes without a number show just their title in Now playing and the import and review pickers.
- The inbox task counts files it skips because they are already in a library.
- Home: Up next is hidden while nothing is in progress, instead of showing an empty message.
- Manage → General: an admin can hide the calendar (the Calendar page and Home's week of airings) for everyone; `show_calendar` is in `/api/server-info` and `/api/server-settings`.
- Web player: a volume slider beside the mute button, shown briefly whenever the volume changes (↑/↓ change it too), and the volume is remembered between videos.
- Web player: Settings → Keyboard shortcuts lists the player's keys; `?` opens it too.
- Review: each candidate links to its page on TMDB and shows its overview, to tell same-named results apart.
- Security: users who aren't admins no longer see where files are on the server's disks (`root_path`, library folders and inbox are blank for them), and get only the type and IDs of each event on `/api/events`.
- Security: `PUT`/`DELETE /api/items/{id}/status/{source}` needed only a sign-in when the source was `progress`, `played` or `play`; it's admin-only like other sources.
- Security: pages and API responses send a Content Security Policy, `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff` and `Referrer-Policy: same-origin`.
- Subtitles converted for a stream are converted once however many people ask at once, and at most two conversions run at a time.
- Names can't differ from another user's only in case, as sign-in ignores case.
- TMDB is asked at most twice a second, with searches and other requests someone is waiting on ahead of scans and refreshes; series with many seasons look up in a few requests instead of one per season, and TMDB's "slow down" is waited out instead of failing the scan.
- A TMDB key ships built in, so new folders are identified without setting `CABINET_TMDB_KEY`, which now replaces it; Manage → General credits TMDB.
- After creating the admin account, a short setup at `/onboard` makes libraries and adds their folders, names the server and says where Manage is; admins are taken there until they complete or skip it, and servers already in use skip it (`onboarded` on `/api/server-settings`).
- Adding a folder to a library is simpler: Check folder, then Add folder, with the layout on one line and Read-only as a checkbox. In a container it says the paths are the container's and offers the mounted folders (`GET /api/folders/mounts`).
- A bar across the top holds search, Manage, your account menu and a status chip that says what's playing and, for admins, which tasks are running or failed; it opens to the details. Activity and the user menu move there from the sidebar, the incognito switch moves into that menu, and Home's search goes.
- Manage → Transcoding picks the encoder, the tone mapper and whether to decode on the GPU, testing each before saving and showing ffmpeg's error when it doesn't work (`PUT /api/transcoding`); `CABINET_HWACCEL` and `CABINET_TONEMAP` still win when set.
- Hardware encoding is found on its own: `CABINET_HWACCEL` now defaults to `auto`, trying NVENC, Quick Sync and VA-API (`none` turns it off), and a stream that fails to start on the GPU is tried again on the CPU.
- HDR is tone-mapped on the GPU with libplacebo where one works, decoding there too, and otherwise with the bundled ffmpeg's faster `tonemapx` (`CABINET_TONEMAP`); Manage → Transcoding shows what was found.
- The server measures how fast it converts each kind of file in the library to each quality (a new task, at startup and from Manage → Transcoding); a file it can't convert in real time starts at the best quality it can, and the player shows the others disabled (`GET /api/transcoding`, `unavailable` on `qualities`).
- Browsers other than Firefox play HDR files directly on an SDR screen, converting them themselves, instead of the server tone-mapping them.
- The player's qualities are presets with a size and bitrate (4K at 20 Mbps down to 480p at 1.5 Mbps, two at 1080p), offered only when they make the file smaller; wide films are fitted by width (`quality` and `qualities` on `POST /api/items/{id}/play`; `max_height` still works).
- The web player is redesigned: a quality pill whose menu says whether the video and the audio are copied or converted, separate audio and subtitle menus (the subtitle one with its delay), a settings menu with playback speed, a playback info panel, and a drawer with the series' episodes (keys C and E open the subtitles and the drawer).
- Manage → General shows when a newer version is out, with what changed and how to update (`GET /api/updates`, `update.available` events); `CABINET_UPDATE_CHECK=false` turns checking GitHub off.
- An optional updater container (`media-cabinet updater`, in the new `compose.yaml`, reached over a socket in a shared volume) installs updates from Manage, or on its own at night, and goes back to the previous version if the new one doesn't start.
- The image has a health check, and the `latest`, `2026` and `2026.N` tags follow releases.
- Database backups before migrating keep the newest three, and an older version started within an hour of an update goes back to the backup from before it.
- Activity shows what's playing now, with a count on its link; admins also see how each stream is sent (direct, repackaged or converted, bitrate, local or remote) and graphs of bandwidth and CPU for the last hour (`GET /api/activity/now`, `GET /api/monitor`, `state` on progress reports).
- Manage → General sets the server's name, shown at the top of the sidebar (with a dot that turns amber while the connection to the server is lost) and in the browser tab, and public address (`CABINET_PUBLIC_URL`), which sign-in redirects, pairing links (`url`) and the Sonarr & Radarr URLs use, and a dated banner shown at the top of the page to everyone signed in (`GET /api/motd`).
- Home no longer shows today's date; the search sits beside Up next.
- Manage is its own mode with a grouped sidebar (Content, Libraries, Server); each library has a page with tabs, and jobs such as Scan, Import and Organise are header buttons. Old Manage links still work.
- Folder layouts are set once per library (`layout_template` on libraries); each folder follows it or overrides the folder or file part (`inherit_top`, `inherit_file` on roots). Upgrading takes the library's layout from the folder new items go to; folders that differ keep theirs as overrides, and no file is renamed.
- Layout previews use your own files (`library_id`, `root_id` on `POST /api/templates/check`).
- New Manage pages list gaps (`GET /api/gaps`) and missing files (`GET /api/missing-files`).
- Tasks started together show as one row, and Schedules shows what runs on its own, with Run now (`GET /api/tasks/schedules`, `POST /api/tasks/run`).
- Users, sign-in providers and integrations have new pages; a new Sonarr & Radarr key is filled into the URLs to copy.
- Requests and Flagged show what's coming, with examples; asking for titles and reporting problems aren't built yet.
- A library's only writable folder can be made read-only; it then has no folder for new items until one is writable again.
- The user menu at the foot of the sidebar opens with Account, TV mode and Sign out; TV mode is no longer a sidebar item.
- `media-cabinet export-settings` and `import-settings` save a server's users, libraries, sign-in and webhooks to a file, without secrets, and apply it to another.

## 2026.1.0 (2026-11-22)

The first release: a self-hosted library manager and streaming server for movies
and TV, with its own web UI. See `docs/roadmap.md` for what it covers.

- Versions are by year: this is 2026.1.0, then 2026.2.0. Each app has its own, and `GET /api/server-info` gives the oldest of each the server works with (`min_app_versions`).
- Library folders are now just writable or read-only (`read_only` on roots; `write_policy` still works), and each library chooses which folder new items go to; read-only folders are never written, not even to fix a folder's IDs.
- Organise a whole library or folder: see every rename first, untick what to leave, then apply (`POST /api/organize/preview`, `POST /api/organize/apply`); it works on any writable folder.
- Import files from a folder on the server: check what each video is, choose copy (the default), hard link or move, and keep names or rename to the layout (`POST /api/imports/list`, `POST /api/imports/file`; `naming` on `POST /imports`).
- Library inboxes: finished videos dropped in a library's inbox folder are imported on their own; what can't be placed waits on the library's page (`inbox_path`, `GET /api/libraries/{id}/inbox`). Unfinished downloads are left alone; `CABINET_IMPORT_SETTLE_SECONDS` sets how long a file must be still first.
- The folder layout editor shows where sample files would go as you type, and which ones Organise would skip (`examples` on `POST /api/templates/check`).
- Files named like `Show.S01E01.1080p.mkv` no longer go to review for a mismatched episode title.
- Media Cabinet is MIT licensed.
- Each release comes as a Docker image (`ghcr.io/jonastar/mediacabinet`) and as downloads for Linux, macOS and Windows, each with ffmpeg included (jellyfin-ffmpeg). On Windows, a transcode isn't paused when it gets far ahead of the player.
- Guest access for demo servers: when turned on (Manage → Users, or `CABINET_GUEST_ACCESS`), people and apps can continue as a guest with their own throwaway account (`POST /api/auth/guest`, `POST /api/auth/device/guest`, `guest_access` in `GET /api/server-info`).
- TV mode: the TV app is served at `/tv-mode/` for TV browsers and linked from the web UI's sidebar, signed in with your web session.
- Home is laid out as rails: Up next as smaller stills, a day-by-day This week strip from yesterday on (`recently_aired` in `GET /api/home`), then Recently added; Up next only names the ordering when it isn't the default (`view_name`).
- The calendar is a month grid you can page through, with the picked day's episodes below it; a List view shows the month day by day.
- Pages fade in as you move between them, and a slow load fades in the logo in place of "Loading…".
- Dates, numbers and language names are in English to match the wording, keeping an English browser locale's conventions.
- Series, movie and episode pages have a new shared layout with a facts card, collapsible seasons, Select mode for marking many episodes, next-episode countdowns, a version picker and a breadcrumb back through library, series and season; admins' Details toggle is now Edit mode, with a dense episode table.
- The TV app has a series page with seasons, Back returns to where you were, and LG's Magic Remote pointer works.
- The TV app can pick the version, quality, audio and subtitles while playing, and offers the next episode near the end.
- Artwork now downloads in the background after scans and refreshes, so it keeps working when TMDB can't be reached.
- Episodes now get a picture, from TMDB as series refresh or else a frame from the video, shown on TV and in the web UI; the API lists it (`artwork` on episodes, `GET /api/artwork/{id}/still`).
- TVs and apps can sign in with a code approved at `/pair`, for any kind of account, or with a password (`POST /api/auth/pair`, `POST /api/auth/device`); they stay signed in for a year from last use, and Account lists them with sign out (`GET /api/me/devices`).
- The API accepts `Authorization: Bearer` device tokens, `?media_token=` for artwork, streams and subtitles (`POST /api/me/media-token`), and cross-site requests from packaged TV apps (`CABINET_CORS_ORIGINS` adds origins).
- `GET /api/server-info` gives the server's name (`CABINET_SERVER_NAME`), version and minimum app version.
- Clients can report `hdr_formats` and `max_audio_channels` when asking to play; reasons for converting now say "this player".
- If a video won't play, the player tries again in a simpler form instead of stopping, and remembers what this browser couldn't play; the stats panel shows it and can forget it.
- Migration 0021 adds device names to sessions, and media tokens.
- Movies and folder videos with no artwork show a frame from the video, made after a scan or with Generate thumbnails on the library page (`POST /api/libraries/{id}/thumbnails`); it pauses while a converted stream is playing.
- A Tasks tab in Manage shows what's running and what ran, with progress, failures and logs for each task, and can stop one (`GET /api/tasks`, `GET /api/tasks/{id}`, `POST /api/tasks/{id}/cancel`).
- Migrations 0019 and 0020 add thumbnails and task logs.
- New Folders library type: browse and play videos in your folders as they are, with no metadata fetched and nothing on disk changed.
- Converted streams start sooner: the first seconds are sent in 1-second segments, HDR is scaled down before it's tone-mapped, and the player loads its streaming code while the server starts.
- The quality menu shows the resolution of Original.
- The player has a stats panel (press `i`, or Playback stats in the tracks menu): how long each step of starting took, download rate, bitrate, buffer, dropped frames, stalls and, when converting, what it's converted to, ffmpeg's speed and how far ahead it is; admins also see the ffmpeg command. `GET /play/{id}` reports a stream's progress.
- Sign in with Authentik, Keycloak, Pocket ID or any OpenID Connect provider, set up in Manage → Users or with `CABINET_OIDC_*`; new people wait for an admin to let them in unless the provider is set to let them straight in.
- Sign in with GitHub, Discord or any plain OAuth2 provider with a user endpoint, besides OpenID Connect.
- Adding a sign-in provider starts by picking it from a list (Authentik, Keycloak, Google, Microsoft, Apple…), with setup steps for each; Sign in with Apple is supported.
- Migration 0017 records which provider was picked, and Apple's Team ID and Key ID.
- Migration 0016 adds a type to sign-in providers, with endpoints and user fields for plain OAuth2.
- Sign-in providers can be tested before saving: Check settings flags unknown scopes and a wrong client secret, and Try signing in shows what the provider sends back and what would happen.
- Users have an email address, can link and unlink accounts at sign-in providers from Account, and can be turned off instead of removed (`PUT /api/users/{id}/status`).
- Users moved from Manage → Settings to their own Manage → Users tab.
- Migration 0015 adds sign-in providers, linked accounts, and users' email and status.
- A library's metadata can be fetched again in one go from its Metadata panel (`POST /api/libraries/{id}/refresh`), running as a task with progress.
- Cast and crew on movie, series and episode pages (guest stars, directors, writers, creators), with a page per person listing everything they're in across the library.
- Series show their network; movies and series show studios, a tagline and the age rating (`CABINET_TMDB_REGION` picks the country).
- Ratings from TMDB, plus IMDb, Rotten Tomatoes and Metacritic with an OMDb key (`CABINET_OMDB_KEY`); `GET /api/items/{id}/about` and `GET /api/people/{id}` return the new details.
- Migration 0014 adds people, credits, companies and ratings.
- Files in the episode inspector and a movie's Details view can show their probed streams and sidecars; `GET /api/files/{id}/probe` returns them (admin only).
- A series folder whose name has a wrong provider ID (such as `[tmdb-…]`) can be renamed to the series' own from its Location panel; read-only roots ask for confirmation first.
- The review queue can ignore a whole folder (its files now and later), with a list of ignored folders to bring back; clicking an open series again folds it.
- Migration 0013 adds ignored folders.
- A Manage menu for admins, with tabs for an overview, Wanted, the review queue, libraries and settings, replaces the Watch / Manage switch; media pages get a Details toggle instead.
- Redesigned Home: a greeting header, Up next beside This week, and Recently added as posters.
- Episodes split over two files ("The Last Day (1)" and "(2)", or "Part 1" and "Part 2") link to the one episode as parts, and an episode number past the end of a season is no longer read as an earlier absolute number.
- Migration 0012 adds the part to review candidates.
- Media Cabinet branding: new logo and wordmark, teal accent colour, favicons, home-screen icons and an animated loading screen.
- Activity log: library additions, what people watched (with an incognito setting), and for admins sign-ins, account and settings changes and task results; on an Activity screen, Home and the inspector.
- Migration 0011 adds the activity log, play sessions and the incognito setting; `activity.added` events announce new entries.
- Scans interrupted by a restart run again on startup instead of being marked failed.
- Migration 0010 moves scan history into the new task table; `scan.finished` events carry `task_id` instead of `scan_run_id`.
- Migration 0009 rebuilds the item, file and link tables (backed up first); the wanted list's library filter now uses each item's own library.
- Episode inspector in Manage mode: links (unlink, set edition), numbers in each ordering, history.
