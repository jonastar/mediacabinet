package tv.mediacabinet.core

import tv.mediacabinet.core.api.ContinueItem
import tv.mediacabinet.core.api.EpisodeNumber
import tv.mediacabinet.core.api.NumberStyle
import tv.mediacabinet.core.api.ServerInfo
import kotlin.math.min
import kotlin.math.roundToInt

// Ports of web/src/core/episode.ts and progress.ts, which are the reference.

private fun pad(n: Long) = n.toString().padStart(2, '0')

/** `S01E03`, `03` or `E03`, following the ordering the number comes from. */
fun episodeLabel(n: EpisodeNumber?): String {
    val number = n?.number ?: return "—"
    if (n.season != null && n.style != NumberStyle.Absolute) {
        return "S${pad(n.season)}E${pad(number)}"
    }
    return when (n.style) {
        NumberStyle.Playlist -> "E${pad(number)}"
        else -> pad(number)
    }
}

/** `S01E03 · Rabbot`, or just the title when there's no number to show. */
fun episodeLine(number: EpisodeNumber?, title: String): String = when (number?.number) {
    null -> title
    else -> "${episodeLabel(number)} · $title"
}

/** The season an episode is in, or null when its ordering has no seasons. */
fun seasonOf(n: EpisodeNumber?): Long? = when (n?.style) {
    NumberStyle.Season -> n.season
    else -> null
}

fun seasonName(season: Long): String = when (season) {
    0L -> "Specials"
    else -> "Season $season"
}

/** How far through it someone is, from 0 to 1: 1 once it's played, 0 until it's started. */
fun progress(runtime: Double?, position: Double, played: Boolean): Float {
    if (played) {
        return 1f
    }
    if (runtime == null || runtime <= 0 || position <= 0) {
        return 0f
    }
    return min(1.0, position / runtime).toFloat()
}

/** Whole minutes still to watch, at least 1; null when it isn't started or the length is unknown. */
fun minutesLeft(runtime: Double?, position: Double): Int? {
    if (runtime == null || runtime <= 0 || position <= 0) {
        return null
    }
    return maxOf(1, ((runtime - position) / 60).roundToInt())
}

/** Under a keep watching card: the episode, or a movie's year and what's left of it. */
fun continueLine(item: ContinueItem): String {
    item.episode?.let {
        return episodeLine(it.number, it.title)
    }
    val left = minutesLeft(item.runtimeSeconds?.toDouble(), item.positionSeconds)
    return listOfNotNull(item.year?.toString(), left?.let { "$it min left" }).joinToString(" · ")
}

/** `1:02:03` or `2:03`, for the player's timeline. */
fun clock(seconds: Double): String {
    val total = seconds.coerceAtLeast(0.0).toLong()
    val h = total / 3600
    val m = (total % 3600) / 60
    val s = total % 60
    return when {
        h > 0 -> "$h:${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}"
        else -> "$m:${s.toString().padStart(2, '0')}"
    }
}

/**
 * The oldest server this app works with, checked against `version` in
 * `GET /api/server-info`. Raise it when the app starts using something newer
 * servers added (see docs/releasing.md).
 */
const val MIN_SERVER_VERSION = "2027.1.0"

/**
 * Whether `version` is at least `minimum`, comparing `year.release.patch` and
 * ignoring anything after a `-`, so a server working toward 2026.2.0 counts as it.
 */
fun meetsMinimum(version: String, minimum: String): Boolean {
    val parse = { v: String -> v.substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 } }
    val ours = parse(version)
    val theirs = parse(minimum)
    for (i in 0 until maxOf(ours.size, theirs.size)) {
        val a = ours.getOrElse(i) { 0 }
        val b = theirs.getOrElse(i) { 0 }
        if (a != b) {
            return a > b
        }
    }
    return true
}

/** What to update when this app and the server are too far apart, or null when they aren't. */
fun versionProblem(info: ServerInfo, appVersion: String): String? {
    val minApp = info.minAppVersions.android
    return when {
        !meetsMinimum(info.version, MIN_SERVER_VERSION) ->
            "${info.name} runs Media Cabinet ${info.version}, and this app needs $MIN_SERVER_VERSION or later. Update the server to connect."
        !meetsMinimum(appVersion, minApp) ->
            "${info.name} needs version $minApp of this app or later. Update the app to connect."
        else -> null
    }
}

/**
 * The size as people say it: `4K`, `1080p`. A wide film cropped to 3840×1600 is
 * still 4K, so the width counts as much as the height. From `web/src/core/labels.ts`.
 */
fun resolution(height: Long?, width: Long? = null): String? {
    if (height == null || height == 0L) {
        return null
    }
    // Portrait video counts by its short side, like landscape.
    val short = when {
        width != null && width > 0 -> minOf(width, height)
        else -> height
    }
    val long = when {
        width != null && width > 0 -> maxOf(width, height)
        else -> 0L
    }
    val step = listOf(2160L, 1440L, 1080L, 720L, 576L, 480L)
        .firstOrNull { short >= it * 0.9 || long >= it * 16.0 / 9.0 * 0.9 }
    return when (step) {
        2160L -> "4K"
        null -> "${short}p"
        else -> "${step}p"
    }
}
