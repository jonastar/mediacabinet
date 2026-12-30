package tv.mediacabinet.core

import java.io.IOException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class RefreshTest {
    @Test
    fun `fetches on coming back, not at first or on leaving`() = runTest {
        val inFront = MutableStateFlow(true)
        val shown = mutableListOf<Int>()
        var fetches = 0
        backgroundScope.launch { refreshOnReturn(inFront, { ++fetches }, shown::add) }
        runCurrent()
        assertEquals(0, fetches)
        inFront.value = false
        runCurrent()
        assertEquals(0, fetches)
        inFront.value = true
        runCurrent()
        assertEquals(listOf(1), shown)
    }

    @Test
    fun `tries again while the network wakes, then gives up`() = runTest {
        val inFront = MutableStateFlow(false)
        val shown = mutableListOf<Int>()
        var fetches = 0
        var failures = 2
        val fetch: suspend () -> Int = {
            fetches++
            if (failures-- > 0) {
                throw IOException("no network")
            }
            fetches
        }
        val job = launch { refreshOnReturn(inFront, fetch, shown::add) }
        runCurrent()
        inFront.value = true
        advanceUntilIdle()
        assertEquals(listOf(3), shown)

        failures = 100
        fetches = 0
        inFront.value = false
        runCurrent()
        inFront.value = true
        advanceUntilIdle()
        assertEquals(4, fetches)
        assertEquals(listOf(3), shown)
        job.cancel()
    }
}
