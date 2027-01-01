package tv.mediacabinet.core

import tv.mediacabinet.core.api.Acquisition
import tv.mediacabinet.core.api.AcquisitionState
import tv.mediacabinet.core.api.Episode
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.api.ReleaseState
import tv.mediacabinet.core.api.SeriesSummary
import tv.mediacabinet.core.api.StateCounts
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.jsonPrimitive
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt

// Watch mode wording from web/src/core/wording.ts and dates.ts, which are the
// source: a change there includes this file (docs/design-language.md).

/** Badge tones map to the state colours in the tokens. */
enum class Tone { Ready, Watched, Next, Missing, Upcoming, Neutral }

data class Badge(val label: String, val tone: Tone)

/**
 * A tool's report in a few words: its own message, or the state, and the progress.
 * Why it failed can be long, and is only for admins, so that's left out.
 */
fun acquisitionLabel(acquisition: Acquisition): String {
    if (acquisition.state == AcquisitionState.Failed) {
        return "Failed"
    }
    val name = acquisition.message ?: when (acquisition.state) {
        AcquisitionState.Queued -> "Queued"
        AcquisitionState.Active -> "In progress"
        AcquisitionState.Importing -> "Importing"
        AcquisitionState.Complete -> "Done"
        else -> acquisition.state.value
    }
    val progress = acquisition.detail?.get("progress")?.jsonPrimitive?.doubleOrNull
    return when {
        progress != null && acquisition.state == AcquisitionState.Active ->
            "$name ${(progress * 100).roundToInt()}%"
        else -> name
    }
}

/** The newest report that isn't stale. */
fun liveAcquisition(acquisitions: List<Acquisition>): Acquisition? =
    acquisitions.firstOrNull { !it.stale }

/**
 * For something without a file to play: that the file is offline, how getting it
 * is going, or that it isn't here.
 */
fun unavailableBadge(presence: Presence, acquisitions: List<Acquisition>): Badge {
    if (presence == Presence.Offline) {
        return Badge("File offline", Tone.Missing)
    }
    val live = liveAcquisition(acquisitions) ?: return Badge("Not in library", Tone.Neutral)
    return when (live.state) {
        AcquisitionState.Failed -> Badge(acquisitionLabel(live), Tone.Missing)
        else -> Badge(acquisitionLabel(live), Tone.Upcoming)
    }
}

/** What an episode's badge says to a viewer. */
fun episodeBadge(episode: Episode, isUpNext: Boolean): Badge {
    if (isUpNext) {
        return Badge("Up next", Tone.Next)
    }
    return when (episode.presence) {
        Presence.Present -> when (episode.watch?.played) {
            true -> Badge("Watched", Tone.Watched)
            else -> Badge("Ready", Tone.Ready)
        }
        Presence.Offline -> unavailableBadge(episode.presence, episode.acquisitions)
        else -> when (episode.release) {
            ReleaseState.Released -> unavailableBadge(episode.presence, episode.acquisitions)
            ReleaseState.Upcoming ->
                Badge("Airs ${airShortDay(episode.airsAt ?: 0, episode.airsTimeKnown)}", Tone.Upcoming)
            else -> Badge("Date TBA", Tone.Neutral)
        }
    }
}

private val dayFormat = DateTimeFormatter.ofPattern("EEE d MMM", Locale.getDefault())

/**
 * Date-only air times are stored as the end of that day in UTC; step back into
 * the day itself, so time zones west of UTC don't show the next day.
 */
fun airDay(seconds: Long, timeKnown: Boolean): LocalDate = when {
    timeKnown -> Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault()).toLocalDate()
    else -> Instant.ofEpochSecond(seconds - 12 * 3600).atOffset(ZoneOffset.UTC).toLocalDate()
}

/** `Fri 30 Oct`. */
fun airShortDay(seconds: Long, timeKnown: Boolean): String = dayFormat.format(airDay(seconds, timeKnown))

private val dateFormat = DateTimeFormatter.ofPattern("d MMM yyyy", Locale.getDefault())
private val dayTimeFormat = DateTimeFormatter.ofPattern("EEE d MMM, HH:mm", Locale.getDefault())

/** `12 Mar 2024` once it has aired; `Fri 30 Oct, 17:30` or `Fri 30 Oct` before. */
fun airDate(seconds: Long?, timeKnown: Boolean, now: Long = Instant.now().epochSecond): String {
    if (seconds == null) {
        return "No air date yet"
    }
    if (seconds <= now) {
        return dateFormat.format(airDay(seconds, timeKnown))
    }
    if (timeKnown) {
        return dayTimeFormat.format(Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault()))
    }
    return airShortDay(seconds, false)
}

/** `45 min`, `1 h 52 min` or `Under 1 min`; null when the length isn't known. */
fun runtimeLabel(seconds: Long?): String? {
    if (seconds == null || seconds == 0L) {
        return null
    }
    val minutes = (seconds / 60.0).roundToInt()
    return when {
        minutes == 0 -> "Under 1 min"
        minutes >= 60 -> "${minutes / 60} h ${minutes % 60} min"
        else -> "$minutes min"
    }
}

/** Whether a series never had a file: added or approved, and still on its way. Its poster is grey. */
fun seriesIsEmpty(counts: StateCounts): Boolean = counts.present + counts.offline == 0L

/** Under a series poster: `24 episodes`, or `20 episodes ready` while some aren't there. */
fun seriesPosterLine(counts: StateCounts): String {
    val episodes = when (counts.present) {
        1L -> "1 episode"
        else -> "${counts.present} episodes"
    }
    return when {
        seriesIsEmpty(counts) -> "No episodes yet"
        counts.present == counts.total -> episodes
        else -> "$episodes ready"
    }
}

/** Under a movie poster: `1999 · 2 h 16 min`, or `1999 · Not here yet` before it has a file. */
fun moviePosterLine(year: Long?, runtimeSeconds: Long?, presence: Presence): String {
    val second = when (presence) {
        Presence.Absent -> "Not here yet"
        else -> runtimeLabel(runtimeSeconds)
    }
    return listOfNotNull(year?.toString(), second).joinToString(" · ")
}

/** On a series poster: `2 new`, or `New season Wed` when a premiere airs this week. */
fun seriesPosterBadge(series: SeriesSummary, now: Long = Instant.now().epochSecond): String? {
    val next = series.nextAiring
    val airsAt = next?.airsAt
    if (airsAt != null && airsAt - now < 7 * 24 * 3600 && next.number?.number == 1L && next.number?.season != null) {
        val weekday = DateTimeFormatter.ofPattern("EEE", Locale.getDefault()).format(airDay(airsAt, next.airsTimeKnown))
        return "New season $weekday"
    }
    return when {
        series.newEpisodes > 0 -> "${series.newEpisodes} new"
        else -> null
    }
}
