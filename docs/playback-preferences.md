# Playback preferences

What the player remembers from one video to the next. There's no settings page for it: picking something in the player is the setting.

## Audio and subtitles

Kept per user on the server (`track_setting`, `crates/core/src/tracks.rs`), so they follow the user between devices. A pick is remembered for the library, as an anime library wants other languages than the rest. With **Remember for this show** (or movie) ticked, it's remembered for that title only, which wins over the library. What neither says, the file decides: its default audio, and no subtitles.

- **Ticking it** keeps the tracks in use for the title, and puts back what this session had changed in the library's settings: picking first and ticking after is the same as the other way round.
- **Unticking it** forgets the title's settings. The library's apply from the next video on; what's playing doesn't change.
- **By language, not by track**, as tracks are in another order in each file. Subtitles are also full, forced or for the hard of hearing. Full ones and those for the hard of hearing stand in for each other; forced ones don't, as they only cover signs and foreign speech. Text subtitles come before pictures, which have to be drawn onto the video.
- **A file without the language** plays as if nothing was remembered, and the setting stays. An audio track without a language can't be remembered.
- Audio and subtitles are separate: picking one says nothing about the other.

The server picks the tracks when a request leaves out `audio_stream` or `subtitle`; `off` means no subtitles. The apps save picks with `PUT /api/sessions/{id}/tracks`.

Not covered:

- **Track names aren't read from the files.** Of two English tracks where "Signs & Songs" isn't marked as forced, the first is shown. Reading them needs a higher `PROBE_VERSION`.
- **One setting per library**, whatever the audio: subtitles turned on for a Korean film also show on the next English one.

## Quality

Each device remembers the quality last picked on it, in its own storage, as the right one depends on its screen and connection. The apps send it as `quality_limit` with every request for a plan, and the server picks the best quality at or under it:

- Nothing picked yet, or Original: no limit.
- The size counts first, then the bitrate: `1080p · 8 Mbps` is under `1080p · 12 Mbps`.
- A file already within the limit plays as the original.
- With several files, the smallest that still fills the limit plays: a 1080p file rather than a 4K one converted to 1080p. A file an admin marked as preferred always wins, and so does a version picked in the player.
- It's a limit and not a pick, so the server can still step down when it can't convert that fast. What it steps down to isn't remembered.

A quality picked while watching is sent as `quality` for the rest of that video, and is the limit from the next one on.

Separate defaults at home and away are in `docs/roadmap.md`.
