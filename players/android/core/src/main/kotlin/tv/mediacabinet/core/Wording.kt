package tv.mediacabinet.core

import tv.mediacabinet.core.api.Acquisition
import tv.mediacabinet.core.api.AcquisitionState
import tv.mediacabinet.core.api.Episode
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.api.ReleaseState
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.jsonPrimitive
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt

// Watch mode wording from web/src/lib/wording.ts and format.ts, which are the
// source: a change there includes this file (docs/design-language.md).

/** Badge tones map to the state colours in the tokens. */
enum class Tone { Ready, Watched, Next, Missing, Upcoming, Neutral }

data class Badge(val label: String, val tone: Tone)

/** A tool's report in a few words: its own message, or the state, and the progress. */
fun acquisitionLabel(acquisition: Acquisition): String {
    val name = acquisition.message ?: when (acquisition.state) {
        AcquisitionState.Queued -> "Queued"
        AcquisitionState.Active -> "Downloading"
        AcquisitionState.Importing -> "Importing"
        AcquisitionState.Complete -> "Done"
        AcquisitionState.Failed -> "Failed"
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
fun liveAcquisition(episode: Episode): Acquisition? =
    episode.acquisitions.firstOrNull { !it.stale }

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
        Presence.Offline -> Badge("File offline", Tone.Missing)
        else -> when (episode.release) {
            ReleaseState.Released -> when (val live = liveAcquisition(episode)) {
                null -> Badge("Not in library", Tone.Neutral)
                else -> when (live.state) {
                    AcquisitionState.Failed -> Badge(acquisitionLabel(live), Tone.Missing)
                    else -> Badge(acquisitionLabel(live), Tone.Upcoming)
                }
            }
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
