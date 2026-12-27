# Playback sessions

Dec 9, 2026 · Jonas

Every play gets a session, whatever the mode (direct, remux or transcode). A session is one viewing of one item on one device. It lasts through seeks, quality and audio changes and ffmpeg restarts, and it's what the player's URLs, progress reports, stats and Activity all refer to. ffmpeg becomes a job a session may have. Status: built (`crates/server/src/sessions.rs`, the session routes in `crates/server/src/api/playback.rs`, `requestPlan` in `web/src/core/session.ts` and `PlaybackSession.kt`). Idle jobs stop with full-length playlists (`docs/streaming.md`). This comes before full-length playlists (`docs/streaming.md`), which assume a session outlives one ffmpeg run.

## Before

Two registries held half a session each, and the server matched them up by guessing:

- **`Transcoder`** (`crates/server/src/transcode.rs`): a random id, an ffmpeg process and a folder, for remux and transcode only. It ended after 60 s without requests.
- **`NowPlaying`** (`crates/server/src/playing.rs`): keyed by user and signed-in device. It held the plan, position and byte counter for Activity.

Problems that followed:

- **Direct play had no id.** Bytes were matched with `counter_for_file(user, file)`, so one user playing the same file on two devices counted every byte towards one of them.
- **Progress reports were matched by user, device and item** (`PUT /items/{id}/progress`). A report that matched nothing created a stream without a plan, as after a server restart.
- **A seek past what's converted, or a quality change, made a new HLS session.** `NowPlaying` then glued it back on by item id, so Activity showed one stream.
- **A pause longer than 60 s ended the HLS session.** Playing again failed, and the player hid it by starting over with a new `play` request.

## What a session is

```
Session  id, user, device, item, position, paused, bytes sent, started, last seen
  plan   file, mode, reasons, source, output, generation
  job    ffmpeg (optional): process, folder, start offset, progress
```

- **One per device.** Starting a session on a device ends the one it had, as today. API keys have no device, so each of their sessions stands alone.
- **The plan can change** (another quality, audio track or version, a seek past what's converted). Each change bumps the `generation`, and URLs include it, so a request left over from the old plan gets a 404 instead of a segment from the wrong stream.
- **The job belongs to the plan.** Direct play has none. Remux and transcode have one ffmpeg run at a time, replaced when the plan changes, and later when a seek needs a restart.
- **In memory only.** Sessions are derived state, and a player whose session is gone (server restarted, or expired) starts a new one where it was.

## API

Breaking changes are fine for now (`docs/releasing.md`), so the old routes go. The server, the web and TV players, Android and the generated types change in the same commit.

| | Replaces |
|---|---|
| `POST /api/items/{id}/play` creates a session and returns its plan, with `session_id` always set | the same route, without a session for direct play |
| `PUT /api/sessions/{id}/plan` (choice, caps, position) changes quality, audio, version, or starts again elsewhere | a new `play` request and a new session |
| `GET /api/sessions/{id}/{generation}/stream`, direct play with range requests | `GET /api/files/{id}/stream` |
| `GET /api/sessions/{id}/{generation}/{file}` for `index.m3u8`, `init.mp4` and segments | `GET /api/play/{id}/{file}` |
| `PUT /api/sessions/{id}/progress` (position, duration, state). It saves the watch position as well | `PUT /api/items/{id}/progress` |
| `GET /api/sessions/{id}` for stats | `GET /api/play/{id}` |
| `DELETE /api/sessions/{id}` | `DELETE /api/play/{id}` |

- **A 404 on a session route means "start again".** The player sends a new `play` request at its position. It's the same rule as today's retry, but now it's the only way a session that has gone away is handled.
- **Auth:** the session's routes belong to its user (`is_own_change` in `crates/server/src/api/auth.rs`), and the stream and HLS files accept `media_token`, as `/api/play/` does now. Admins can also end any session (from Activity, later).
- **Subtitle URLs stay as they are.** They depend on the file and the offset, not on the session.
- **Marking an item played** (`/items/{id}/played`) doesn't change. Only players report progress, and they always have a session.

## Lifetimes

- **A session ends** on `DELETE`, a `stopped` progress report, a new session on the same device, or 2 minutes without a request or report. Players report every 30 seconds while open, even when paused, and at once when paused or played, so a paused player keeps its session.
- **The ffmpeg job stays throttled as today** (paused 45 segments ahead, resumed below 22) for as long as its session is alive. A long pause no longer breaks playback.
- **With a full-length playlist,** a job with no segment requests for 60 s is stopped to free the CPU and GPU, and the next segment request starts it again at that segment. A paused job with a growing playlist (copied video without a keyframe list) only holds memory.

## Activity

- **Now playing lists sessions.** Its ids become session ids. Bytes are counted per session from the stream and HLS routes, which replaces `counter_for_file` and `counter_for_hls`.
- **Streams without a plan go away.** A report for a session the server doesn't know returns 404, and the player starts a new one.
- **The bandwidth graph** keeps counting bytes per client address, as now.
- **Watch history stays as it is.** The stored `play_session` table (`crates/core/src/activity/sessions.rs`) is built from progress reports per user and item, and ends after a quiet spell, so it keeps working when reports arrive through the session route. It's a different thing from a playback session, despite the name: one row can span several playback sessions, as when a viewer comes back to an episode. Renaming the table or the type isn't worth a migration.

## Code

- **`crates/server/src/sessions.rs`** holds the registry, made from `NowPlaying` and the session half of `Transcoder`: lookup, plan changes, progress, expiry and the reaper.
- **`Transcoder`** keeps the ffmpeg side only (start a job with the fallback ladder, files, progress, throttle, stop), keyed by the session id and generation.
- **The players:**
  - Web: `web/src/core/session.ts`, `stream.ts`, `api/client.ts` and the stats panel's hook.
  - Tizen and webOS: `players/web/src/api.ts`.
  - Android: `Api.kt`, `PlaybackSession.kt`, the generated models and `LiveServerTest`.

  Each keeps one session per player and sends `PUT …/plan` where it now starts again.

## Later

- **A stable URL for VLC and the like.** It would create a session and redirect into it, with absolute paths in playlists and the token in the URL. Settle then whether the session id alone can grant access to its files.
- **Per-user stream limits, and continuing on another device.** Both act on sessions.

## Order of work

1. The registry and the new routes, with direct play, remux and transcode all creating sessions. Change every player in the same commit, and move Activity onto sessions.
2. `PUT /sessions/{id}/plan` with generations, used by the players for quality, audio and version changes and for seeks past what's converted.
3. Then full-length playlists (`docs/streaming.md`): seeks become segment requests, and idle jobs stop and restart on demand.
