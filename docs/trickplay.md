# Trickplay

Dec 12, 2026 · Jonas

Preview frames while scrubbing: dragging the timeline, or holding left and right on a TV remote, shows a small picture of where playback would land. Status: built (step 5 of `docs/streaming.md`), except Apple's chapter images.

**The aim:** every video in the library gets previews without anyone asking, cheaply enough to run in the background on an ordinary server, and every player shows them the same way. The same pass gives files without a keyframe index (TS, M2TS) their keyframes, so they get full-length playlists too.

## What's made

- **One frame every 10 seconds, 320 pixels wide.** 10 seconds is fine enough to find a scene, and 320 wide is about the size of a preview over a timeline, also on a TV. Frames keep the picture's shape: 320×180 for 16:9, less high for wider films.
- **Sheets of 10×10 frames.** One image holds 100 frames, 1,000 seconds of video, so a 2-hour film is 8 files. Players fetch a sheet and show one frame of it. A file per frame was measured too: the same bytes (JPEG packs each 8×8 block on its own, so frames side by side share nothing), but 25 to 46% more on disk, since every small file takes whole 4 KB blocks, and 360 files per hour of video instead of 4.
- **JPEG, `-q:v 5`.** See Image format: WebP saves 5 to 20% at the same quality for 10 times the encoding time, and PNG is 10 times the size.
- **Tone-mapped** when the video is HDR, as thumbnails are (`playback::TONEMAP`): a preview on an SDR screen or over SDR controls shouldn't look washed out.

## Keyframes only

ffmpeg decodes only the keyframes (`-skip_frame nokey`), and each 10-second slot shows the keyframe nearest to it. Decoding every frame instead takes 3 to 7 times as long, and 100 times for AV1, see Measurements.

The cost is accuracy: a frame can be a few seconds from its slot. Keyframes are usually 2 to 3 seconds apart, so the nearest one is about a second away on average (0 to 1.2 s in the H.264 and HEVC files measured, at most 5.9 s). Some AV1 files have a keyframe only every 10 seconds; there it's 2.7 s on average and at most 5 s. A preview stands for 10 seconds of video anyway, and where keyframes are more than 10 seconds apart, the same frame fills more than one slot.

## One decode, the server in the middle

```
ffmpeg #1 ──raw keyframes──► server ──chosen pictures──► ffmpeg #2 ──► 0.jpg, 1.jpg, …
    └── log: each keyframe's time ──┘
```

