package tv.mediacabinet.tv

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import tv.mediacabinet.core.api.Api
import tv.mediacabinet.core.api.Library
import tv.mediacabinet.core.versionProblem

/** Where the app is, as in `players/web/src/App.tsx`. */
sealed interface Screen {
    data object Connect : Screen
    data object Pair : Screen
    data object Home : Screen
    data object Search : Screen
    data object Settings : Screen

    /** A library's shows or movies, or a folder of a folder library (`""` is its top). */
    data class Library(val id: Long, val name: String, val kind: String, val path: String = "") : Screen

    /** With `episodeId`, focus starts on that episode rather than the one up next. */
    data class Series(val id: Long, val title: String, val episodeId: Long? = null) : Screen

    /** With `folder`, a video of a folder library, opened from that folder. */
    data class Movie(val id: Long, val title: String, val folder: String? = null) : Screen

    data class Player(val itemId: Long, val title: String) : Screen
}

/**
 * A screen in the stack, and the key of what had focus on it, so coming back
 * lands there (`Modifier.focusKey`).
 */
class Entry(val screen: Screen, var focus: String? = null) {
    /** Tells entries apart for saved state, even two of the same screen. */
    val id: Long = nextId++

    private companion object {
        var nextId = 0L
    }
}

/** Which top-level screen a stack is in, to light it in the sidebar; null for screens without it. */
fun sectionOf(screen: Screen): String? = when (screen) {
    Screen.Home -> "home"
    Screen.Search -> "search"
    is Screen.Library -> "library-${screen.id}"
    else -> null
}

/** Which place a screen shows, the same however it was reached. */
private fun placeOf(screen: Screen): String = when (screen) {
    is Screen.Library -> "library-${screen.id}/${screen.path}"
    is Screen.Series -> "series-${screen.id}"
    is Screen.Movie -> "movie-${screen.id}"
    is Screen.Player -> "player-${screen.itemId}"
    else -> screen.toString()
}

/** The app's navigation and account state, kept while the activity is recreated. */
class AppModel(application: Application) : AndroidViewModel(application) {
    private val app = application as TvApp
    val account = app.account
    val caps = app.caps
    val http = app.http.client

    val stack = mutableStateListOf(
        Entry(
            when {
                account.server == null -> Screen.Connect
                account.token == null -> Screen.Pair
                else -> Screen.Home
            },
        ),
    )

    /** The sidebar's libraries. Without them it still has Search and Home. */
    var libraries by mutableStateOf<List<Library>>(emptyList())
        private set

    /** What to update, when this app and the server are too far apart to work together. */
    var outdated by mutableStateOf<String?>(null)
        private set
    var checkingVersions by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch {
            app.signedOut.collect { show(Screen.Pair) }
        }
        checkVersions()
        loadLibraries()
    }

    /**
     * Either side may have been updated since connecting. A server that can't be
     * reached is left to the screens, which say so.
     */
    fun checkVersions() {
        val server = account.server ?: return
        if (checkingVersions) {
            return
        }
        checkingVersions = true
        viewModelScope.launch {
            try {
                val problem = versionProblem(api().serverInfo(), BuildConfig.VERSION_NAME)
                // Not for a server that was changed meanwhile.
                if (account.server == server) {
                    outdated = problem
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // What was found before still holds.
            } finally {
                checkingVersions = false
            }
        }
    }

    /** The API of the chosen server. Only called once there is one. */
    fun api(): Api = app.http.api(account.server ?: error("no server chosen"))

    val top: Entry
        get() = stack.last()

    fun open(screen: Screen) {
        stack.add(Entry(screen))
    }

    /**
     * Puts this screen in place of the one showing, as the next episode does the
     * player. Coming back then lands on the new episode, not the one it began at.
     */
    fun replace(screen: Screen) {
        val was = top.screen
        val below = stack.getOrNull(stack.lastIndex - 1)
        if (was is Screen.Player && screen is Screen.Player && below != null) {
            if (below.focus == "episode-${was.itemId}") {
                below.focus = "episode-${screen.itemId}"
            }
        }
        stack[stack.lastIndex] = Entry(screen)
    }

    /** Starts again from this screen, as the sidebar does and after signing in or out. */
    fun show(screen: Screen) {
        stack.clear()
        stack.add(Entry(screen))
    }

    /** Goes back a screen; false when there's nowhere to go back to. */
    fun back(): Boolean {
        if (stack.size <= 1) {
            return false
        }
        stack.removeAt(stack.lastIndex)
        return true
    }

    /**
     * To a level above, from a screen's crumbs: back down the stack if it's
     * there, keeping where focus was, or else in place of everything, landing on
     * `focus`. A folder opens over the folders it's in, so Back goes up through them.
     */
    fun up(to: Screen, focus: String?) {
        val at = stack.map { placeOf(it.screen) }.lastIndexOf(placeOf(to))
        if (at >= 0) {
            while (stack.size > at + 1) {
                stack.removeAt(stack.lastIndex)
            }
            if (stack[at].focus == null) {
                stack[at].focus = focus
            }
            return
        }
        stack.clear()
        if (to is Screen.Library && to.path.isNotEmpty()) {
            val levels = to.path.split('/')
            for (depth in 0 until levels.size) {
                stack.add(
                    Entry(
                        to.copy(
                            name = when (depth) {
                                0 -> libraryName(to.id) ?: to.name
                                else -> levels[depth - 1]
                            },
                            path = levels.take(depth).joinToString("/"),
                        ),
                        focus = "folder-${levels.take(depth + 1).joinToString("/")}",
                    ),
                )
            }
        }
        stack.add(Entry(to, focus))
    }

    fun libraryName(id: Long?): String? = libraries.firstOrNull { it.id == id }?.name

    fun loadLibraries() {
        if (account.server == null || account.token == null) {
            return
        }
        viewModelScope.launch {
            try {
                libraries = api().libraries()
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // The sidebar works without them, and Home says if the server is unreachable.
            }
        }
    }

    fun signedIn(token: String) {
        account.token = token
        show(Screen.Home)
        loadLibraries()
    }

    fun changeServer() {
        endSession()
        account.server = null
        outdated = null
        libraries = emptyList()
        show(Screen.Connect)
    }

    /**
     * Ends the device's session on the server too, so it leaves Account → Devices.
     * The app forgets the token first, so it's never sent to a server chosen next.
     */
    private fun endSession() {
        val token = account.token ?: return
        val api = api()
        account.token = null
        viewModelScope.launch {
            runCatching { api.signOut(token) }
        }
    }
}
