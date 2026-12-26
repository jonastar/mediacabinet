# Transcoding qualities

Nov 30, 2026 · Jonas

Named quality presets in place of a bare `max_height`; a benchmark that measures which of them the server keeps up with; HDR handled by the cheapest path that still looks right; and audio that follows the video preset. Status: presets, `hdr_formats` as "plays correctly" (per-device checks still to do), the benchmark, hardware found by trying it, with GPU tone mapping and decoding, and audio but for the downmix, are built (`crates/core/src/playback.rs`, `crates/core/src/benchmark.rs`, `crates/server/src/transcode.rs`); the rest is design.

## Why

A 4K HDR movie on an SDR screen is transcoded at 16 fps: software decode, then software tone mapping in 32-bit float at full 4K (`TONEMAP` in `crates/core/src/playback.rs`). Playback needs 24. A hardware encoder doesn't help, since the tone mapping is the slow part. Today nothing knows this ahead of time, so the player stalls.

## Measurements

Nov 2026, 16 cores, RTX 2070 Super, Debian ffmpeg 7.1. A 20 s 4K HEVC 10-bit HDR10 test pattern, which decodes more easily than a real film:

| Pipeline | fps |
| --- | --- |
| Current tone mapping, 4K out, libx264 | 16 |
| Current tone mapping, 4K out, NVENC | 17 |
| Current tone mapping, 1080p out, NVENC | 49 |
| Software decode only | 150 |
| CUDA decode only | 111 |
| libplacebo (Vulkan), software decode, 4K out, NVENC | 65 |
| libplacebo, Vulkan decode, 4K out, NVENC | 82 |
| libplacebo, Vulkan decode, 4K out, libx264 | 42 |
| libplacebo, Vulkan decode, 1080p out, NVENC | 154 |

`tonemap_opencl` found no OpenCL device on this machine.

The same clip with jellyfin-ffmpeg 8.1, the build the image and release archives ship:

| Pipeline | 4K out | 1080p out |
| --- | --- | --- |
| zscale, x264 | 17 fps | 50 fps |
| tonemapx (SIMD, CPU), x264 | 30 fps | 89 fps |
| tonemapx, NVENC | 80 fps | 97 fps |
| libplacebo, Vulkan decode, NVENC | 79 fps | 164 fps |

## Presets

| Id | Output | Video cap | Audio |
| --- | --- | --- | --- |
| `original` | The file, sent directly or repackaged | — | Copied when the client plays it |
| `2160p` | 2160p | 20 Mbps | Copied, 5.1 at 640 kbps, or stereo at 192 kbps |
| `1080p_high` | 1080p | 12 Mbps | Copied, 5.1 at 640 kbps, or stereo at 192 kbps |
| `1080p` | 1080p | 8 Mbps | Copied, 5.1 at 640 kbps, or stereo at 192 kbps |
| `720p` | 720p | 4 Mbps | Stereo, 160 kbps |
| `480p` | 480p | 1.5 Mbps | Stereo, 128 kbps |

- The two 1080p rungs are for remote viewing, where bandwidth is the limit, not the server.
- A preset is a box (3840×2160, 1920×1080, 1280×720, 854×480): the video is fitted inside it and never scaled up, so a 3840×1600 film at 1080p is 1920×800. For portrait video the box is turned on its side, so a phone's 1080×1920 is 1080p.
- The menu offers a preset only when it makes the file smaller: a smaller box, or the file's own box at a lower bitrate than the file's average. A preset that wouldn't (sent by an older client, or kept when switching version) counts as `original`, so it never raises the bitrate.
- `original` that has to be converted anyway (codec, HDR, burned subtitles) uses the best preset of the file's own box.
- `Choice` gains `quality`. `max_height` keeps working (API changes are additive) and maps to the highest preset at or under it.
- No `quality` means automatic: the original, unless it has to be converted and the server can't keep up, when it steps down to the best preset that does (`decide_within`), with "This server can't convert it any better in real time." among the reasons. A quality picked, `original` included, is played as picked. Later, the client's bandwidth also limits it, from the player's measured download rate, as Plex and Jellyfin do.
- The player's quality menu (`qualities` on the play response) lists the presets. One the server can't sustain for this file has `unavailable`, e.g. "This server converts 4K HDR to 4K at 0.8× real time, too slow to play smoothly.": the web player shows it disabled with that as its title, and the TV app leaves it out, as the remote would stop on a disabled option.

