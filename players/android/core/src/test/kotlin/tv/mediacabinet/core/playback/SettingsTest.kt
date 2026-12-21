package tv.mediacabinet.core.playback

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import tv.mediacabinet.core.api.ClientCaps
import tv.mediacabinet.core.playback.Failure.Kind

// The same cases as web/src/core/settings.test.ts.
class SettingsTest {
    private val caps = ClientCaps(
        containers = listOf("mp4", "webm", "mkv"),
        videoCodecs = listOf("h264", "hevc", "av1"),
        audioCodecs = listOf("aac", "ac3", "eac3"),
        hdr = true,
        hdrFormats = emptyList(),
    )

    private val known = KnownFormats(
        video = listOf("h264", "hevc", "av1", "vp9"),
        audio = listOf("aac", "mp3", "opus", "flac", "ac3", "eac3"),
        containers = listOf("mp4", "webm", "mkv"),
    )

    @Test
    fun nothingTurnedOffLeavesTheCapabilitiesAlone() {
        assertEquals(caps, caps.withSettings(DeviceSettings()))
    }

    @Test
    fun turnedOffCodecsAndContainersAreLeftOut() {
        val result = caps.withSettings(
            DeviceSettings(
                off = listOf(
                    Failure(Kind.VideoCodecs, "hevc"),
                    Failure(Kind.AudioCodecs, "eac3"),
                    Failure(Kind.Containers, "mkv"),
                ),
            ),
        )
        assertEquals(listOf("h264", "av1"), result.videoCodecs)
        assertEquals(listOf("aac", "ac3"), result.audioCodecs)
        assertEquals(listOf("mp4", "webm"), result.containers)
    }

    @Test
    fun turningOffOneHdrFormatKeepsTheOthers() {
        val result = caps.withSettings(DeviceSettings(off = listOf(Failure(Kind.HdrFormats, "hlg"))))
        assertEquals(listOf("hdr10", "dolby_vision"), result.hdrFormats)
        assertEquals(true, result.hdr)
    }

    @Test
    fun turningOffEveryHdrFormatHasTheServerConvertIt() {
        val off = listOf("hdr10", "hlg", "dolby_vision").map { Failure(Kind.HdrFormats, it) }
        val result = caps.withSettings(DeviceSettings(off = off))
        assertEquals(emptyList<String>(), result.hdrFormats)
        assertEquals(false, result.hdr)
    }

    @Test
    fun stereoCapsTheAudioAtTwoChannels() {
        assertEquals(2L, caps.withSettings(DeviceSettings(stereo = true)).maxAudioChannels)
    }

    @Test
    fun theSettingsListEverythingWhatPlaysFirst() {
        val groups = playbackGroups(
            known,
            caps,
            DeviceSettings(off = listOf(Failure(Kind.VideoCodecs, "av1"))),
            listOf(Failure(Kind.VideoCodecs, "hevc")),
        )
        assertEquals(
            listOf(
                "H.264" to OptionState.Always,
                "HEVC" to OptionState.Failed,
                "AV1" to OptionState.Off,
                "VP9" to OptionState.Unsupported,
            ),
            groups[0].options.map { it.name to it.state },
        )
        assertEquals(
            listOf("MP3", "Opus", "FLAC"),
            groups[1].options.filter { it.state == OptionState.Unsupported }.map { it.name },
        )
        assertEquals(listOf("HDR10", "HLG", "Dolby Vision"), groups[3].options.map { it.name })
    }

    @Test
    fun hdrTheServerConvertsIsListedAsUnsupported() {
        val sdr = caps.copy(hdr = false, hdrFormats = emptyList())
        val hdr = playbackGroups(known, sdr, DeviceSettings(), emptyList())[3]
        assertTrue(hdr.options.all { it.state == OptionState.Unsupported })
    }

    @Test
    fun turningSomethingBackOnTakesItOffTheList() {
        val item = Failure(Kind.Containers, "mkv")
        val off = DeviceSettings().turned(item, on = false)
        assertEquals(listOf(item), off.off)
        assertFalse(off.turned(item, on = true).off.contains(item))
    }
}
