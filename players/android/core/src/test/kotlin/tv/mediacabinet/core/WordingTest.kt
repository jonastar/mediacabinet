package tv.mediacabinet.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import tv.mediacabinet.core.api.Acquisition
import tv.mediacabinet.core.api.AcquisitionState
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.api.StateCounts

// Follows `runtime` and `airDate` in web/src/lib/format.ts.
class WordingTest {
    @Test
    fun runtimeInHoursAndMinutes() {
        assertNull(runtimeLabel(null))
        assertNull(runtimeLabel(0))
        assertEquals("Under 1 min", runtimeLabel(20))
        assertEquals("45 min", runtimeLabel(45 * 60))
        assertEquals("1 h 0 min", runtimeLabel(3600))
        assertEquals("1 h 52 min", runtimeLabel(112 * 60 + 10))
    }

    // The same cases as web/src/core/wording.test.ts.
    @Test
    fun aPosterSaysWhenNothingIsHereYet() {
        val none = StateCounts(absent = 4, offline = 0, present = 0, total = 4, unannounced = 0, upcoming = 0, wanted = 0)
        assertEquals("No episodes yet", seriesPosterLine(none))
        assertEquals("1 episode ready", seriesPosterLine(none.copy(present = 1, absent = 3)))
        assertEquals(false, seriesIsEmpty(none.copy(offline = 4, absent = 0)))
        assertEquals("1999 · 2 h 16 min", moviePosterLine(1999, 136 * 60, Presence.Present))
        assertEquals("1999 · 2 h 16 min", moviePosterLine(1999, 136 * 60, Presence.Offline))
        assertEquals("1999 · Not here yet", moviePosterLine(1999, 136 * 60, Presence.Absent))
    }

    // The same cases as web/src/core/wording.test.ts.
    @Test
    fun aBadgeSaysOnlyThatItFailed() {
        val report = Acquisition(
            expiresAt = 0,
            source = "plugin:1",
            stale = false,
            state = AcquisitionState.Failed,
            updatedAt = 0,
            message = "/downloads/A.Film.mkv isn't a file the server can read.",
        )
        assertEquals(Badge("Failed", Tone.Missing), unavailableBadge(Presence.Absent, listOf(report)))
        val active = report.copy(state = AcquisitionState.Active, message = "No seeds")
        assertEquals("No seeds", unavailableBadge(Presence.Absent, listOf(active)).label)
    }

    @Test
    fun airDateSaysWhenItHasNoDate() {
        assertEquals("No air date yet", airDate(null, false))
    }

    @Test
    fun aDateOnlyAirTimeKeepsItsDay() {
        // 2024-03-12, stored as the end of that day in UTC.
        val endOfDay = 1710287999L
        assertEquals(java.time.LocalDate.of(2024, 3, 12), airDay(endOfDay, false))
    }
}

// The same cases as web/src/core/labels.test.ts.
class ResolutionTest {
    @Test
    fun namesTheSizeByEitherSide() {
        assertEquals("4K", resolution(1600, 3840))
        assertEquals("4K", resolution(2160, 3840))
        assertEquals("1080p", resolution(800, 1920))
        assertEquals("1440p", resolution(1440, 2560))
        assertEquals("1080p", resolution(1920, 1080))
        assertEquals("576p", resolution(576, 720))
        assertEquals("1080p", resolution(1080))
        assertNull(resolution(null, 1920))
    }
}
