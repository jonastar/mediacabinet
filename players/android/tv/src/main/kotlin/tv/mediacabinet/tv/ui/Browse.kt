package tv.mediacabinet.tv.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import okhttp3.HttpUrl
import tv.mediacabinet.core.api.Api
import tv.mediacabinet.core.api.ContinueItem
import tv.mediacabinet.core.api.FolderPage
import tv.mediacabinet.core.api.MovieSummary
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.api.SeriesSummary
import tv.mediacabinet.core.episodeLine
import tv.mediacabinet.core.moviePosterLine
import tv.mediacabinet.core.progress
import tv.mediacabinet.core.seriesIsEmpty
import tv.mediacabinet.core.seriesPosterBadge
import tv.mediacabinet.core.seriesPosterLine
import tv.mediacabinet.tv.AppModel
import tv.mediacabinet.tv.Screen

/** A poster's picture: the poster, or a frame from the video when there's none. */
fun Api.poster(id: Long, kinds: List<String>): HttpUrl? = artwork(id, kinds, "poster", "thumbnail")

/** What's on the server: keep watching, and a rail per library. */
@Composable
fun HomeScreen(model: AppModel) {
    var attempt by rememberSaveable { mutableIntStateOf(0) }
    val api = remember(model.account.server) { model.api() }
    val load by rememberLoad(attempt) { api.home() }
    val list = rememberLazyListState()

    when (val state = load) {
        Load.Loading -> Loading()
        is Load.Failed -> Problem(
            title = "Couldn't load your library",
            message = state.message,
            onRetry = { attempt++ },
            otherLabel = "Change server",
            onOther = model::changeServer,
        )
        is Load.Ready -> {
            val home = state.value
            val shows = home.libraries.flatMap { it.series }
            val libraries = home.libraries.filter { it.series.isNotEmpty() || it.movies.isNotEmpty() }
            // Focus starts on the first thing to watch.
            val firstRail = when {
                home.keepWatching.isNotEmpty() -> "keep-watching"
                else -> "library-${libraries.firstOrNull()?.id}"
            }
            if (home.keepWatching.isEmpty() && libraries.isEmpty()) {
                Box(Modifier.fillMaxSize().padding(Tv.safeSide)) {
                    Text("There's nothing to watch here yet.", color = Palette.textSecondary)
                }
                return
            }
            LazyColumn(
                Modifier.fillMaxSize(),
                list,
                contentPadding = PaddingValues(
                    start = Tv.safeSide - Tv.focusRoom,
                    top = Tv.safeTopBottom - tv(24),
                    bottom = Tv.safeTopBottom,
                ),
            ) {
                rail("keep-watching", "Keep watching", home.keepWatching, itemKey = { it.episode.itemId }) { i, item ->
                    KeepWatchingCard(api, item, shows, first = i == 0 && firstRail == "keep-watching") {
                        model.open(Screen.Player(item.episode.itemId, item.seriesTitle))
                    }
                }
                for (library in libraries) {
                    val first = firstRail == "library-${library.id}"
                    // A library holds series or movies, never both.
                    rail("series-${library.id}", library.name, library.series, itemKey = { it.id }) { i, show ->
                        SeriesCard(api, show, first = first && i == 0) {
                            model.open(Screen.Series(show.id, show.title))
                        }
                    }
                    rail("movies-${library.id}", library.name, library.movies, itemKey = { it.id }) { i, movie ->
                        MovieCard(api, movie, first = first && i == 0) {
                            model.open(Screen.Movie(movie.id, movie.title))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun KeepWatchingCard(
    api: Api,
    item: ContinueItem,
    shows: List<SeriesSummary>,
    first: Boolean,
    onClick: () -> Unit,
) {
    // The episode's own picture, or else the show's.
    val show = shows.firstOrNull { it.id == item.seriesId }
    val image = api.artwork(item.episode.itemId, item.episode.artwork, "still")
        ?: show?.let { api.artwork(it.id, it.artwork, "backdrop", "poster") }
    Card(
        title = item.seriesTitle,
        image = image,
        focusKey = "continue-${item.seriesId}",
        onClick = onClick,
        detail = episodeLine(item.episode.number, item.episode.title),
        first = first,
        landscape = true,
        watched = progress(item.episode.runtimeSeconds?.toDouble(), item.positionSeconds, false),
    )
}

@Composable
fun SeriesCard(api: Api, show: SeriesSummary, first: Boolean = false, onClick: () -> Unit) {
    Card(
        title = show.title,
        image = api.poster(show.id, show.artwork),
        focusKey = "series-${show.id}",
        onClick = onClick,
        detail = seriesPosterLine(show.counts),
        badge = seriesPosterBadge(show),
        empty = seriesIsEmpty(show.counts),
        first = first,
    )
}

@Composable
fun MovieCard(api: Api, movie: MovieSummary, first: Boolean = false, onClick: () -> Unit) {
    Card(
        title = movie.title,
        image = api.poster(movie.id, movie.artwork),
        focusKey = "movie-${movie.id}",
        onClick = onClick,
        detail = moviePosterLine(movie.year, movie.runtimeSeconds, movie.presence),
        empty = movie.presence == Presence.Absent,
        badge = when {
            movie.watch?.played == true -> "Watched"
            else -> null
        },
        first = first,
    )
}

/** One poster in a library's grid, whatever kind of thing it stands for. */
private class Tile(
    val key: String,
    val title: String,
    val detail: String?,
    val badge: String?,
    val image: HttpUrl?,
    /** Nothing to watch yet. */
    val empty: Boolean = false,
    val onClick: () -> Unit,
)

private sealed interface Shelf {
    data class Shows(val shows: List<SeriesSummary>) : Shelf
    data class Movies(val movies: List<MovieSummary>) : Shelf
    data class Folder(val page: FolderPage) : Shelf
}

/** Half the space between posters, on each side of one, with room for the focus effect. */
private val CELL_SPACE = tv(16)

/** A poster and the space beside it. */
private val COLUMN = Tv.posterWidth + CELL_SPACE * 2

/** Everything in a library, as a grid of posters; a folder library a folder at a time. */
@Composable
fun LibraryScreen(model: AppModel, screen: Screen.Library) {
    var attempt by rememberSaveable { mutableIntStateOf(0) }
    val api = remember(model.account.server) { model.api() }
    val load by rememberLoad(screen, attempt) {
        when (screen.kind) {
            "movies" -> Shelf.Movies(api.movies(screen.id))
            "folders" -> Shelf.Folder(api.browse(screen.id, screen.path))
            else -> Shelf.Shows(api.shows(screen.id))
        }
    }
    val grid = rememberLazyGridState()
    // The crumbs lead up through the folders above this one; the top has none.
    val crumbs = when {
        screen.path.isEmpty() -> emptyList()
        else -> libraryCrumbs(model, screen.id, screen.path.substringBeforeLast('/', ""), "folder-${screen.path}")
    }

    val tiles = mutableListOf<Tile>()
    when (val shelf = (load as? Load.Ready)?.value) {
        is Shelf.Shows -> shelf.shows.forEach { show ->
            tiles += Tile(
                "series-${show.id}",
                show.title,
                seriesPosterLine(show.counts),
                seriesPosterBadge(show),
                api.poster(show.id, show.artwork),
                seriesIsEmpty(show.counts),
            ) { model.open(Screen.Series(show.id, show.title)) }
        }
        is Shelf.Movies -> shelf.movies.forEach { movie ->
            tiles += movieTile(api, movie.id, movie.title, movie.year, movie.runtimeSeconds, movie.watch?.played, movie.artwork, movie.presence) {
                model.open(Screen.Movie(movie.id, movie.title))
            }
        }
        is Shelf.Folder -> {
            shelf.page.folders.forEach { folder ->
                tiles += Tile(
                    "folder-${folder.path}",
                    folder.name,
                    when (folder.videos) {
                        1L -> "1 video"
                        else -> "${folder.videos} videos"
                    },
                    null,
                    null,
                ) { model.open(screen.copy(name = folder.name, path = folder.path)) }
            }
            shelf.page.videos.forEach { video ->
                tiles += movieTile(api, video.id, video.title, video.year, video.runtimeSeconds, video.watch?.played, video.artwork, video.presence) {
                    model.open(Screen.Movie(video.id, video.title, folder = screen.path))
                }
            }
        }
        null -> Unit
    }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        // As many posters across as fit, so none is ever cut off: 6 beside the sidebar.
        val edge = Tv.safeSide - CELL_SPACE
        val columns = ((maxWidth - edge * 2) / COLUMN).toInt().coerceAtLeast(1)
        LazyVerticalGrid(
            columns = GridCells.Fixed(columns),
            state = grid,
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = edge, end = edge, top = Tv.safeTopBottom, bottom = Tv.safeTopBottom),
        ) {
            item(key = "heading", span = { GridItemSpan(maxLineSpan) }) {
                Column(Modifier.padding(start = CELL_SPACE)) {
                    if (crumbs.isNotEmpty()) {
                        Crumbs(crumbs)
                    }
                    Text(screen.name, style = MaterialTheme.typography.headlineMedium)
                    when (val state = load) {
                        Load.Loading -> Text("Loading…", color = Palette.textSecondary)
                        is Load.Failed -> {
                            Text(state.message, color = Palette.missing)
                            TvButton("Try again", onClick = { attempt++ }, focusKey = "retry", first = true)
                        }
                        is Load.Ready -> if (tiles.isEmpty()) {
                            Text(
                                when (screen.kind) {
                                    "folders" -> "Nothing in this folder."
                                    else -> "Nothing in this library yet."
                                },
                                color = Palette.textSecondary,
                            )
                        }
                    }
                }
            }
            items(tiles.size, key = { tiles[it].key }) { i ->
                val tile = tiles[i]
                Box(Modifier.padding(horizontal = CELL_SPACE, vertical = tv(24))) {
                    Card(
                        title = tile.title,
                        image = tile.image,
                        focusKey = tile.key,
                        onClick = tile.onClick,
                        detail = tile.detail,
                        badge = tile.badge,
                        empty = tile.empty,
                        first = i == 0,
                    )
                }
            }
        }
    }
}

private fun movieTile(
    api: Api,
    id: Long,
    title: String,
    year: Long?,
    runtimeSeconds: Long?,
    played: Boolean?,
    artwork: List<String>,
    presence: Presence,
    onClick: () -> Unit,
) = Tile(
    "movie-$id",
    title,
    moviePosterLine(year, runtimeSeconds, presence),
    when (played) {
        true -> "Watched"
        else -> null
    },
    api.poster(id, artwork),
    presence == Presence.Absent,
    onClick,
)

/**
 * A library and each folder down to `path`, as crumbs. `focusKey` is what focus
 * lands on in the deepest one; going up further lands on the folder leading back
 * down. Home stands in when the library isn't known, so there's always a way out.
 */
fun libraryCrumbs(model: AppModel, libraryId: Long?, path: String, focusKey: String?): List<Crumb> {
    val library = model.libraries.firstOrNull { it.id == libraryId }
        ?: return listOf(Crumb("Home") { model.show(Screen.Home) })
    val levels = when {
        path.isEmpty() -> emptyList()
        else -> path.split('/')
    }
    return (0..levels.size).map { depth ->
        val at = levels.take(depth).joinToString("/")
        val below = when {
            depth < levels.size -> "folder-${levels.take(depth + 1).joinToString("/")}"
            else -> focusKey
        }
        val label = when (depth) {
            0 -> library.name
            else -> levels[depth - 1]
        }
        Crumb(label) { model.up(Screen.Library(library.id, label, library.kind, at), below) }
    }
}
