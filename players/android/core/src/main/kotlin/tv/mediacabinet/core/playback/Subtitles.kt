package tv.mediacabinet.core.playback

import tv.mediacabinet.core.api.Choice
import tv.mediacabinet.core.api.PickedTracks
import tv.mediacabinet.core.api.PlayPlan
import java.util.Locale
import kotlin.math.abs

// Ports of web/src/core/subtitles.ts and tracks.ts, which are the reference.

/**
 * A subtitle: its time on screen in seconds of the file, and its text without
 * markup.
 */
data class Cue(val start: Double, val end: Double, val text: String)

private val TIMING = Regex("""(\d+:)?(\d+):(\d+)[.,](\d+)\s*-->\s*(\d+:)?(\d+):(\d+)[.,](\d+)""")

private fun seconds(hours: String, minutes: String, whole: String, fraction: String): Double {
    val hour = hours.trimEnd(':').toIntOrNull() ?: 0
    return hour * 3600 + minutes.toInt() * 60 + whole.toInt() + "0.$fraction".toDouble()
}

private val TAG = Regex("<[^>]*>")
private val LINE_BREAK = Regex("\r\n?")
private val BLANK_LINES = Regex("\n{2,}")

private fun plainText(lines: List<String>) = lines.joinToString("\n")
    .replace(TAG, "")
    .replace("&nbsp;", " ")
    .replace("&lt;", "<")
    .replace("&gt;", ">")
    .replace("&amp;", "&")
    .trim()

/** Reads WebVTT. Styling and positions are left out: cues are shown as plain text. */
fun parseVtt(vtt: String): List<Cue> {
    val cues = mutableListOf<Cue>()
    for (block in vtt.replace(LINE_BREAK, "\n").split(BLANK_LINES)) {
        val lines = block.split("\n")
        for ((i, line) in lines.withIndex()) {
            val timing = TIMING.find(line) ?: continue
            val g = timing.groupValues
            val text = plainText(lines.drop(i + 1))
            if (text.isNotEmpty()) {
                cues += Cue(seconds(g[1], g[2], g[3], g[4]), seconds(g[5], g[6], g[7], g[8]), text)
            }
            break
        }
    }
    return cues
}

/** What's on screen at this time. */
fun List<Cue>.textAt(time: Double): String =
    filter { it.start <= time && time < it.end }.joinToString("\n") { it.text }

/** The choice for no subtitles. Leaving them out asks for what was last picked. */
const val NO_SUBTITLES = "off"

/** The tracks that changed, to remember them; null when neither did. */
fun pickedTracks(from: Choice, to: Choice, forTitle: Boolean): PickedTracks? {
    val audio = to.audioStream.takeIf { it != from.audioStream }
    val subtitle = to.subtitle.takeIf { it != from.subtitle }
    if (audio == null && subtitle == null) {
        return null
    }
    return PickedTracks(audioStream = audio, forTitle = forTitle, subtitle = subtitle)
}

/**
 * Whether a change needs a new stream. Text subtitles are drawn over the video,
 * so only they can change without one; picture subtitles are burned in, both
 * when turning them on and when turning them off.
 */
fun needsNewStream(plan: PlayPlan, from: Choice, to: Choice): Boolean {
    val sameStream =
        to.fileId == from.fileId &&
            to.audioStream == from.audioStream &&
            to.maxHeight == from.maxHeight &&
            to.quality == from.quality &&
            to.audioQuality == from.audioQuality
    val track = plan.version.subtitles.firstOrNull { it.id == to.subtitle }
    val burning = plan.subtitles.any { it.url == null }
    return !sameStream || !(track?.text ?: true) || burning
}

/** The most subtitles can be moved either way, in milliseconds; the server's limit. */
const val MAX_SUBTITLE_DELAY_MS = 10 * 60 * 1000L

/** How far one press moves the subtitles. */
const val DELAY_STEP_MS = 100L

/** How subtitles are moved: `+1.5 s`, `−0.3 s`, or `0 s` when they aren't. */
fun delayLabel(ms: Long): String {
    val sign = when {
        ms > 0 -> "+"
        else -> "−"
    }
    return when (ms) {
        0L -> "0 s"
        else -> String.format(Locale.ROOT, "%s%.1f s", sign, abs(ms) / 1000.0)
    }
}

/** Where the chosen subtitles are, when they're drawn over the video. */
fun subtitleUrl(plan: PlayPlan, choice: Choice): String? =
    plan.subtitles.firstOrNull { it.id == choice.subtitle }?.url
