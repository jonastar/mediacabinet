package tv.mediacabinet.tv.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/**
 * Line icons on the same 20-unit grid as the TV app's (`players/web/src/icons.tsx`),
 * so every TV looks the same. Circles and rectangles are written as paths.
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

private fun icon(name: String, width: Float = 1.7f, draw: IconPaths.() -> Unit): ImageVector {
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

object TvIcons {
    val Back = icon("Back", 2f) { stroke("M12.5 4.5L7 10l5.5 5.5") }
    val Home = icon("Home") { stroke("M3 9.5L10 3.5l7 6V17h-5v-4.5H8V17H3z") }
    val Search = icon("Search") {
        stroke("M9 3.5a5.5 5.5 0 1 0 0 11a5.5 5.5 0 1 0 0-11z")
        stroke("M13 13l4 4")
    }
    val Movies = icon("Movies") {
        stroke("M5 3h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z")
        stroke("M7 3v14M13 3v14M3 7h4M3 13h4M13 7h4M13 13h4")
    }
    val Tv = icon("Tv") {
        stroke("M4.5 5h11a2 2 0 0 1 2 2v6.5a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z")
        stroke("M7 2.5l3 2.5 3-2.5M7 18h6")
    }
    val Folder = icon("Folder") { stroke("M2.5 6V15.5h15V7.5H9.5L8 5.5H3z") }
    val Gear = icon("Gear") {
        stroke(
            "M15.8 7.82l2.01.43v3.5l-2.01.43-.15.38 1.11 1.73-2.47 2.47-1.73-1.11-.38.15-.43 2.01h-3.5l-.43-2.01-.38-.15-1.73 1.11-2.47-2.47 1.11-1.73-.15-.38-2.01-.43v-3.5l2.01-.43.15-.38-1.11-1.73 2.47-2.47 1.73 1.11.38-.15.43-2.01h3.5l.43 2.01.38.15 1.73-1.11 2.47 2.47-1.11 1.73z",
        )
        stroke("M10 7.4a2.6 2.6 0 1 0 0 5.2a2.6 2.6 0 1 0 0-5.2z")
    }
    val SignOut = icon("SignOut") {
        stroke("M8 3.5H5a1.5 1.5 0 0 0-1.5 1.5v10A1.5 1.5 0 0 0 5 16.5h3M12.5 6.5L16 10l-3.5 3.5M16 10H8")
    }

    /** The icon for a library, by its kind, as in the web UI's sidebar. */
    fun library(kind: String): ImageVector = when (kind) {
        "movies" -> Movies
        "folders" -> Folder
        else -> Tv
    }

    // The player's controls.
    val Play = icon("Play") { fill("M5.5 3.5l11 6.5-11 6.5z") }
    val Pause = icon("Pause") {
        fill("M6 4h2.4a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z")
        fill("M12.6 4H15a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-2.4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z")
    }
    val SkipBack = icon("SkipBack", 1.5f) { stroke("M4.2 7.5A6.5 6.5 0 1 1 3.5 10M4 3.8v3.9h3.9") }
    val SkipForward = icon("SkipForward", 1.5f) { stroke("M15.8 7.5A6.5 6.5 0 1 0 16.5 10M16 3.8v3.9h-3.9") }
    val PreviousChapter = icon("PreviousChapter", 1.8f) {
        fill("M15 4.5l-8 5.5 8 5.5z")
        stroke("M4.5 4.5v11")
    }
    val NextChapter = icon("NextChapter", 1.8f) {
        fill("M5 4.5l8 5.5-8 5.5z")
        stroke("M15.5 4.5v11")
    }
    val NextEpisode = icon("NextEpisode") { fill("M3.5 5l6 5-6 5zM10.5 5l6 5-6 5z") }
    val ChevronUp = icon("ChevronUp", 2f) { stroke("M5 12.5l5-5 5 5") }
    val Audio = icon("Audio", 1.8f) { stroke("M4 8v4M7.3 5v10M10.6 7v6M13.9 4v12M17 8.5v3") }
    val Captions = icon("Captions") {
        stroke("M4.5 4.5h11a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z")
        stroke("M5.5 11.5h3.5M11 11.5h3.5M5.5 8.5h9")
    }
    val Check = icon("Check", 2.2f) { stroke("M4.5 10.5l3.5 3.5 7.5-8") }
    val Alert = icon("Alert", 1.6f) {
        stroke("M10 2.5a7.5 7.5 0 1 0 0 15a7.5 7.5 0 1 0 0-15z")
        stroke("M10 6v5M10 13.8v.01")
    }
}
