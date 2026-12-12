# Full-length HLS playlists

Dec 9, 2026 · Jonas

The server writes the whole HLS playlist itself as soon as a stream starts, with every segment, `#EXT-X-ENDLIST` and the full duration. ffmpeg still makes the segments. Players then stop reloading a growing playlist, see the real timeline, and can seek anywhere. System player controls also become possible (`docs/clients.md`, Timeline and sessions). Status: built for encoded video, and for copied video whose keyframes the scan read (MKV and MP4): `crates/core/src/hls.rs`, the jobs in `crates/server/src/transcode.rs`, and `crates/server/src/split.rs` for copied video. Copied video from files without an index (TS, M2TS) still gets ffmpeg's growing `event` playlist until step 5.

## Why

- **No reloading.** An `event` playlist is reloaded about once per segment. It only costs time when ffmpeg is barely keeping up, but every player pays for the requests.
- **A real timeline.** A growing playlist that starts partway into a file shows the wrong position and duration, so every app has custom controls and starts a new session to seek past what's converted.
- **Pushing playlist updates over SSE or WebSocket isn't possible.** AVPlayer, Media3, Tizen AVPlay, webOS and Chromecast all fetch the playlist themselves over HTTP. Only hls.js could take one from elsewhere (a custom loader), on the web only. Low-Latency HLS has a standard version, blocking playlist reload (`CAN-BLOCK-RELOAD`, `_HLS_msn`), and players without it just poll. It's a cheap extra if a growing playlist stays for some streams.

## How it works

- **ffmpeg only makes segments.** ffmpeg has no option for this: `hls_list_size 0` keeps all finished segments, but never lists ones that don't exist yet. ffmpeg's own `index.m3u8` only tells us which segments are done, and players never see it. With `temp_file`, a segment's file only appears once it's complete.
- **Segment requests wait** until that segment exists, up to 20 seconds, then 503. A request ffmpeg wouldn't reach within 6 seconds at its current speed (a seek), or one before where it started, restarts ffmpeg at that segment, with `-ss`, `-start_number k` and `-output_ts_offset`. Segments from earlier runs stay. Only the latest request moves ffmpeg, so an abandoned one can't pull it back.
- **Timestamps on the file's timeline need `movflags=+frag_discont`** on the segments (`-hls_segment_options`). Without it, `-output_ts_offset` and `-copyts` both leave each fragment's decode time (`tfdt`) counting from the run's start and put the offset in the init segment's edit list, so every run's segments claim the same times. With it, `tfdt` is the file's time and the init segments of all runs are the same, byte for byte. A run from 0 still sits about 0.1 s later than the others (ffmpeg shifts it to keep B-frame timestamps positive). Runs after it overlap it slightly and never leave a gap, which players absorb.
- **Each run writes its own init segment** (`init-{k}.mp4`); players get the first run's.
- **ffmpeg stops after a minute without segment requests**, as when paused, and the next request starts it again there.
- **Segment k ends at the first keyframe at or after k × N**, counting from the start of the file, not from the previous cut. Jellyfin uses the same rule (`DynamicHlsPlaylistGenerator.ComputeSegments`). ffmpeg's `hls_time` cutting follows it when encoding, as the keyframes are forced there, including after a restart with `-start_number`. When copying, neither of ffmpeg's muxers does (see Copied video), so the server cuts copied video itself.
- **`#EXT-X-TARGETDURATION`** is the longest segment rounded up. Apple's players reject a segment longer than that.

### Transcoded video

Segments are a fixed length and the last one gets what's left over (or, under half a second, joins the one before). `-force_key_frames` puts a keyframe at every boundary, give or take one frame. The expression counts from where the run starts, so a restarted run forces the same boundaries. The short first segments (`INITIAL_SEGMENT_SECONDS`) stay, listed the same way, so a stream started near the beginning still starts quickly. NVENC and Quick Sync force plain I-frames unless asked for IDR frames (`-forced-idr 1`, `-forced_idr 1`), and ffmpeg only cuts at IDR frames, so without that their streams were cut every 250 frames.