## HDR on an SDR screen

In order, for HDR video on a client whose screen doesn't show it:

1. **Send it as it is** when the client decodes the codec and lists the format in `hdr_formats`. `hdr_formats` now means "HDR formats this client plays correctly": shown as HDR, or converted to SDR by the client itself. The field and `decide()` stay as they are; only its meaning and what each player sends change, as Jellyfin does with its per-client video range types. The web player (and the TV app, which shares its detection) sends `hdr10` and `hlg` on an SDR screen with an HEVC or AV1 decoder, except in Firefox; Android from Android 13, with a hardware Main 10 decoder. Dolby Vision still needs a screen for it.
2. **Tone map on the GPU** with libplacebo (Vulkan: NVIDIA, AMD, Intel), when the self-test passes. The `bt.2390` curve, with peak detection and gamut mapping (saturated BT.2020 colours are mapped into BT.709 rather than clipped). See GPU filters.
3. **Encode 10-bit HEVC with the HDR tags kept** (`hevc_nvenc`, `hevc_vaapi`, main10), when the client tone maps itself but can't decode the source codec (AV1 for example).
4. **Tone map on the CPU** at the highest preset that keeps up: with jellyfin-ffmpeg's `tonemapx` where ffmpeg has it, otherwise `zscale`.
5. **Skip tone mapping, for HLG only.** HLG is meant to look acceptable on SDR screens. HDR10 without tone mapping looks dim, grey and washed out (SDR white sits around half the PQ signal, BT.2020 colours read as BT.709), so it's never sent that way.

Which formats each player declares is settled by playing the HDR10 and HLG test samples (`scripts/make-playback-media.sh`) on it: a player that declares a format but converts it badly can't be fixed from the server. Expected, to be confirmed: Safari and Chrome on macOS and Windows do; Firefox doesn't; Android 13+ converts HDR video for SDR screens when it composes the screen; TVs that play HDR show it anyway. A player found wrong gets its detection narrowed (`web/src/core/caps.ts`, `players/android/…/playback/Caps.kt`).

Tone mapping in our own players isn't practical on the web: the browser converts the frame before a canvas or WebGL can read it.

## Finding the hardware

At startup (`Transcoder::new` in `crates/server/src/transcode.rs`), each part is tried with a short self-test, and what fails falls back to the CPU:

- **Encoder** (`CABINET_HWACCEL`, default `auto`): NVENC if `/dev/nvidia0` exists, Quick Sync if there's a render node, then VA-API on each `/dev/dri/renderD*`; the first that encodes a moment of test picture is used. Elsewhere than Linux, NVENC and Quick Sync are tried. A GPU not passed into a container simply isn't found.
- **Tone mapper** (`CABINET_TONEMAP`, default `auto`): libplacebo, if it tone-maps a moment of HDR test picture on a real GPU. ffmpeg names the Vulkan device it picks, and one emulated on the CPU (llvmpipe, `(software)`) is passed over, being slower than the CPU's own tone mapper. Otherwise `tonemapx` if ffmpeg has it, otherwise `zscale`. Separate from the encoder: a GPU can tone map while the encode stays in software.
- **GPU decoding**, with libplacebo: a moment of H.264, HEVC (10-bit), AV1 and VP9 (10-bit) is made with ffmpeg's software encoders, and each the GPU decodes cleanly is decoded there (`-hwaccel vulkan`), so frames go to the GPU once and come back once; libplacebo scales them too (`w`, `h`). The RTX 2070 here decodes H.264, HEVC and VP9 but not AV1, which ffmpeg reports as errors while still writing an empty segment, rather than falling back. Video with picture subtitles is decoded on the CPU, where they're drawn.

