#!/usr/bin/env bash
# Generates video files for testing playback, into OUT_DIR, which must not exist:
#
#   scripts/make-playback-media.sh OUT_DIR
#
#   tv/       a series of ten-minute episodes with chapters, for seeking, resuming
#             and next up
#   movies/   real titles, to identify from recorded TMDB responses
#   samples/  30-second files, one per codec, HDR format, audio and subtitle case
#
# The picture shows its own time and frame number. Surround files play another tone
# on each channel. Not covered, as ffmpeg can't make them: Dolby Vision, Atmos and
# picture subtitles (PGS, VobSub).

set -euo pipefail
# Quietens the AV1 encoder, which ignores ffmpeg's log level.
export SVT_LOG=1

out=${1:?usage: make-playback-media.sh OUT_DIR}
if [[ -e "$out" ]]; then
    echo "$out exists" >&2
    exit 1
fi
mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT

ff() {
    ffmpeg -nostdin -hide_banner -loglevel error -y "$@"
}

video() {
    printf 'testsrc2=size=%s:rate=24:duration=%s' "${2:-854x480}" "${1:-30}"
}

x264=(-c:v libx264 -preset ultrafast -crf 28 -pix_fmt yuv420p)
aac=(-c:a aac -ac 2 -b:a 96k)

# ── tv/ ───────────────────────────────────────────────────────────────────

cat > "$tmp/chapters" <<'CHAPTERS'
;FFMETADATA1
[CHAPTER]
TIMEBASE=1/1
START=0
END=60
title=Intro
[CHAPTER]
TIMEBASE=1/1
START=60
END=540
title=Episode
[CHAPTER]
TIMEBASE=1/1
START=540
END=600
title=Credits
CHAPTERS

show="$out/tv/Test Patterns (2024)/Season 01"
mkdir -p "$show"
for n in 1 2 3; do
    ff -f lavfi -i "$(video 600 480x270)" \
        -f lavfi -i "sine=frequency=$((200 * n)):beep_factor=4:duration=600" \
        -i "$tmp/chapters" -map 0:v -map 1:a -map_metadata 2 \
        "${x264[@]}" -crf 34 -g 48 "${aac[@]}" -metadata:s:a:0 language=eng \
        "$show/Test Patterns - S01E0$n.mkv"
done

# Real series: what TMDB makes of them, rather than the files, is the point.
# $1 path, $2 tone. Five seconds, each its own content.
short() {
    mkdir -p "$(dirname "$out/$1")"
    ff -f lavfi -i "$(video 5 640x360)" -f lavfi -i "sine=frequency=$2:duration=5" \
        "${x264[@]}" "${aac[@]}" -metadata:s:a:0 language=eng "$out/$1"
}
short "tv/Pioneer One (2010)/Season 01/Pioneer One - S01E01.mkv" 310
short "tv/Pioneer One (2010)/Season 01/Pioneer One - S01E02.mkv" 320
short "tv/Cowboy Bebop (1998)/Season 01/Cowboy Bebop - S01E01.mkv" 330
short "tv/Cowboy Bebop (1998)/Season 01/Cowboy Bebop - S01E02.mkv" 340

# ── movies/ ───────────────────────────────────────────────────────────────

short "movies/Big Buck Bunny (2008)/Big Buck Bunny (2008).mkv" 410
short "movies/Sintel (2010)/Sintel (2010).mkv" 420
short "movies/Tears of Steel (2012)/Tears of Steel (2012).mkv" 430

# ── samples/ ──────────────────────────────────────────────────────────────

tone=500
# $1: path under samples/. The rest: ffmpeg output options. Stereo AAC unless they
# say otherwise; $size changes the picture's.
sample() {
    local path=$out/samples/$1
    shift
    mkdir -p "$(dirname "$path")"
    tone=$((tone + 10))
    ff -f lavfi -i "$(video 30 "${size:-854x480}")" \
        -f lavfi -i "sine=frequency=$tone:duration=30" "${aac[@]}" "$@" "$path"
}

x265() {
    printf -- '-c:v\nlibx265\n-preset\nultrafast\n-x265-params\nlog-level=error%s\n' "${1:-}"
}
mapfile -t hevc < <(x265)
mapfile -t hdr10 < <(x265 ":hdr10=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,1):max-cll=1000,400")
mapfile -t hlg < <(x265 ":colorprim=bt2020:transfer=arib-std-b67:colormatrix=bt2020nc")
bt2020=(-pix_fmt yuv420p10le -color_primaries bt2020 -colorspace bt2020nc)