The main playlist's `CODECS` and `RESOLUTION` come from the init segment ffmpeg wrote, so the H.264 profile and level are what the encoder chose. `FRAME-RATE` is the source's average frame rate, from the scan. Players start at `start_seconds` themselves, and `EXT-X-START` is there for players that don't.

### Copied video

Copied video can only be cut at the file's own keyframes, so the playlist needs a list of them. Files without one get today's `event` playlist, so they're no worse off.

| Source of the list | Cost | Coverage |
|---|---|---|
| MKV Cues | A few KB, at scan time | Every MKV here |
| MP4 `stss` and `stts`/`ctts` | A few KB, at scan time | Every MP4. No `stss` means every frame is a keyframe |
| `ffprobe -show_entries packet=pts_time,flags` (`K` flag) | Reads the whole file | Every container. TS and M2TS have no index, so they need it. Run it in the background, or as part of the trickplay task, which reads the whole file anyway |

Keyframes are irregular: encoders add one at every scene change and at least every few seconds (x264 and x265 every 250 frames, about 10 s). Segments are therefore uneven, and a file with far-apart keyframes seeks more coarsely.

Check Cues before trusting them. Jellyfin #18644 (open, Nov 2026) has files whose Cues list every frame. Jellyfin took those as keyframes, the playlist didn't match ffmpeg's cuts, and webOS stalled. If there are about as many cues as frames, or the blocks they point to aren't marked as keyframes, use ffprobe instead.

The index task reads the list (`crates/core/src/index/keyframes.rs`) after the scan's probe, which stores the frame rate and the file's start time (`docs/tasks.md`, Scan, probe and index). A file's Cues are refused when there's more than one for every two frames, or when one of 32 cues spread through the file points at a block not marked as a keyframe; the file then gets no list. The list keeps only the first keyframe at or after each whole second, in milliseconds rounded down: segments are cut at whole seconds, so the rest would never be used.

**How copied video is cut.** Segments start at the first listed keyframe at or after each of encoded video's cut times (`Layout::from_keyframes`), so they're 1 to 4 seconds at the start and at least 4 after, as long as the keyframes are that far apart. ffmpeg writes the stream to stdout as one fragmented MP4 with a fragment at each keyframe (`frag_keyframe`), keeping the file's own timestamps (`-copyts`, `-avoid_negative_ts disabled`). The server reads it and puts each fragment into the segment its first frame falls in, by presentation time: `tfdt`, plus the first sample's composition offset, minus the edit list. That lands on the listed keyframe times to the millisecond. A segment's file appears once the next segment starts, or once ffmpeg finishes the stream (its `mfra` box comes last), so a stopped run leaves no half-made segment. Fragments before where the run starts are dropped.

Why not ffmpeg's muxers (tested on files from the library, Dec 10, 2026):

- **HLS muxer:** `hls_time` cuts at the first keyframe after start + n × N, where n counts the segments it has made. After a long gap between keyframes it cuts at every keyframe until it catches up, and after a restart it counts from the restart, so its cuts don't match the playlist even from the start.
- **Segment muxer with `-segment_times`:** it compares the times before `-output_ts_offset` applies, and writes each segment as its own MP4 with its decode time starting at 0, which loses the file's timeline.

What the piped stream needs:

- **`delay_moov` and `frag_discont`** with `empty_moov`, `default_base_moof`, as the HLS muxer uses. `frag_discont` keeps the file's timestamps in `tfdt`. `delay_moov` writes the edit list that takes out the B-frame delay, so video and audio line up as in today's copies.
- **Seeking two listed keyframes early.** ffmpeg seeks copied video to a keyframe at or before `-ss` (with B-frames, about 0.13 s further back), and audio exactly to `-ss`. With `delay_moov`, ffmpeg holds the first fragment until every track has a sample, so it runs on past the keyframe after the audio starts. Asked for the keyframe the run should start at, the first fragment swallowed it, and that segment never appeared. Starting two keyframes back, the first fragment ends at or before the keyframe before the run's start, and is dropped. Within the first three keyframes, the run starts at 0, where nothing merges.
- **The file's start time.** `-ss` counts from the file's start time (often −0.023 s, from AAC priming), and the playlist does too. The fragments keep the file's own timestamps, so they sit that far from the playlist's times, the same in every run.