Each part can also be picked in Manage → Transcoding (`PUT /api/transcoding`, saved in `server_setting`, migration 0029): the encoder, the tone mapper, and whether to decode on the GPU. Picking one runs its self-test first; if it fails, nothing is saved and the error from ffmpeg is shown (`detect` with `strict`). Otherwise new streams use it straight away, streams already running keep what they started with, and speeds not yet measured with it are measured. `CABINET_HWACCEL` and `CABINET_TONEMAP`, when set (`auto` included), win, and the page shows them read-only.

Each stream tries what it can (`Accel::ladder`): everything found, then without GPU decoding, then all on the CPU. A stream whose ffmpeg ends before its first segment, or has already failed by then, is started again with the next. A codec the GPU failed to decode is remembered until the server restarts. Manage → Transcoding shows what was found, and the stats panel what each stream uses.

Measured end to end on the test server with this: 4K HDR to 4K at 4.8× real time (0.8× all on the CPU), and the AV1 clip, decoded on the CPU and tone-mapped on the GPU, at 2.4×.

- Known: NVENC at 4K takes about 3.5 s to its first segment (1.9 s at 1080p), from NVENC itself rather than tone mapping; its low-latency options didn't help.
- The image's ffmpeg finds NVIDIA's Vulkan through the container toolkit (with the `graphics` capability); Intel and AMD need `mesa-vulkan-drivers` in the image, which it doesn't have yet.
- Later, if it measures worthwhile: map Vulkan frames to CUDA or VAAPI to skip the download before a hardware encoder.

## Benchmark

- The `transcode_benchmark` task, on the whole server, in the heavy lane (one at a time, waiting while anything plays converted). It runs the real playback command (`hls_args`) on 12 seconds from a quarter of the way into **a library file of each kind**: 4K or 1080p, HDR or not (`source_class`). The longest of each, so most likely a film, of at least 15 seconds. Smaller files aren't measured: any server keeps up with them. A kind the library doesn't have isn't measured either, until it does.
- It measures the preset the original would be converted at and each the file can be converted down to. The result is how many seconds of video ffmpeg made per second once it got going (from `-progress`), for example "4K HDR → 1080p: 2.3×". A preset counts as sustained at 1.3× or more (`SUSTAINED_SPEED`), which leaves headroom for seeking and a busy disk. A run stops after 45 seconds and counts what it got.
- Results are in `transcode_speed` (migration 0028), one row per kind and preset, with what they depend on: ffmpeg's version line, the encoder, the tone mapper and the codecs decoded on the GPU (`Accel::describe`). Rows with another fingerprint are stale and ignored. Measuring goes down the same ladder as playback.
- It runs at startup when the library has a kind of file not measured with this fingerprint, when playback first converts such a kind (once per kind while the server runs), and from "Test performance" in Manage → Transcoding (`GET /api/transcoding`), which shows the table. Until a kind is measured, every quality is offered for it.
- Measured on this machine with software encoding (Nov 2026): 4K HDR → 4K 0.8×, → 1080p 2.3×, → 720p 3.8×, → 480p 4.9×. So a 4K HDR film on a client that needs it converted starts at 1080p.
- Not yet: AV1 sources, which decode more slowly in software than HEVC, aren't a kind of their own.
- Later: the same numbers as a budget across streams. Two 1080p tone-mapped streams at 2.0× each use the whole server, so a third would start at a lower preset.

## Audio

Converting audio costs almost no CPU, so it isn't benchmarked. `decide_audio` in `playback.rs` picks, in this order:

- **As it is**, when the client plays the codec and the file is played directly, or HLS can carry it (AAC, MP3, AC-3, E-AC-3, FLAC, Opus). DTS and TrueHD only arrive untouched when played directly.
- **5.1 at 640 kbps** for a track with more than two channels, on a client that plays E-AC-3 or else AC-3, and takes six channels. 7.1 becomes 5.1, and Atmos is lost.
- **Stereo AAC** otherwise, at 192 kbps or the preset's rate.

