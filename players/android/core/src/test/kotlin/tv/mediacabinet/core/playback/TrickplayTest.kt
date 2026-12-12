package tv.mediacabinet.core.playback

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import tv.mediacabinet.core.api.Trickplay

// The same cases as web/src/core/trickplay.test.ts.
class TrickplayTest {
    private val film = Trickplay(
        columns = 10,
        frames = 721,
        height = 180,
        intervalSeconds = 10.0,
        rows = 10,
        url = "/api/files/7/trickplay/{n}.jpg?v=5",
        width = 320,
    )

    private fun at(seconds: Double) = previewFrame(film, seconds)?.let { Triple(it.url, it.x, it.y) }

    @Test
    fun findsTheNearestFrameOnItsSheet() {
        assertEquals(Triple("/api/files/7/trickplay/0.jpg?v=5", 0, 0), at(0.0))
        // 124 s is nearest frame 12: second row, third column; 126 s is frame 13.
        assertEquals(Triple("/api/files/7/trickplay/0.jpg?v=5", 640, 180), at(124.0))
        assertEquals(Triple("/api/files/7/trickplay/0.jpg?v=5", 960, 180), at(126.0))
        // Frame 100 starts the second sheet.
        assertEquals(Triple("/api/files/7/trickplay/1.jpg?v=5", 0, 0), at(1000.0))
    }

    @Test
    fun staysWithinTheFramesThereAre() {
        assertEquals(Triple("/api/files/7/trickplay/7.jpg?v=5", 0, 360), at(99999.0))
        assertEquals(Triple("/api/files/7/trickplay/0.jpg?v=5", 0, 0), at(-5.0))
        assertNull(previewFrame(film, Double.NaN))
        assertNull(previewFrame(film.copy(frames = 0), 10.0))
    }
}
