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
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.api.FolderEntry
import tv.mediacabinet.core.api.FolderPage
import tv.mediacabinet.core.api.MovieSummary
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.api.SeriesSummary
import tv.mediacabinet.core.moviePosterLine
import tv.mediacabinet.phone.AppModel
import tv.mediacabinet.phone.Screen

/** What a library screen shows, by the library's kind. */
private sealed interface Shelf {
    data class Shows(val shows: List<SeriesSummary>) : Shelf
    data class Movies(val movies: List<MovieSummary>) : Shelf
    data class Folder(val page: FolderPage) : Shelf
}

/** Posters across the width, as many as fit. */
val PosterCells = GridCells.Adaptive(minSize = 104.dp)

/** Everything in one library, or one folder of a folder library. */
@Composable
fun LibraryScreen(model: AppModel, screen: Screen.Library) {
    var attempt by remember { mutableIntStateOf(0) }
    val api = remember(model.account.server) { model.api() }
    val load by rememberLoad(screen, attempt) {
        when (screen.kind) {
            "movies" -> Shelf.Movies(api.movies(screen.id))
            "folders" -> Shelf.Folder(api.browse(screen.id, screen.path))
            else -> Shelf.Shows(api.shows(screen.id))
        }
    }
    val grid = rememberLazyGridState()

    Column(Modifier.fillMaxSize()) {
        PageBar(screen.name, onBack = { model.back() }) {
            IconButton(onClick = { model.open(Screen.Search) }) {
                Icon(Icons.Default.Search, contentDescription = "Search")
            }
        }
        when (val state = load) {
            Load.Loading -> Loading()
            is Load.Failed -> Problem("Couldn't load this library", state.message, onRetry = { attempt++ })
            is Load.Ready -> LazyVerticalGrid(
                columns = PosterCells,
                state = grid,
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(Tokens.Space.space16.dp),
                horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
                verticalArrangement = Arrangement.spacedBy(Tokens.Space.space16.dp),
            ) {
                when (val shelf = state.value) {
                    is Shelf.Shows -> {
                        if (shelf.shows.isEmpty()) {
                            empty("No shows in this library yet.")
                        }
                        items(shelf.shows.size, key = { shelf.shows[it].id }) {
                            val show = shelf.shows[it]
                            SeriesPoster(api, show, width = null) {
                                model.open(Screen.Series(show.id, show.title))
                            }
                        }
                    }
                    is Shelf.Movies -> {
                        if (shelf.movies.isEmpty()) {
                            empty("No movies in this library yet.")
                        }
                        items(shelf.movies.size, key = { shelf.movies[it].id }) {
                            val movie = shelf.movies[it]
                            MoviePoster(api, movie, width = null) {
                                model.open(Screen.Movie(movie.id, movie.title))
                            }
                        }
                    }
                    is Shelf.Folder -> {
                        val page = shelf.page
                        if (page.folders.isEmpty() && page.videos.isEmpty()) {
                            empty("Nothing in this folder.")
                        }
                        items(page.folders.size, key = { "folder-${page.folders[it].path}" }, span = { GridItemSpan(maxLineSpan) }) {
                            val folder = page.folders[it]
                            FolderRow(folder) {
                                model.open(screen.copy(name = folder.name, path = folder.path))
                            }
                        }
                        items(page.videos.size, key = { page.videos[it].id }) {
                            val video = page.videos[it]
                            Poster(
                                video.title,
                                api.artwork(video.id, video.artwork, "poster", "thumbnail"),
                                width = null,
                                line = moviePosterLine(video.year, video.runtimeSeconds, video.presence),
                                empty = video.presence == Presence.Absent,
                                badge = when {
                                    video.watch?.played == true -> "Watched"
                                    else -> null
                                },
                            ) {
                                model.open(Screen.Movie(video.id, video.title))
                            }
                        }
                    }
                }
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
                }
            }
        }
    }
}

private fun LazyGridScope.empty(message: String) {
    item(span = { GridItemSpan(maxLineSpan) }) {
        Text(message, color = Palette.textMuted)
    }
}

/** A folder of a folder library, with how much of it is watched. */
@Composable
private fun FolderRow(folder: FolderEntry, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(vertical = Tokens.Space.space8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(folder.name, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val videos = when {
                folder.videos == 1L -> "1 video"
                else -> "${folder.videos} videos"
            }
            val watched = when {
                folder.watched > 0 -> " · ${folder.watched} watched"
                else -> ""
            }
            Text(videos + watched, style = MaterialTheme.typography.labelSmall, color = Palette.textMuted)
        }
        Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null, tint = Palette.textMuted)
    }
}
