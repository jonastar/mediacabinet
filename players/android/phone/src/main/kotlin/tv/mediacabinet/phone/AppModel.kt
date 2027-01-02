package tv.mediacabinet.phone

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import tv.mediacabinet.core.api.Api
import tv.mediacabinet.core.api.ServerInfo
import tv.mediacabinet.core.versionProblem
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Where the app is. The last screen in the stack is the one showing. */
sealed interface Screen {
    data object Connect : Screen
    data object SignIn : Screen
    data object Home : Screen
    data object Search : Screen
    /** This phone's playback settings, and about it. */
    data object Settings : Screen
    /** A library's series or movies, or for a folder library one of its folders (`""` is the top). */
    data class Library(val id: Long, val name: String, val kind: String, val path: String = "") : Screen
    data class Series(val id: Long, val title: String) : Screen
    data class Movie(val id: Long, val title: String) : Screen
    data class Episode(val seriesId: Long, val itemId: Long, val seriesTitle: String) : Screen
    data class Player(val itemId: Long, val title: String) : Screen
}

/** The app's navigation and account state, kept across rotation. */
class AppModel(application: Application) : AndroidViewModel(application) {
    private val app = application as CabinetApp
    val account = app.account
    val caps = app.caps
    val http = app.http.client

    val stack = mutableStateListOf<Screen>(
        when {
            account.server == null -> Screen.Connect
            account.token == null -> Screen.SignIn
            else -> Screen.Home
        },
    )

    /** The server's name and rules, once fetched for the sign-in screen. */
    var serverInfo by mutableStateOf<ServerInfo?>(null)

    /** What to update, when this app and the server are too far apart to work together. */
    var outdated by mutableStateOf<String?>(null)
        private set
    var checkingVersions by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch {
            app.signedOut.collect { show(Screen.SignIn) }
        }
        checkVersions()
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

    val current: Screen
        get() = stack.last()

    fun open(screen: Screen) {
        stack.add(screen)
    }

    /** Puts this screen in place of the one showing, as the next episode does the player. */
    fun replace(screen: Screen) {
        stack[stack.lastIndex] = screen
    }

    /** Starts again from this screen, as after signing in or out. */
    fun show(screen: Screen) {
        stack.clear()
        stack.add(screen)
    }

    /** Goes back a screen; false when there's nowhere to go back to. */
    fun back(): Boolean {
        if (stack.size <= 1) {
            return false
        }
        stack.removeAt(stack.lastIndex)
        return true
    }

    fun signedIn(token: String) {
        account.token = token
        show(Screen.Home)
    }

    fun signOut() {
        endSession()
        show(Screen.SignIn)
    }

    fun changeServer() {
        endSession()
        account.server = null
        outdated = null
        serverInfo = null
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