The main playlist's `CODECS` come from the init segment: `avc1`, `hvc1` (tagged so for Safari) or `av01`, with profile and level. `VIDEO-RANGE` is `PQ` for HDR10 and Dolby Vision and `HLG` for HLG. Dolby Vision gets `hvc1` for now, without its own codec string. Each run's init segment is the same, byte for byte.

## What the playlist lists

Every player has its own controls and gets tracks, qualities and thumbnails from the API. So the playlist lists what playback engines need to decode and show the stream correctly. The rest waits until a player uses the system's own controls.

**First:**

- **A main playlist with one variant** and accurate attributes: `CODECS`, `RESOLUTION`, `FRAME-RATE`, `BANDWIDTH` and `VIDEO-RANGE` (`SDR`, `PQ`, `HLG`). Dolby Vision gets its codec string (`dvh1…`), and `SUPPLEMENTAL-CODECS` when it has an HDR10 or HLG base layer. AVPlayer uses `VIDEO-RANGE` to switch the TV to HDR, and hls.js checks `CODECS` against what the browser can play.
- **`EXT-X-START:TIME-OFFSET`** at the resume position. With the whole timeline in the playlist, players start there, and `offset_seconds` goes away.
- **Chapters:** from the file's chapter data, read by the scan's probe (`-show_chapters`) into `media_chapter` (migration 0036, `PROBE_VERSION` 2). ffmpeg's output still drops them (`-map_chapters -1`). Our controls get them from the API on every player: each version lists `chapters` on the player's timeline (shifted by the file's start time, the first from 0, within the duration). Titles that only number a chapter ("Chapter 03", a time) come without a title, so players number them; a file with fewer than two has none. Built: `crates/core/src/scan/probe.rs`, `playback::player_chapters`, `hls::apple_chapters`. The main playlist also points at the same data in Apple's format: `EXT-X-SESSION-DATA:DATA-ID="com.apple.hls.chapters",URI=…`. AVPlayer reads that as chapter metadata and tvOS's system player lists the chapters, so it costs one line and a small route: `chapters.json` beside a full-length stream's `main.m3u8`, in the format of Apple's "Providing JavaScript Object Notation (JSON) chapters" (titles in `und`, as the file doesn't say their language). hls.js and Media3 hand session data to the app without showing chapters, so the API stays the source. Chapter images in Apple's format can come from the trickplay task. `EXT-X-DATERANGE` isn't used for chapters: it needs wall-clock times, and no player treats it as chapters.

**Later:**

- **Text subtitles** as `EXT-X-MEDIA TYPE=SUBTITLES`: segmented WebVTT with `X-TIMESTAMP-MAP`, and `LANGUAGE`, `NAME`, `FORCED`, `AUTOSELECT`, and `CHARACTERISTICS="public.accessibility.describes-music-and-sound"` for SDH. This is the only way AVPlayer shows subtitles with HLS. The web and TV players keep drawing subtitles from the existing URLs, and picture subtitles stay burned in.
- **Audio tracks** as `EXT-X-MEDIA TYPE=AUDIO`, with audio in its own segments, each made when a player asks for it. Switching audio then needs no new plan.
- **Several qualities** only with "Automatic quality by measured bandwidth". ffmpeg runs only for the variant being fetched, and every variant cuts at the same times. Transcoded variants of copied video get keyframes forced at the source's keyframe times.
- **Trickplay** stays in our API. I-frame playlists (`EXT-X-I-FRAME-STREAM-INF`) only serve AVPlayer's own scrubbing and need segments that already exist, and Roku's `EXT-X-IMAGE-STREAM-INF` is only for Roku.
- **Not listed:** program date-time, encryption, content steering and Low-Latency HLS parts, which are for live streams and CDNs.

