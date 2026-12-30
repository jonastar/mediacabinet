package tv.mediacabinet.phone.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material3.Button
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.api.Episode
import tv.mediacabinet.core.api.EpisodeList
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.api.SeriesDetail
import tv.mediacabinet.core.continueLine
import tv.mediacabinet.core.episodeBadge
import tv.mediacabinet.core.episodeLabel
import tv.mediacabinet.core.episodeLine
import tv.mediacabinet.core.progress
import tv.mediacabinet.core.seasonName
import tv.mediacabinet.core.seasonOf
import tv.mediacabinet.phone.AppModel
import tv.mediacabinet.phone.Screen
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

@Composable
fun HomeScreen(model: AppModel) {
    var attempt by remember { mutableIntStateOf(0) }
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
            val empty = home.keepWatching.isEmpty() && home.libraries.all { it.series.isEmpty() && it.movies.isEmpty() }
            LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = Tokens.Space.space32.dp)) {
                item(key = "top") {
                    TopBar(model)
                }
                if (empty) {
                    item(key = "empty") {
                        Text(
                            "There's nothing to watch here yet.",
                            color = Palette.textMuted,
                            modifier = Modifier.padding(Tokens.Space.space16.dp),
                        )
                    }
                }
                rail("Keep watching", home.keepWatching, key = { it.seriesId ?: it.itemId }) { item ->
                    // The episode's or movie's own picture, or else the show's.
                    val show = shows.firstOrNull { it.id == item.seriesId }
                    val image = api.artwork(item.itemId, item.artwork, "still", "backdrop", "thumbnail", "poster")
                        ?: show?.let { api.artwork(it.id, it.artwork, "backdrop", "poster") }
                    LandscapeCard(
                        title = item.title,
                        detail = continueLine(item),
                        image = image,
                        watched = progress(item.runtimeSeconds?.toDouble(), item.positionSeconds, false),
                        onClick = { model.open(Screen.Player(item.itemId, item.title)) },
                    )
                }
                for (library in home.libraries) {
                    val all = { model.open(Screen.Library(library.id, library.name, library.kind)) }
                    // A library holds series or movies, never both.
                    rail(library.name, library.series, key = { it.id }, railKey = "series-${library.id}", onMore = all) { show ->
                        SeriesPoster(api, show) {
                            model.open(Screen.Series(show.id, show.title))
                        }
                    }
                    rail(library.name, library.movies, key = { it.id }, railKey = "movies-${library.id}", onMore = all) { movie ->
                        MoviePoster(api, movie) {
                            model.open(Screen.Movie(movie.id, movie.title))
                        }
                    }
                }
                item(key = "inset") {
                    Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
                }
            }
        }
    }
}

@Composable
private fun TopBar(model: AppModel) {
    var menu by remember { mutableStateOf(false) }
    Row(
        Modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(start = Tokens.Space.space16.dp, top = Tokens.Space.space8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text("Home", style = MaterialTheme.typography.headlineMedium)
            model.serverInfo?.name?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = Palette.textMuted) }
        }
        IconButton(onClick = { model.open(Screen.Search) }) {
            Icon(Icons.Default.Search, contentDescription = "Search")
        }
        Box {
            IconButton(onClick = { menu = true }) {
                Icon(Icons.Default.MoreVert, contentDescription = "More")
            }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                DropdownMenuItem(text = { Text("Sign out") }, onClick = {
                    menu = false
                    model.signOut()
                })
                DropdownMenuItem(text = { Text("Change server") }, onClick = {
                    menu = false
                    model.changeServer()
                })
                DropdownMenuItem(text = { Text("Settings") }, onClick = {
                    menu = false
                    model.open(Screen.Settings)
                })
            }
        }
    }
}

private data class SeriesPage(val series: SeriesDetail, val episodes: EpisodeList)