A video preset picked by the viewer changes the audio too: lossless and DTS tracks are converted, and at 720p and below everything with more than two channels becomes stereo. When the server steps down by itself because it can't keep up, the audio is left alone, as the connection isn't the problem.

**Audio quality** (`audio_quality` in the choice, `audio_qualities` in the plan) is the viewer's own pick, in the audio menu: Original, 5.1 or Stereo, listing only what makes the track smaller. It wins over the video preset, and turns direct play into repackaging. The **Stereo** setting per device sets `max_audio_channels` to 2.

If converted 5.1 doesn't play, the player gives up E-AC-3, then AC-3, and gets stereo AAC (`docs/clients.md`).

### Later

- **Downmixing** to stereo uses ffmpeg's `-ac 2`. The RFC 7845 matrix was the plan, but it doesn't make dialogue clearer: measured with test tones, the centre is as far below the front channels (3 dB) as with ffmpeg's, 3 dB lower against the surrounds, and it adds the LFE. A mix of our own that raises the centre, with a limiter (loud 5.1 can peak 6 dB over full scale), should be judged by ear.
- **Direct play can need more than the connection has:** a lossless track alone is often several Mbps. For now the viewer picks a lower audio or video quality. Automatic quality (item 6 below) should lower the audio before it converts the video, as that costs almost nothing. The scan doesn't store audio bitrates, which this needs.
- **DTS and TrueHD copied into fMP4** on Android, so they survive when the video is converted. MP4 can hold both, but they aren't standard in HLS; try whether Media3 plays them, with a receiver.
- 5.1 AAC for clients without E-AC-3 or AC-3, 7.1, Night mode (dynamic range compression), and loudness levelling measured by a task, as Plex does.

## Output codec (later)

Not started; noted so the design is in one place. Everything converted is H.264 today: every client plays it, and every encoder makes it.

- **Only matters when bandwidth is the limit.** At home H.264 at 20 Mbps costs nothing; away, on a weak upload or mobile data, the same picture in fewer bits is the gain. So the codec is picked together with the bitrate (item 6 below): the best picture that fits the connection.
- **HEVC first.** `hevc_nvenc`, `hevc_qsv` and `hevc_vaapi` run about as fast as their H.264 versions, for roughly 30–40% less bitrate. It also carries 10-bit HDR, so a 4K HDR file can go to an HDR TV smaller with its HDR kept and no tone mapping. Plays on Android, TVs, Safari, and Chrome where the GPU decodes it; Firefox is patchy.
- **AV1 only where it's cheap to make and to play.** About half the bitrate of H.264, but encoding is only realistic on recent GPUs (RTX 40-series, Intel Arc, AMD RDNA3 and newer); SVT-AV1 keeps up at 1080p on a strong CPU, not at 4K. Desktop browsers decode it in software, but many phones and TVs have no hardware decoder, so it won't play or drains the battery. An option for tight bandwidth when both ends handle it, not a default.
- **Picked from the client's codecs.** Clients already send the codecs they play; the server picks the best one it can encode fast enough. A codec that then fails to play is remembered like other failures, and the stream steps down to the next.
- **Fits what's there.** `hevc_*` and `av1_*` encoders get the same startup self-test as the H.264 ones; presets get a bitrate factor per codec (about ×0.65 for HEVC, ×0.5 for AV1); speeds are measured per output codec, only for those the encoder makes, so the benchmark takes longer.

## Order of work

1. Presets in `decide()` and the player menus, with `max_height` mapped onto them.
2. `hdr_formats` as "plays correctly", and the per-client check of the HDR samples.
3. Benchmark task, stored results, disabled presets, Manage → Transcoding. Neither Plex nor Jellyfin measures this, and a stall is what users get without it.
4. Hardware found by trying it; libplacebo tone mapping and Vulkan decode, with self-tests and a per-stream fallback.
5. Audio: 5.1 conversion, audio quality, rate by preset and the Stereo option (built); a better stereo downmix.
6. Automatic quality by the client's bandwidth.
7. 10-bit HEVC output for clients that tone map but can't decode the source.
8. HEVC output to save bandwidth, then AV1 where the encoder makes it in hardware (Output codec, above).

