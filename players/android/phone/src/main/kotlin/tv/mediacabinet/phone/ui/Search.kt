package tv.mediacabinet.phone.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.api.SearchResults
import tv.mediacabinet.core.episodeLabel
import tv.mediacabinet.phone.AppModel
import tv.mediacabinet.phone.Screen
import kotlinx.coroutines.delay

/** How long typing has to pause before searching. */
private const val TYPING_PAUSE_MS = 300L

/** Shows, movies and episodes in the library, as you type. */
@Composable
fun SearchScreen(model: AppModel) {
    val api = remember(model.account.server) { model.api() }
    var draft by rememberSaveable { mutableStateOf("") }
    var query by rememberSaveable { mutableStateOf("") }
    var attempt by remember { mutableIntStateOf(0) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    // Focus only on arrival, not when coming back from a result.
    var focused by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (!focused) {
            focus.requestFocus()
            focused = true
        }
    }
    LaunchedEffect(draft) {
        delay(TYPING_PAUSE_MS)
        query = draft.trim()
    }
    val load by rememberLoad(query, attempt) {
        when {
            query.isEmpty() -> null
            else -> api.search(query)
        }
    }
    val grid = rememberLazyGridState()

    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier
                .fillMaxWidth()
                .statusBarsPadding()
                .padding(end = Tokens.Space.space16.dp, top = Tokens.Space.space8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = { model.back() }) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
            }
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it },
                placeholder = { Text("Shows, movies, episodes…") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = {
                    query = draft.trim()
                    keyboard?.hide()
                }),
                trailingIcon = {
                    if (draft.isNotEmpty()) {
                        IconButton(onClick = { draft = "" }) {
                            Icon(Icons.Default.Clear, contentDescription = "Clear")
                        }
                    }
                },
                modifier = Modifier.weight(1f).focusRequester(focus),
            )
        }
        when (val state = load) {
            Load.Loading -> Loading()
            is Load.Failed -> Problem("Couldn't search", state.message, onRetry = { attempt++ })
            is Load.Ready -> state.value?.let { results ->
                Results(model, results, query, grid)
            }
        }
    }
}

@Composable
private fun Results(
    model: AppModel,
    results: SearchResults,
    query: String,
    grid: LazyGridState,
) {
    val api = remember(model.account.server) { model.api() }
    LazyVerticalGrid(
        columns = PosterCells,
        state = grid,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(Tokens.Space.space16.dp),
        horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
        verticalArrangement = Arrangement.spacedBy(Tokens.Space.space16.dp),
    ) {
        if (results.series.isEmpty() && results.movies.isEmpty() && results.episodes.isEmpty()) {
            item(span = { GridItemSpan(maxLineSpan) }) {
                Text("Nothing in the library matches “$query”.", color = Palette.textMuted)
            }
        }
        if (results.series.isNotEmpty()) {
            heading("TV Shows")
            items(results.series.size, key = { "series-${results.series[it].id}" }) {
                val show = results.series[it]
                SeriesPoster(api, show, width = null) {
                    model.open(Screen.Series(show.id, show.title))
                }
            }
        }
        if (results.movies.isNotEmpty()) {
            heading("Movies")
            items(results.movies.size, key = { "movie-${results.movies[it].id}" }) {
                val movie = results.movies[it]
                MoviePoster(api, movie, width = null) {
                    model.open(Screen.Movie(movie.id, movie.title))
                }
            }
        }
        if (results.episodes.isNotEmpty()) {
            heading("Episodes")
            items(
                results.episodes.size,
                key = { "episode-${results.episodes[it].itemId}" },
                span = { GridItemSpan(maxLineSpan) },
            ) {
                val hit = results.episodes[it]
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clickable { model.open(Screen.Episode(hit.seriesId, hit.itemId, hit.seriesTitle)) },
                ) {
                    Text(hit.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        "${hit.seriesTitle} · ${episodeLabel(hit.number)}",
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.textMuted,
                    )
                }
            }
        }
        item(span = { GridItemSpan(maxLineSpan) }) {
            Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
        }
    }
}

private fun LazyGridScope.heading(title: String) {
    item(key = "heading-$title", span = { GridItemSpan(maxLineSpan) }) {
        Text(title, style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(top = Tokens.Space.space8.dp))
    }
}