@Composable
fun SeriesScreen(model: AppModel, seriesId: Long, title: String) {
    var attempt by remember { mutableIntStateOf(0) }
    val api = remember(model.account.server) { model.api() }
    val load by rememberLoad(seriesId, attempt) {
        coroutineScope {
            val series = async { api.series(seriesId) }
            val episodes = async { api.episodes(seriesId) }
            SeriesPage(series.await(), episodes.await())
        }
    }
    val list = rememberLazyListState()

    Column(Modifier.fillMaxSize()) {
        PageBar(title, onBack = { model.back() })
        when (val state = load) {
            Load.Loading -> Loading()
            is Load.Failed -> Problem("Couldn't load this show", state.message, onRetry = { attempt++ })
            is Load.Ready -> {
                val (series, episodes) = state.value
                val seasons = episodes.entries.filterNot { it.isGap }.groupBy { seasonOf(it.number) }
                // `upNext` is an index into `entries`, not an item ID.
                val upNext = episodes.upNext?.let { episodes.entries.getOrNull(it.toInt()) }
                LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = Tokens.Space.space32.dp)) {
                    item(key = "header") {
                        Column(Modifier.padding(horizontal = Tokens.Space.space16.dp)) {
                            Artwork(
                                api.artwork(series.id, series.artwork, "backdrop", "poster"),
                                Modifier.fillMaxWidth().aspectRatio(16f / 9f),
                            )
                            Spacer(Modifier.height(Tokens.Space.space12.dp))
                            MetaLine(series.year?.toString(), series.genres.take(3).joinToString(", "))
                            if (upNext != null && upNext.presence == Presence.Present) {
                                Spacer(Modifier.height(Tokens.Space.space12.dp))
                                UpNext(model, upNext, series.title)
                            }
                            series.overview?.let {
                                Spacer(Modifier.height(Tokens.Space.space12.dp))
                                Text(it, color = Palette.textSecondary)
                            }
                        }
                    }
                    for ((season, inSeason) in seasons) {
                        if (season != null) {
                            item(key = "season-$season") {
                                Text(
                                    seasonName(season),
                                    style = MaterialTheme.typography.titleLarge,
                                    modifier = Modifier.padding(
                                        start = Tokens.Space.space16.dp,
                                        top = Tokens.Space.space24.dp,
                                        bottom = Tokens.Space.space8.dp,
                                    ),
                                )
                            }
                        }
                        items(inSeason.size, key = { inSeason[it].itemId }) { i ->
                            val episode = inSeason[i]
                            EpisodeRow(
                                model,
                                episode,
                                upNext = episode.itemId == upNext?.itemId,
                                onOpen = { model.open(Screen.Episode(series.id, episode.itemId, series.title)) },
                                onPlayedChanged = { attempt++ },
                            )
                        }
                    }
                    item(key = "inset") {
                        Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
                    }
                }
            }
        }
    }
}

/** The episode to watch next, played or resumed straight from the series page. */
@Composable
private fun UpNext(model: AppModel, episode: Episode, seriesTitle: String) {
    val position = episode.watch?.positionSeconds ?: 0.0
    val resuming = position > 0 && episode.watch?.played != true
    Button(onClick = { model.open(Screen.Player(episode.itemId, seriesTitle)) }) {
        Icon(Icons.Default.PlayArrow, contentDescription = null)
        Spacer(Modifier.width(Tokens.Space.space4.dp))
        val verb = when {
            resuming -> "Resume"
            else -> "Play"
        }
        val label = episodeLabel(episode.number).takeIf { episode.number?.number != null }
        Text(
            listOfNotNull(verb, label).joinToString(" "),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** An episode in a list: tapping it opens its page, and the tick marks it watched or not. */
@Composable
fun EpisodeRow(
    model: AppModel,
    episode: Episode,
    upNext: Boolean,
    onOpen: () -> Unit,
    onPlayedChanged: () -> Unit,
) {
    val api = remember(model.account.server) { model.api() }
    // Missing files can't play; the rest aren't there to play yet.
    val playable = episode.presence == Presence.Present
    val watch = episode.watch
    val scope = rememberCoroutineScope()
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onOpen)
            .padding(start = Tokens.Space.space16.dp, top = Tokens.Space.space8.dp, bottom = Tokens.Space.space8.dp),
        horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(128.dp)) {
            Artwork(api.artwork(episode.itemId, episode.artwork, "still"), Modifier.fillMaxWidth().aspectRatio(16f / 9f))
            val watched = progress(episode.runtimeSeconds?.toDouble(), watch?.positionSeconds ?: 0.0, watch?.played ?: false)
            if (watched > 0f) {
                ProgressBar(watched, Modifier.align(Alignment.BottomCenter).padding(Tokens.Space.space4.dp))
            }
        }
        Column(Modifier.weight(1f)) {
            Text(
                episodeLabel(episode.number),
                style = MaterialTheme.typography.labelSmall,
                color = Palette.textMuted,
            )
            Text(
                episode.title,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                color = when {
                    playable -> Palette.text
                    else -> Palette.textMuted
                },
            )
            val badge = episodeBadge(episode, upNext)
            Text(badge.label, style = MaterialTheme.typography.labelSmall, color = toneColor(badge.tone))
        }
        if (playable) {
            val played = watch?.played ?: false
            IconButton(onClick = {
                scope.launch {
                    // A failure leaves the tick as it was, which says enough.
                    runCatching { api.setPlayed(episode.itemId, !played) }
                    onPlayedChanged()
                }
            }) {
                Icon(
                    Icons.Default.CheckCircle,
                    contentDescription = when {
                        played -> "Mark unwatched"
                        else -> "Mark watched"
                    },
                    tint = when {
                        played -> Palette.accent
                        else -> Palette.textMuted.copy(alpha = 0.5f)
                    },
                )
            }
        } else {
            Spacer(Modifier.width(Tokens.Space.space16.dp))
        }
    }
}
