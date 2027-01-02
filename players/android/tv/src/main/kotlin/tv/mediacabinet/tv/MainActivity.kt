package tv.mediacabinet.tv

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.foundation.focusGroup
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRestorer
import androidx.lifecycle.viewmodel.compose.viewModel
import tv.mediacabinet.tv.ui.CabinetTheme
import tv.mediacabinet.tv.ui.ConnectScreen
import tv.mediacabinet.tv.ui.FocusMemory
import tv.mediacabinet.tv.ui.HomeScreen
import tv.mediacabinet.tv.ui.LeaveDialog
import tv.mediacabinet.tv.ui.LibraryScreen
import tv.mediacabinet.tv.ui.LocalFocusMemory
import tv.mediacabinet.tv.ui.MovieScreen
import tv.mediacabinet.tv.ui.OutdatedScreen
import tv.mediacabinet.tv.ui.PairScreen
import tv.mediacabinet.tv.ui.Palette
import tv.mediacabinet.tv.ui.PlayerScreen
import tv.mediacabinet.tv.ui.SearchScreen
import tv.mediacabinet.tv.ui.SeriesScreen
import tv.mediacabinet.tv.ui.SettingsScreen
import tv.mediacabinet.tv.ui.Sidebar
import tv.mediacabinet.tv.ui.SidebarState
import tv.mediacabinet.tv.ui.Tv

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            CabinetTheme {
                App(viewModel())
            }
        }
    }
}

/**
 * Connect, then pair, then a stack of screens, with Back going down it, as in
 * `players/web/src/App.tsx`. Top-level screens have the sidebar beside them.
 */
@Composable
private fun App(model: AppModel) {
    val outdated = model.outdated
    if (outdated != null) {
        // In place of the whole app, so with its own focus; Back leaves.
        val focus = remember { FocusMemory(Entry(Screen.Connect)) }
        Box(Modifier.fillMaxSize().background(Palette.bg)) {
            CompositionLocalProvider(LocalFocusMemory provides focus) {
                OutdatedScreen(model, outdated)
            }
        }
        return
    }
    val activity = LocalActivity.current
    val top = model.top
    val section = sectionOf(model.stack.first().screen)
    val showsSidebar = section != null && sectionOf(top.screen) != null
    val sidebar = remember { SidebarState() }
    var leaving by remember { mutableStateOf(false) }

    // Down the stack; on a top-level screen, to the sidebar first, so a long rail
    // isn't many presses of Left away, and from there Home; on Home, ask first.
    BackHandler {
        when {
            model.stack.size > 1 -> model.back()
            !showsSidebar -> activity?.finish()
            !sidebar.hasFocus -> sidebar.focus()
            section != "home" -> model.show(Screen.Home)
            else -> leaving = true
        }
    }

    // Keeps each screen's saved state, such as how far a list is scrolled, while
    // another screen is on top of it, so going back returns to the same place.
    val saved = rememberSaveableStateHolder()
    val ids = model.stack.map { it.id }
    val kept = remember { mutableSetOf<Long>() }
    LaunchedEffect(ids) {
        (kept - ids.toSet()).forEach(saved::removeState)
        kept.retainAll(ids.toSet())
        kept.addAll(ids)
    }
    val memory = remember(top) { FocusMemory(top) }
    val screen: @Composable () -> Unit = {
        CompositionLocalProvider(LocalFocusMemory provides memory) {
            saved.SaveableStateProvider(top.id) {
                Current(model, top.screen)
            }
        }
    }

    Box(Modifier.fillMaxSize().background(Palette.bg)) {
        if (showsSidebar) {
            // Up and down on a screen never land in the sidebar: only Left goes there.
            Box(
                Modifier
                    .fillMaxSize()
                    .padding(start = Tv.sidebarWidth)
                    .focusProperties {
                        onExit = {
                            if (requestedFocusDirection == FocusDirection.Up || requestedFocusDirection == FocusDirection.Down) {
                                cancelFocusChange()
                            }
                        }
                    }
                    .focusGroup(),
            ) {
                // Right from the sidebar goes back to what had focus here.
                Box(Modifier.fillMaxSize().focusRestorer().focusGroup()) {
                    screen()
                }
            }
            Sidebar(
                state = sidebar,
                section = section,
                libraries = model.libraries,
                onSelect = { model.show(it) },
                onSettings = { model.open(Screen.Settings) },
                onChangeServer = model::changeServer,
            )
        } else {
            screen()
        }
        if (leaving) {
            LeaveDialog(
                onLeave = { activity?.finish() },
                onStay = {
                    leaving = false
                    sidebar.focus()
                },
            )
        }
    }
}

@Composable
private fun Current(model: AppModel, screen: Screen) {
    when (screen) {
        Screen.Connect -> ConnectScreen(model)
        Screen.Pair -> PairScreen(model)
        Screen.Home -> HomeScreen(model)
        Screen.Search -> SearchScreen(model)
        Screen.Settings -> SettingsScreen(model)
        is Screen.Library -> LibraryScreen(model, screen)
        is Screen.Series -> SeriesScreen(model, screen)
        is Screen.Movie -> MovieScreen(model, screen)
        is Screen.Player -> PlayerScreen(model, screen)
    }
}
