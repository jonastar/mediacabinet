package tv.mediacabinet.core.playback

import kotlin.math.roundToLong
import tv.mediacabinet.core.api.Trickplay

// The same rules as web/src/core/trickplay.ts.

/** Where the frame for a time is: which sheet, and the frame's box on it, in pixels. */
data class PreviewFrame(
    /** The sheet's server path. */
    val url: String,
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
)

/** The frame nearest [seconds] on the player's timeline. */
fun previewFrame(t: Trickplay, seconds: Double): PreviewFrame? {
    if (t.frames <= 0 || t.intervalSeconds <= 0 || !seconds.isFinite()) {
        return null
    }
    val i = (seconds / t.intervalSeconds).roundToLong().coerceIn(0, t.frames - 1)
    val perSheet = t.columns * t.rows
    val onSheet = i % perSheet
    return PreviewFrame(
        url = t.url.replace("{n}", (i / perSheet).toString()),
        x = ((onSheet % t.columns) * t.width).toInt(),
        y = ((onSheet / t.columns) * t.height).toInt(),
        width = t.width.toInt(),
        height = t.height.toInt(),
    )
}
