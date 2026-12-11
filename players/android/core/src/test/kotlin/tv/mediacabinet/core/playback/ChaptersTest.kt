package tv.mediacabinet.core.playback

import tv.mediacabinet.core.api.Chapter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

// The same cases as web/src/core/chapters.test.ts.
class ChaptersTest {
    private val chapters = listOf(
        Chapter(startSeconds = 0.0, endSeconds = 300.0, title = null),
        Chapter(startSeconds = 300.0, endSeconds = 900.0, title = "The Heist"),
        Chapter(startSeconds = 900.0, endSeconds = 1500.0),
    )

    @Test
    fun findsAndNamesTheChapterPlaying() {
        assertEquals(0, chapterAt(chapters, 0.0))
        assertEquals(1, chapterAt(chapters, 899.9))
        assertEquals(2, chapterAt(chapters, 1400.0))
        assertEquals(-1, chapterAt(emptyList(), 10.0))
        assertEquals("Chapter 1", chapterName(chapters, 0))
        assertEquals("The Heist", chapterName(chapters, 1))
    }

    @Test
    fun stepsBetweenChapters() {
        assertEquals(300.0, nextChapter(chapters, 10.0))
        assertNull(nextChapter(chapters, 1000.0))
        // Well into a chapter goes back to its start; just after it, to the one before.
        assertEquals(300.0, previousChapter(chapters, 400.0))
        assertEquals(0.0, previousChapter(chapters, 302.0))
        assertEquals(0.0, previousChapter(chapters, 1.0))
        assertNull(previousChapter(emptyList(), 50.0))
    }
}
