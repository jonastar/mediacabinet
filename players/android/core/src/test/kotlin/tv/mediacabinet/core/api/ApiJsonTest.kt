package tv.mediacabinet.core.api

import org.junit.Assert.assertEquals
import org.junit.Test

class ApiJsonTest {
    @Test
    fun requestsSendFalseButNotNulls() {
        // `played` is required: before encodeDefaults, false went missing and the server said 422.
        assertEquals("""{"played":false}""", ApiJson.encodeToString(SetPlayed.serializer(), SetPlayed(played = false)))
        assertEquals(
            """{"position_seconds":12.0}""",
            ApiJson.encodeToString(Progress.serializer(), Progress(positionSeconds = 12.0, durationSeconds = null, state = null)),
        )
    }
}
