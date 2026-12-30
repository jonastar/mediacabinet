package tv.mediacabinet.core

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop

/** The network can take a moment to come back when a device wakes, so a refresh tries again. */
private const val TRIES = 4
private const val RETRY_MS = 3_000L

/**
 * Fetches again each time the app comes back to the front, since something may
 * have been watched on another device meanwhile. `inFront` says whether it is,
 * starting with now. If fetching fails, `show` isn't called, so what's showing stays.
 */
suspend fun <T> refreshOnReturn(inFront: Flow<Boolean>, fetch: suspend () -> T, show: (T) -> Unit) {
    inFront.distinctUntilChanged().drop(1).collectLatest { front ->
        if (!front) {
            return@collectLatest
        }
        for (attempt in 1..TRIES) {
            try {
                show(fetch())
                return@collectLatest
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                delay(RETRY_MS)
            }
        }
    }
}
