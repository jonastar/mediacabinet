package tv.mediacabinet.core.playback

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SystemControlsTest {
    @Test
    fun windowTakesTheVideosShape() {
        assertEquals(Aspect(1920, 1080), pictureInPictureAspect(1920, 1080))
        assertEquals(Aspect(1440, 1080), pictureInPictureAspect(1440, 1080))
    }

    @Test
    fun widerFilmsGetTheWidestWindowAndroidAllows() {
        // 2.40:1 scope, cropped to 1920×800, is just past Android's 2.39:1.
        assertEquals(Aspect(239, 100), pictureInPictureAspect(1920, 800))
        assertEquals(Aspect(1912, 800), pictureInPictureAspect(1912, 800))
    }

    @Test
    fun tallVideoIsLimitedToo() {
        assertEquals(Aspect(100, 239), pictureInPictureAspect(400, 1000))
        assertEquals(Aspect(1080, 1920), pictureInPictureAspect(1080, 1920))
    }

    @Test
    fun noWindowShapeBeforeTheSizeIsKnown() {
        assertNull(pictureInPictureAspect(0, 0))
        assertNull(pictureInPictureAspect(1920, 0))
    }
}
