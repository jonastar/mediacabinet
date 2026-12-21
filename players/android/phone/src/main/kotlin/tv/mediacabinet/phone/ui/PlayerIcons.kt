package tv.mediacabinet.phone.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/**
 * The player's icons, drawn on the same 20-unit grid as the TV app's
 * (`players/web/src/icons.tsx`), so every player looks the same.
 */
private class IconPaths {
    val parts = mutableListOf<Pair<String, Boolean>>()

    fun stroke(d: String) {
        parts += d to false
    }

    fun fill(d: String) {
        parts += d to true
    }
}

private fun icon(name: String, width: Float = 1.8f, draw: IconPaths.() -> Unit): ImageVector {
    val paths = IconPaths().apply(draw)
    return ImageVector.Builder(name, 24.dp, 24.dp, 20f, 20f).apply {
        for ((d, filled) in paths.parts) {
            when {
                filled -> addPath(addPathNodes(d), fill = SolidColor(Color.White))
                else -> addPath(
                    addPathNodes(d),
                    stroke = SolidColor(Color.White),
                    strokeLineWidth = width,
                    strokeLineCap = StrokeCap.Round,
                    strokeLineJoin = StrokeJoin.Round,
                )
            }
        }
    }.build()
}

object PlayerIcons {
    val Back = icon("Back", 2f) { stroke("M12.5 4.5L7 10l5.5 5.5") }
    val Play = icon("Play") { fill("M5.5 3.5l11 6.5-11 6.5z") }
    val Pause = icon("Pause") {
        fill("M6 4h2.4a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z")
        fill("M12.6 4H15a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-2.4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z")
    }
    val SkipBack = icon("SkipBack", 1.5f) { stroke("M4.2 7.5A6.5 6.5 0 1 1 3.5 10M4 3.8v3.9h3.9") }
    val SkipForward = icon("SkipForward", 1.5f) { stroke("M15.8 7.5A6.5 6.5 0 1 0 16.5 10M16 3.8v3.9h-3.9") }
    val PreviousChapter = icon("PreviousChapter") {
        fill("M15 4.5l-8 5.5 8 5.5z")
        stroke("M4.5 4.5v11")
    }
    val NextChapter = icon("NextChapter") {
        fill("M5 4.5l8 5.5-8 5.5z")
        stroke("M15.5 4.5v11")
    }
    val NextEpisode = icon("NextEpisode") { fill("M3.5 5l6 5-6 5zM10.5 5l6 5-6 5z") }
    val ChevronUp = icon("ChevronUp", 2f) { stroke("M5 12.5l5-5 5 5") }
    val Audio = icon("Audio") { stroke("M4 8v4M7.3 5v10M10.6 7v6M13.9 4v12M17 8.5v3") }
    val Captions = icon("Captions", 1.7f) {
        stroke("M4.5 4.5h11a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z")
        stroke("M5.5 11.5h3.5M11 11.5h3.5M5.5 8.5h9")
    }
    val Check = icon("Check", 2.2f) { stroke("M4.5 10.5l3.5 3.5 7.5-8") }
    val Alert = icon("Alert", 1.6f) {
        stroke("M10 2.5a7.5 7.5 0 1 0 0 15a7.5 7.5 0 1 0 0-15z")
        stroke("M10 6v5M10 13.8v.01")
    }
}