1. **ffmpeg #1 decodes the keyframes.**
   `ffmpeg -skip_frame nokey -copyts -i <file> -map 0:v:0 -an -sn -dn -vf scale=320:-2[,tone-map],showinfo -fps_mode passthrough -f rawvideo -pix_fmt yuv420p pipe:1`
   It writes each keyframe, shrunk, as a raw picture of fixed size to the server, and `showinfo` logs its time (`-copyts` keeps the file's own times).
2. **The server puts them in order and picks.** It reads pictures from stdout and times from the log in step, keeps a few in hand, and for each slot sends on the keyframe nearest to it, the same picture again when one serves two slots.
3. **ffmpeg #2 makes the sheets.**
   `ffmpeg -f rawvideo -pix_fmt yuv420p -s 320x180 -i pipe:0 -vf tile=10x10 -pix_fmt yuvj420p -q:v 5 <tmp>/%d.jpg`
   It lays out 100 pictures a sheet and writes the last sheet when the input ends, the empty cells black. The frame count says which cells are real.

Putting in order and picking are plain functions over times, so they get unit tests, and the server needs no image library.

### Why not ffmpeg alone

ffmpeg can't take the nearest keyframe: that needs the one after, and a filter only sees what came before. It can take the last keyframe at or before the slot plus a shift (`setpts=PTS-STARTPTS-d/TB,fps=1/10:round=up`). With the shift at half the file's usual keyframe gap that lands within 0.05 to 0.3 s of nearest, which would have been enough.

What rules it out is HEVC, three quarters of the library. Decoding only keyframes, ffmpeg's HEVC decoder hands some of them out in the wrong order. HEVC numbers frames modulo 256 and works out the full number from the frames before, which were skipped; where keyframes are more than about 5 seconds apart it can guess wrong. The times stay right, only the order is off, always two neighbours swapped. It happened in 11 of 12 HEVC episodes picked at random, for 7 to 29% of their keyframes. `fps` needs time order: on one episode 35 of 126 slots got the wrong frame, one of them 25 seconds off.

- `-flags low_delay`, `-flags2 +showall`, one thread and dropping non-keyframes in the demuxer don't change the order.
- `-skip_frame bidir` keeps the order but was 3.2 times slower, and the pictures came out grey and smeared: in x265 encodes, frames that are kept refer to B-frames that were skipped.
- Decoding every frame works, at 4.5 times the time on HEVC.

The same numbering also makes the decoder drop a few keyframes ("Duplicate POC"): 3 of 469 in one episode. A slot then gets the next nearest.

`fps=1/10:round=near` on its own is worse still: it takes the last frame that rounds to each tick, so a slot can show a frame from 5 seconds after it, and the last slot can go missing. Checked on a made-up clip whose brightness tells the time.

### Keyframes for TS and M2TS

The sorted times from the log are the file's keyframe list. For a file without one, it's stored in `media_keyframes`, which gives TS and M2TS files full-length playlists (`docs/streaming.md`). Checked on the MPEG-2 TS sample: the same 63 keyframes, at the same times, as ffprobe's packets. For HEVC in TS the dropped keyframes above would be missing from the list, which only makes a segment longer.

## The task

- The `trickplay` kind runs on a library, in the heavy lane: one heavy task at a time, waiting while something is being converted for playback and giving way to more important tasks between files, as thumbnails do (`docs/tasks.md`).
- Its work list is present video files linked to a movie, an episode or a folder video, without previews made from the file as it is now. `file_trickplay` records each file's size and mtime when it was done, and the layout (interval, frame size, columns, rows, frame count), or the error. A failed file is skipped until it changes or someone asks by hand, as with thumbnails.
- Newest files first, so what was just added gets previews first.
- A scan asks for a run on its root's library when there's work, after the index. A setting turns it off (`docs/metadata-storage.md`): Manage → General, **Make preview frames for scrubbing**, on by default.
- Sheets go to `trickplay/{file_id}/` in the data directory, written to a temporary folder and moved into place when the file is done, so a half-made set is never served. A new set for a changed file replaces the folder.

## The API

- Each version in the API gets `trickplay`: the interval, the frame's width and height, the columns and rows of a sheet, the frame count, and the sheets' URL with `{n}` for the sheet number. None until it's made. Players get it with the plan, as they get chapters.
- `GET /files/{id}/trickplay/{n}.jpg` serves a sheet. The URL ends in `?v=` and when the set was made, so a sheet can be cached for good. Any signed-in user, as with subtitles.
- To show the frame for time `t`: `i = round(t / interval)`, at most `frames - 1` (each frame is the keyframe nearest its slot), sheet `i / 100`, column `i % 10`, row `(i % 100) / 10`.

## The players

- **Web:** hovering or dragging the timeline shows the frame above the pointer, with the time under it, and the chapter name when there are chapters.
- **TV app:** holding left or right shows the frame above the timeline at the target, before the seek.
- **Android:** dragging the slider shows the frame above the thumb. Coil loads the sheet and the frame is drawn cropped from it.
- **Apple:** later, chapter images in `chapters.json` (`images`, with `image-category`, `pixel-width`, `pixel-height` and `url`). Apple wants a whole image per chapter, not a sheet, so it needs its own frames: one at each chapter's start, made in the same pass. Apple allows JPEG, PNG or TIFF there.

Not now: Roku's image media playlists (`EXT-X-IMAGE-STREAM-INF`), which put the same sheets in the HLS playlist. Only Roku reads them, and there's no Roku app.

## How others do it

- **Jellyfin** ([source](https://github.com/jellyfin/jellyfin), `MediaEncoder.cs`, `TrickplayManager.cs`, `TrickplayOptions.cs`): one ffmpeg run writes a JPEG per frame (`-qscale:v 4`), chosen with the `fps` filter, then Jellyfin lays them out in 10×10 sheets itself with SkiaSharp at quality 90. 10 seconds and 320 wide by default. Keyframes only is off by default, and when it's on and ffmpeg fails it tries again decoding everything. Sheets are served one by one and as a `tiles.m3u8` image playlist for Roku.
- **Plex** ([support article](https://support.plex.tv/articles/202197528-video-preview-thumbnails/), [hidden settings](https://support.plex.tv/articles/201105343-advanced-hidden-server-settings/)): BIF files (Roku's format: an index of times and offsets, then the JPEGs one after another), a frame every 2 seconds, keyframes only by default. Plex gives 10 to 50 MB per item and "10 minutes or more" for a film.

## Image format

Two episodes' full sheets, the same frames in every format, quality against the frames before encoding.

| Format | Per frame | PSNR | SSIM | Encoding a sheet |
|---|---|---|---|---|
| JPEG `-q:v 5` | 5.7 to 7.3 KB | 40.4 to 41.8 dB | 0.975 | 0.07 to 0.13 s |
| JPEG `-q:v 3` | 8.0 to 10.1 KB | 43.4 to 44.4 dB | 0.985 | 0.08 to 0.13 s |
| WebP 75 | 4.0 to 5.0 KB | 39.0 to 40.2 dB | 0.967 | 0.86 to 0.92 s |
| WebP 85 | 6.1 to 7.3 KB | 42.5 to 42.9 dB | 0.98 | 1.0 to 1.1 s |
| WebP lossless | 47 to 56 KB | 52.8 to 55.7 dB | 0.999 | 2.9 to 3.1 s |
| PNG | 57 to 67 KB | 48.6 to 48.8 dB | 0.999 | 2.8 to 6.4 s |
| PNG, 256 colours | 27 to 34 KB | 36.2 to 38.7 dB | 0.93 to 0.97 | 1.0 to 1.3 s |

- **WebP** at the same quality as JPEG `-q:v 5` (between 75 and 85) is 5 to 20% smaller, about 0.2 GB on the library, and takes 10 times as long to encode. Still small next to decoding: 8 seconds for a 2-hour film. Every player we plan reads WebP, but it isn't worth taking on for that.
- **PNG** is lossless, which a 320-wide preview doesn't need: 10 times the size, about 15 to 17 GB for the library. With 256 colours it's still 4 to 5 times JPEG and looks worse, with banding in gradients.

## Measurements

Dec 11 and 12, 2026, on this server's CPU (16 threads), one frame every 10 seconds at 320 wide.

The first 10 minutes of each file, decoding and scaling (and tone-mapping the HDR film), frames thrown away:

| File | Size | Every frame | Keyframes only | Keyframe gap (median) | Nearest keyframe off by (mean / max) |
|---|---|---|---|---|---|
| H.264, TV episode | 1920×1080 | 9.6 s (62×) | 3.6 s (165×) | 2.0 s | 0 / 0 s |
| HEVC, TV episode | 1920×1080 | 25.1 s (24×) | 5.6 s (108×) | 2.0 s | 1.2 / 5.2 s |
| HEVC, HDR film | 3828×2068 | 98.1 s (6×) | 14.4 s (42×) | 2.9 s | 0.8 / 1.9 s |
| AV1, TV episode | 1920×1080 | 49.6 s (12×) | 0.5 s (1300×) | 10.2 s | 2.3 / 5.0 s |

Whole files, keyframes only, every keyframe written as a JPEG and the nearest kept per slot (a prototype; the pipeline above has the same decoding):

| File | Length | Time | Keyframes → frames | Size | Off by (mean / max) |
|---|---|---|---|---|---|
| HEVC, TV episode | 21 min | 11.0 s | 466 → 126 | 754 KB | 1.2 / 5.9 s |
| H.264, TV episode | 42 min | 16.9 s | 1,267 → 254 | 1.8 MB | 0 / 0 s |
| AV1, TV episode | 21 min | 3.2 s | 127 → 129 | 1.0 MB | 2.7 / 5.1 s |
| HEVC, HDR film | 97 min | 145 s | 2,043 → 586 | 2.4 MB | 0.8 / 2.0 s |

A first prototype of the pipeline itself took 10.3 s for the HEVC episode, in line with that, but it assumed frames come in order; the one to build sorts them.

What it comes to, as an estimate from these samples: 360 frames per hour at 4 to 9 KB is 1.5 to 3 MB per hour of video, so about 2 GB for the library at `/mnt/big/media` (714 hours in 1,552 readable files). At 40 to 150 times real time, the whole library is somewhere between 5 and 18 hours of one task, once; after that only new files.

## Order of work

1. Done: the `file_trickplay` table, the task, the setting and the sheets on disk; keyframes for files without a list.
2. Done: `trickplay` on versions and the sheet route.
3. Done: scrub previews in the web player, then the TV app and Android (Android not yet tried on a device).
4. Apple's chapter images.
