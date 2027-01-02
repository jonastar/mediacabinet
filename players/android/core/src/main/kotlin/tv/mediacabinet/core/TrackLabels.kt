package tv.mediacabinet.core

import java.util.Locale
import tv.mediacabinet.core.api.AudioTrack
import tv.mediacabinet.core.api.Choice
import tv.mediacabinet.core.api.PlayPlan
import tv.mediacabinet.core.api.SubtitleTrack
import tv.mediacabinet.core.api.Version

// Ports of web/src/core/labels.ts and trackLabels.ts, which are the reference.

private val CODECS = mapOf(
    "aac" to "AAC",
    "ac3" to "Dolby Digital",
    "eac3" to "Dolby Digital+",
    "truehd" to "TrueHD",
    "dts" to "DTS",
    "flac" to "FLAC",
    "opus" to "Opus",
    "mp3" to "MP3",
    "subrip" to "SRT",
    "srt" to "SRT",
    "ass" to "ASS",
    "ssa" to "SSA",
    "webvtt" to "WebVTT",
    "vtt" to "WebVTT",
    "mov_text" to "Text",
    "hdmv_pgs_subtitle" to "PGS",
    "dvd_subtitle" to "DVD",
    "hevc" to "HEVC",
    "h264" to "H.264",
    "av1" to "AV1",
    "vp9" to "VP9",
)

fun codecName(codec: String?): String? = codec?.let { CODECS[it] ?: it.uppercase() }

fun channelLayout(channels: Long?): String? = when (channels) {
    null, 0L -> null
    1L -> "Mono"
    2L -> "Stereo"
    6L -> "5.1"
    8L -> "7.1"
    else -> "$channels ch"
}

/** `eng` → `English`; unknown codes as they are. */
fun language(code: String?): String? {
    if (code.isNullOrEmpty() || code == "und") {
        return null
    }
    val name = Locale.forLanguageTag(code).getDisplayLanguage(Locale.getDefault())
    return name.takeIf { it.isNotEmpty() && !it.equals(code, ignoreCase = true) } ?: code
}

fun bytes(n: Long): String = when {
    n >= 1_000_000_000_000 -> String.format(Locale.ROOT, "%.1f TB", n / 1e12)
    n >= 1_000_000_000 -> String.format(Locale.ROOT, "%.1f GB", n / 1e9)
    n >= 1_000_000 -> "${Math.round(n / 1e6)} MB"
    else -> "${maxOf(1, Math.round(n / 1e3))} KB"
}

fun versionLabel(v: Version): String = listOfNotNull(
    resolution(v.height, v.width),
    v.hdrFormat?.uppercase()?.replace('_', ' '),
    codecName(v.videoCodec),
    bytes(v.size),
).joinToString(" · ")

fun audioName(track: AudioTrack, i: Int): String = language(track.language) ?: "Track ${i + 1}"

fun subtitleName(track: SubtitleTrack, i: Int): String = language(track.language) ?: "Track ${i + 1}"

/**
 * The audio chip's text: the track playing, e.g. `English Stereo`, with the
 * channels sent, so 5.1 converted to stereo says Stereo.
 */
fun audioLabel(plan: PlayPlan): String {
    val audio = plan.version.audio
    val i = audio.indexOfFirst { it.index == plan.audioStream }
    if (i < 0) {
        return audio.firstOrNull()?.let { audioName(it, 0) } ?: "No audio"
    }
    val channels = plan.output?.audioChannels ?: audio[i].channels
    return listOfNotNull(audioName(audio[i], i), channelLayout(channels)).joinToString(" ")
}

/** The checkbox that keeps the audio and subtitles for this title only. */
fun rememberLabel(plan: PlayPlan): String = when (plan.context.kind) {
    "episode" -> "Remember for this show"
    "movie" -> "Remember for this movie"
    else -> "Remember for this video"
}

/** The subtitles chip's text: the track shown, or `Off`. */
fun subtitlesLabel(plan: PlayPlan, choice: Choice): String {
    val subs = plan.version.subtitles
    val i = subs.indexOfFirst { it.id == choice.subtitle }
    return when {
        i >= 0 -> subtitleName(subs[i], i)
        else -> "Off"
    }
}

/** The quality picked, e.g. `Original · 1080p` or `720p · 4 Mbps`. */
fun qualityLabel(plan: PlayPlan): String {
    val picked = plan.qualities.firstOrNull { it.id == plan.quality }
    if (picked != null && picked.id != "original") {
        return picked.label
    }
    val own = resolution(plan.version.height, plan.version.width)
    return own?.let { "Original · $it" } ?: "Original"
}
