package tv.mediacabinet.tv.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import tv.mediacabinet.core.api.SearchResults
import tv.mediacabinet.core.episodeLine
import tv.mediacabinet.tv.AppModel
import tv.mediacabinet.tv.Screen

/** How long typing pauses before searching. */
private const val SEARCH_DELAY_MS = 300L

/** Search for shows, movies and episodes, with the field at the top, clear of the keyboard. */
@Composable
fun SearchScreen(model: AppModel) {
    val api = remember(model.account.server) { model.api() }
    var query by rememberSaveable { mutableStateOf("") }
    var results by remember { mutableStateOf<SearchResults?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    val list = rememberLazyListState()

    LaunchedEffect(query) {
        problem = null
        if (query.isBlank()) {
            results = null
            return@LaunchedEffect
        }
        delay(SEARCH_DELAY_MS)
        try {
            results = api.search(query.trim())
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            problem = e.explain()
        }
    }

    val found = results
    LazyColumn(
        Modifier.fillMaxSize(),
        list,
        contentPadding = PaddingValues(start = Tv.safeSide - Tv.focusRoom, top = Tv.safeTopBottom, bottom = Tv.safeTopBottom),
    ) {
        item(key = "field") {
            TvTextField(
                value = query,
                onValueChange = { query = it },
                placeholder = "Shows, movies and episodes",
                focusKey = "query",
                first = true,
                imeAction = ImeAction.Search,
                modifier = Modifier.padding(start = Tv.focusRoom, bottom = tv(24)).width(tv(800)),
            )
        }
        problem?.let {
            item(key = "problem") {
                Text(it, color = Palette.missing, modifier = Modifier.padding(start = Tv.focusRoom))
            }
        }
        if (found != null && found.series.isEmpty() && found.movies.isEmpty() && found.episodes.isEmpty()) {
            item(key = "none") {
                Text("Nothing called that.", color = Palette.textSecondary, modifier = Modifier.padding(start = Tv.focusRoom))
            }
        }
        if (found != null) {
            rail("shows", "Shows", found.series, itemKey = { it.id }) { _, show ->
                SeriesCard(api, show) { model.open(Screen.Series(show.id, show.title)) }
            }
            rail("movies", "Movies", found.movies, itemKey = { it.id }) { _, movie ->
                MovieCard(api, movie) { model.open(Screen.Movie(movie.id, movie.title)) }
            }
            rail("episodes", "Episodes", found.episodes, itemKey = { it.itemId }) { _, hit ->
                // An episode opens its show's page, at that episode.
                Card(
                    title = hit.seriesTitle,
                    image = api.artwork(hit.itemId, hit.artwork, "still"),
                    focusKey = "episode-${hit.itemId}",
                    onClick = { model.open(Screen.Series(hit.seriesId, hit.seriesTitle, episodeId = hit.itemId)) },
                    detail = episodeLine(hit.number, hit.title),
                    landscape = true,
                )
            }
        }
    }
}
