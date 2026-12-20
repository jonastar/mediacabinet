package tv.mediacabinet.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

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