## Open GOP

Most x265 encodes use open GOP, x265's default, because it saves bits at each keyframe. Their keyframes are mostly CRA frames rather than IDR frames. Frames that follow a CRA in the file but are shown before it (RASL) can refer to the previous group, and can't be decoded when playback starts at that CRA. Players that follow the spec drop them. They are shown before the cut point anyway, so you can't see them.

Not every player handles it:

- **Firefox:** before 164, its MP4 demuxer for Media Source dropped segments that start on a CRA, so seeks stall (bug 2065822). Its Matroska demuxer still does (bug 2091293). Jellyfin #18049 (Nov 2026) has a permanent stall in Firefox on open-GOP HEVC.
- **Chrome before 149:** only takes H.264 IDR frames as keyframes. With open-GOP H.264 copied to fMP4 HLS, it reloads the same segment forever after a seek (hls.js #7774). Safari played the same stream.
- **Apple's HLS authoring spec (7.4):** "Video segments MUST start with an IDR frame". Safari tolerated CRA starts in the report above anyway.
- **No reports found** for Media3, AVPlayer apps or Android TV.

This isn't new. Today's `event` streams cut copied video at CRA frames too, so full-length playlists don't make it worse.

**Cutting only at IDR frames doesn't work.** Most x265 files have one, the first frame. So, as built:

- **Scan.** The keyframe reader looks at the first picture of up to 32 keyframes spread through the file: the block a cue points at in MKV, the sync sample in MP4 (up to 64 KB of each). It skips parameter sets and SEI. H.264 `nal & 0x1F` is 5 for IDR, 1 to 4 for other pictures. HEVC `(nal >> 1) & 0x3F` is 19 or 20 for IDR, and any other value up to 31 is a picture that isn't one (21 is CRA). The NAL length size comes from `avcC` or `hvcC`, in CodecPrivate for MKV. A file is open GOP when any keyframe looked at isn't IDR, or when none could be read (compressed MKV tracks, laced blocks): unknown is taken as open. AV1 and VP9 keyframes are never open. It's stored in `media_keyframes.open_gop` (migration 0034).
- **Sampling.** Only listed keyframes matter, since segments are only cut there. 32 of them can miss a file where few aren't IDR: one in 11 is missed about once in 20. x265 files, the common case, are nearly all CRA, so reading stops at the first one that isn't IDR (after 8 cues in MKV, which are still checked for pointing at keyframes).
- **Decision.** Players list the codecs whose open-GOP keyframes they can start on in `open_gop` of their capabilities. An open-GOP file to be repackaged, whose codec isn't listed, is converted instead, with a reason in the plan. Playing a file as it is doesn't change: the player seeks in the file itself. The web player lists every codec except HEVC and H.264 in Firefox before 164, and H.264 in Chrome before 149 (`web/src/core/caps.ts`). The Android player lists every codec it decodes.
- **Playlists.** Open-GOP copies don't get `EXT-X-INDEPENDENT-SEGMENTS`, which claims every segment decodes on its own. Files without a keyframe index (TS, M2TS) get no flag, as nothing is read from them, and keep ffmpeg's growing playlist with it; step 5 reads them.
- Jellyfin cuts at Cues without looking at frame types, and turns open GOP off when it encodes (`no-open-gop=1`, `open_gop=0`). Converted video here has its keyframes forced at every segment, so it never has this problem.

Rejected: rewriting CRA frames as IDR frames when copying. Every frame up to the next keyframe needs a new header, since an IDR restarts frame numbering. H.264 with CAVLC would also need its picture data bit-shifted. Worse, the RASL frames have to go, and they're the last 2 or 3 frames shown before each boundary, so normal playback would stutter every segment. Serving the rewrite only for the first segment after a seek means guessing from the order of requests, with the same URL giving different bytes. Relabelling a CRA as BLA is a one-byte change the spec allows, but the players that fail only accept IDR frames, so it doesn't help them.

## Measurements

Library at `/mnt/big/media`, Dec 9, 2026. One file per folder for the frame types (152 files, first 5 minutes each), and every readable MKV for the Cues. 14 files weren't readable and were skipped. The scripts read ffmpeg's `trace_headers` output for frame types, and parse the Cues directly.

| | Files | Result |
|---|---|---|
| Containers and codecs | 1,566 | MKV only: 1,165 HEVC, 355 H.264, 31 AV1 |
| HEVC, open GOP | 103 sampled | 78 mostly CRA keyframes (usually 1 IDR in 5 minutes), 71 with RASL frames |
| H.264, keyframes that aren't IDR | 45 sampled | 2 files (11 of 121, 20 of 93 keyframes) |
| AV1 | 4 sampled | All keyframes are shown key frames |
| MKV Cues | 1,551 | All have Cues. 81 keep them at the end of the file behind a second SeekHead (mkvmerge), so follow it |
| Cues against ffprobe's keyframes | 152 | No cue on a frame that isn't a keyframe. One file lists every other keyframe (a cue every 2 s): usable, just coarser |
| Longest gap between cues | 1,551 | 10.4 s. None over 15 s |
| The scan's reader (Dec 10) | 1,565 | Lists for all 1,551 readable files, about 75 ms a file from a cold disk. On 4 of them, and 3 MP4 copies of them (the library has no MP4), the same as ffprobe's keyframes |
| The open-GOP flag (Dec 11) | 1,566 | Open: 985 of 1,165 HEVC, 12 of 356 H.264, none of 31 AV1. 3 min 15 s in all: median 76 ms a file, 90th percentile 275 ms, most 497 ms, mostly from a cold disk |
| The flag against ffmpeg's frame types | 152 sampled | All 103 HEVC and 4 AV1 the same. H.264: the 2 files with keyframes that aren't IDR read as closed, as their Cues list only the IDR ones (all 2,952 cues of one checked); 1 read as open has such cues after the first 5 minutes |

Cutting a Breaking Bad episode at a CRA and decoding it with ffmpeg: 351 frames in, 348 out. The 3 dropped frames were shown before the cut point.

## Order of work

Playback sessions (`docs/playback-sessions.md`) come first: restarting ffmpeg on a seek happens inside a session that outlives one ffmpeg run.

1. Done: full-length playlists for transcoded video: forced keyframes, segment requests that wait, and restarting ffmpeg on a seek far ahead. The main playlist with its attributes and `EXT-X-START`, and the players seeking in it instead of using `offset_seconds`.
2. Done: keyframe lists from MKV Cues and MP4 indexes at scan time, with the Cues check and the frame rate, and full-length playlists for copied video. ffmpeg's copy cuts didn't match, so the server cuts copied video itself.
3. Done: the open-GOP flag at scan time, and converting for players that can't start on open-GOP keyframes. Still to do: seek in an x265 file in Firefox to check.
4. Done: chapters stored at scan time, in the API and the players' controls (web: marks, the chapter playing, a list and Shift+←/→; TV app and Android: marks, the chapter playing, previous and next), and listed for Apple through session data. Still to try: tvOS's system player showing them, once it plays these streams.
5. Done: trickplay (`docs/trickplay.md`): a heavy task that reads each file once for preview frames, and in the same pass gets the keyframes of files without an index (TS, M2TS) with the same decode. The frames in the API, and scrub previews in the web, TV and Android players. Still to do: Apple's chapter images from the same pass.
6. Partly done: on Android, a media session for the system's controls (headset, Bluetooth, the Assistant) and picture in picture (`docs/clients.md`, Timeline and sessions). Still to do, with the Apple app: tvOS's system player, and text subtitles and audio tracks in the playlist, which only AVPlayer needs.
