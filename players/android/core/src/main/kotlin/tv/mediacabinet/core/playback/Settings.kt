package tv.mediacabinet.core.playback

import kotlinx.serialization.Serializable
import tv.mediacabinet.core.api.ClientCaps
import tv.mediacabinet.core.codecName

// A port of web/src/core/settings.ts, which is the reference: keep them in step.

/**
 * Playback choices for this device, made by hand: for hardware that says it
 * plays something but plays it badly. What's turned off is converted by the
 * server instead. Stored by `Caps`.
 */
@Serializable
data class DeviceSettings(
    /** Codecs, containers and HDR formats not to play here. */
    val off: List<Failure> = emptyList(),
    /** Surround audio is converted to stereo. */
    val stereo: Boolean = false,
)

/** These capabilities with this device's settings applied. */
fun ClientCaps.withSettings(settings: DeviceSettings): ClientCaps {
    val reduced = settings.off.fold(this) { caps, failure -> caps.without(failure) }
    return when {
        settings.stereo -> reduced.copy(maxAudioChannels = 2)
        else -> reduced
    }
}

/**
 * A format's state here: on or off by choice; always on (H.264, AAC: everything
 * else is converted to them); not played by this device; or found not to play,
 * which turning it on tries again.
 */
enum class OptionState { On, Off, Always, Unsupported, Failed }

data class PlaybackOption(val item: Failure, val name: String, val state: OptionState)

data class PlaybackGroup(val title: String, val options: List<PlaybackOption>)

/** Every format the apps check a device for, by the names the server uses. */
data class KnownFormats(
    val video: List<String>,
    val audio: List<String>,
    val containers: List<String>,
)

private val NAMES = mapOf(
    "mp4" to "MP4",
    "webm" to "WebM",
    "mkv" to "MKV",
    "mpegts" to "MPEG-TS",
    "hdr10" to "HDR10",
    "hlg" to "HLG",
    "dolby_vision" to "Dolby Vision",
)

private fun Failure.sameAs(other: Failure) = kind == other.kind && value.equals(other.value, ignoreCase = true)

/**
 * What a settings screen lists: every format in `known`, against `caps`, what
 * the device says it plays before anything's taken away. What it plays comes first.
 */
fun playbackGroups(
    known: KnownFormats,
    caps: ClientCaps,
    settings: DeviceSettings,
    failures: List<Failure>,
): List<PlaybackGroup> {
    fun group(title: String, kind: Failure.Kind, values: List<String>, plays: List<String>?): PlaybackGroup {
        val options = values.map { value ->
            val item = Failure(kind, value)
            val state = when {
                plays.orEmpty().none { it.equals(value, ignoreCase = true) } -> OptionState.Unsupported
                !item.worthRemembering() -> OptionState.Always
                failures.any { it.sameAs(item) } -> OptionState.Failed
                settings.off.any { it.sameAs(item) } -> OptionState.Off
                else -> OptionState.On
            }
            PlaybackOption(item, NAMES[value] ?: codecName(value) ?: value, state)
        }
        val (unsupported, played) = options.partition { it.state == OptionState.Unsupported }
        return PlaybackGroup(title, played + unsupported)
    }
    return listOf(
        group("Video", Failure.Kind.VideoCodecs, known.video, caps.videoCodecs),
        group("Audio", Failure.Kind.AudioCodecs, known.audio, caps.audioCodecs),
        group("Played without repackaging", Failure.Kind.Containers, known.containers, caps.containers),
        group("HDR", Failure.Kind.HdrFormats, HDR_FORMATS, caps.coveredHdr()),
    )
}

/** These settings with `item` turned on or off. */
fun DeviceSettings.turned(item: Failure, on: Boolean): DeviceSettings {
    val rest = off.filterNot { it.sameAs(item) }
    return copy(
        off = when {
            on -> rest
            else -> rest + item
        },
    )
}