sample "Video/H.264 8-bit.mp4" "${x264[@]}" -movflags +faststart
sample "Video/H.264 10-bit.mkv" -c:v libx264 -preset ultrafast -pix_fmt yuv420p10le
sample "Video/HEVC 8-bit hvc1.mp4" "${hevc[@]}" -pix_fmt yuv420p -tag:v hvc1
sample "Video/HEVC 10-bit.mkv" "${hevc[@]}" -pix_fmt yuv420p10le
sample "Video/HEVC HDR10.mkv" "${hdr10[@]}" "${bt2020[@]}" -color_trc smpte2084
sample "Video/HEVC HLG.mkv" "${hlg[@]}" "${bt2020[@]}" -color_trc arib-std-b67
sample "Video/AV1.mkv" -c:v libsvtav1 -preset 11 -pix_fmt yuv420p
sample "Video/VP9 Opus.webm" -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -b:v 1M -c:a libopus
size=720x576 sample "Video/MPEG-2 interlaced.ts" -c:v mpeg2video -b:v 4M -flags +ildct+ilme -top 1 -r 25
size=720x576 sample "Video/Anamorphic 16x9.mkv" "${x264[@]}" -vf setsar=64/45
size=720x1280 sample "Video/Portrait.mp4" "${x264[@]}"
size=640x480 sample "Video/4x3.mkv" "${x264[@]}"

sample "Audio/MP3.mkv" "${x264[@]}" -c:a libmp3lame
sample "Audio/FLAC.mkv" "${x264[@]}" -c:a flac
sample "Audio/Opus.mkv" "${x264[@]}" -c:a libopus

# $1: name, then audio options. One tone per channel, in the order FL FR FC LFE BL BR.
surround() {
    local path=$out/samples/Audio/$1.mkv
    shift
    local expr="sin(440*2*PI*t)/8|sin(550*2*PI*t)/8|sin(660*2*PI*t)/8|sin(60*2*PI*t)/4"
    expr+="|sin(770*2*PI*t)/8|sin(880*2*PI*t)/8"
    ff -f lavfi -i "$(video 30)" -f lavfi -i "aevalsrc=exprs='$expr':c=5.1:d=30:s=48000" \
        "${x264[@]}" "$@" "$path"
}
surround "AC-3 5.1" -c:a ac3
surround "E-AC-3 5.1" -c:a eac3
surround "AAC 5.1" -c:a aac
surround "FLAC 5.1" -c:a flac
surround "DTS 5.1" -c:a dca -strict -2 -channel_layout "5.1(side)"
surround "TrueHD 5.1" -c:a truehd -strict -2 -channel_layout "5.1(side)"

ff -f lavfi -i "$(video 30)" -f lavfi -i "sine=frequency=300:duration=30" \
    -f lavfi -i "sine=frequency=600:duration=30" -f lavfi -i "sine=frequency=900:duration=30" \
    -map 0 -map 1 -map 2 -map 3 "${x264[@]}" "${aac[@]}" \
    -metadata:s:a:0 language=jpn -metadata:s:a:1 language=eng \
    -metadata:s:a:2 language=eng -metadata:s:a:2 title=Commentary \
    -disposition:a:0 default -disposition:a:1 0 -disposition:a:2 comment \
    "$out/samples/Audio/Three tracks.mkv"

# A line every three seconds, saying which one it is. $1: what to call them.
lines() {
    local i
    for i in {0..9}; do
        printf '%d\n00:00:%02d,000 --> 00:00:%02d,500\n%s, line %d\n\n' \
            $((i + 1)) $((i * 3)) $((i * 3 + 2)) "$1" $((i + 1))
    done
}
lines English > "$tmp/en.srt"
lines Français > "$tmp/fr.srt"
lines Forced > "$tmp/forced.srt"
sub="$out/samples/Subtitles"
mkdir -p "$sub"
ff -f lavfi -i "$(video 30)" -f lavfi -i "sine=frequency=350:duration=30" \
    -i "$tmp/en.srt" -i "$tmp/fr.srt" -i "$tmp/forced.srt" \
    -map 0 -map 1 -map 2 -map 3 -map 4 "${x264[@]}" "${aac[@]}" -c:s srt \
    -metadata:s:s:0 language=eng -metadata:s:s:1 language=fra -metadata:s:s:2 language=eng \
    -disposition:s:0 default -disposition:s:2 forced "$sub/SRT and forced.mkv"
ff -f lavfi -i "$(video 30)" -f lavfi -i "sine=frequency=360:duration=30" -i "$tmp/en.srt" \
    -map 0 -map 1 -map 2 "${x264[@]}" "${aac[@]}" -c:s ass "$sub/ASS.mkv"
ff -f lavfi -i "$(video 30)" -f lavfi -i "sine=frequency=370:duration=30" -i "$tmp/en.srt" \
    -map 0 -map 1 -map 2 "${x264[@]}" "${aac[@]}" -c:s mov_text "$sub/MP4 text.mp4"
sample "Subtitles/External.mp4" "${x264[@]}"
cp "$tmp/en.srt" "$sub/External.en.srt"
cp "$tmp/fr.srt" "$sub/External.fr.srt"

echo "Wrote $(find "$out" -type f | wc -l) files ($(du -sh "$out" | cut -f1)) to $out"
