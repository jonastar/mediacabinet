package tv.mediacabinet.phone

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Modifier
import androidx.lifecycle.viewmodel.compose.viewModel
import tv.mediacabinet.phone.ui.CabinetTheme
import tv.mediacabinet.phone.ui.ConnectScreen
import tv.mediacabinet.phone.ui.EpisodeScreen
import tv.mediacabinet.phone.ui.HomeScreen
import tv.mediacabinet.phone.ui.LibraryScreen
import tv.mediacabinet.phone.ui.MovieScreen
import tv.mediacabinet.phone.ui.OutdatedScreen
import tv.mediacabinet.phone.ui.PlayerScreen
import tv.mediacabinet.phone.ui.SearchScreen
import tv.mediacabinet.phone.ui.SettingsScreen
import tv.mediacabinet.phone.ui.SeriesScreen
import tv.mediacabinet.phone.ui.SignInScreen

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        setContent {
            CabinetTheme {
                App(viewModel())
            }
        }
    }
}

@Composable
private fun App(model: AppModel) {
    val outdated = model.outdated
    BackHandler(enabled = outdated == null && model.stack.size > 1) {
        model.back()
    }
    // Keeps each screen's saved state, such as how far a list is scrolled, while
    // another screen is on top of it, so going back returns to the same place.
    val saved = rememberSaveableStateHolder()
    val keys = model.stack.mapIndexed { i, screen -> "$i:$screen" }
    // A screen that's closed starts afresh when opened again.
    val kept = remember { mutableSetOf<String>() }
    LaunchedEffect(keys) {
        (kept - keys.toSet()).forEach(saved::removeState)
        kept.retainAll(keys.toSet())
        kept.addAll(keys)
    }
    Surface(color = MaterialTheme.colorScheme.background, modifier = Modifier.fillMaxSize()) {
        if (outdated != null) {
            OutdatedScreen(model, outdated)
        } else {
            saved.SaveableStateProvider(keys.last()) {
                Current(model)
            }
        }
    }
}

@Composable
private fun Current(model: AppModel) {
    when (val screen = model.current) {
        Screen.Connect -> ConnectScreen(model)
        Screen.SignIn -> SignInScreen(model)
        Screen.Home -> HomeScreen(model)
        Screen.Search -> SearchScreen(model)
        Screen.Settings -> SettingsScreen(model)
        is Screen.Library -> LibraryScreen(model, screen)
        is Screen.Series -> SeriesScreen(model, screen.id, screen.title)
        is Screen.Movie -> MovieScreen(model, screen.id, screen.title)
        is Screen.Episode -> EpisodeScreen(model, screen.seriesId, screen.itemId, screen.seriesTitle)
        is Screen.Player -> PlayerScreen(model, screen.itemId, screen.title)
    }
}
