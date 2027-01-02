# Playback preferences

What the player remembers from one video to the next. There's no settings page for it: picking something in the player is the setting.

## Quality

Each device remembers the quality last picked on it, in its own storage, as the right one depends on its screen and connection. The apps send it as `quality_limit` with every request for a plan, and the server picks the best quality at or under it:

- Nothing picked yet, or Original: no limit.
- The size counts first, then the bitrate: `1080p · 8 Mbps` is under `1080p · 12 Mbps`.
- A file already within the limit plays as the original.
- With several files, the smallest that still fills the limit plays: a 1080p file rather than a 4K one converted to 1080p. A file an admin marked as preferred always wins, and so does a version picked in the player.
- It's a limit and not a pick, so the server can still step down when it can't convert that fast. What it steps down to isn't remembered.

A quality picked while watching is sent as `quality` for the rest of that video, and is the limit from the next one on.

Separate defaults at home and away are in `docs/roadmap.md`.
