package tv.mediacabinet.tv.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import okhttp3.HttpUrl
import tv.mediacabinet.core.api.About
import tv.mediacabinet.core.api.Episode
import tv.mediacabinet.core.api.EpisodeList
import tv.mediacabinet.core.api.LinkedFile
import tv.mediacabinet.core.api.MovieDetail
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.api.SeriesDetail
import tv.mediacabinet.core.api.WatchState
import tv.mediacabinet.core.Tone
import tv.mediacabinet.core.episodeBadge
import tv.mediacabinet.core.episodeLabel
import tv.mediacabinet.core.episodeLine
import tv.mediacabinet.core.minutesLeft
import tv.mediacabinet.core.progress
import tv.mediacabinet.core.resolution
import tv.mediacabinet.core.runtimeLabel
import tv.mediacabinet.core.seasonName
import tv.mediacabinet.core.seasonOf
import tv.mediacabinet.tv.AppModel
import tv.mediacabinet.tv.Screen

// The series and movie pages of players/web/src/screens/Series.tsx and Movie.tsx.

private fun WatchState?.started(): Boolean = this != null && positionSeconds > 0 && !played

/** The backdrop behind a page's top, fading into the page on the left and below. */
@Composable
private fun Backdrop(image: HttpUrl?, height: androidx.compose.ui.unit.Dp) {
    Box(Modifier.fillMaxWidth().height(height)) {
        if (image != null) {
            Artwork(image, Modifier.fillMaxSize())
        }
        Box(
            Modifier.fillMaxSize().background(
                Brush.horizontalGradient(
                    0f to Palette.bg,
                    0.35f to Palette.bg.copy(alpha = 0.85f),
                    1f to Palette.bg.copy(alpha = 0.2f),
                ),
            ),
        )
        Box(
            Modifier.fillMaxSize().background(
                Brush.verticalGradient(0.5f to Color.Transparent, 1f to Palette.bg),
            ),
        )
    }
}

/** Runs of episodes from one season, or a single run when the ordering has none. */
private data class Season(val name: String?, val episodes: List<Episode>)

private fun seasonsOf(episodes: List<Episode>): List<Season> {
    val runs = mutableListOf<Pair<Long?, MutableList<Episode>>>()
    for (episode in episodes) {
        val number = seasonOf(episode.number)
        val last = runs.lastOrNull()
        if (last != null && last.first == number) {
            last.second += episode
        } else {
            runs += number to mutableListOf(episode)
        }
    }
    return runs.map { (number, list) -> Season(number?.let(::seasonName), list) }
}

private data class SeriesPage(val series: SeriesDetail, val episodes: EpisodeList)

/**
 * A show: what it is, the way to carry on with it, then season tabs and that
 * season's episodes, opening at the season up next.
 */
@Composable
fun SeriesScreen(model: AppModel, screen: Screen.Series) {
    val memory = LocalFocusMemory.current
    // Opened at an episode, as from search: focus starts there rather than on Play.
    screen.episodeId?.let { memory?.prefer("episode-$it") }
    var attempt by rememberSaveable { mutableIntStateOf(0) }
    val api = remember(model.account.server) { model.api() }
    val load by rememberLoad(screen.id, attempt) {
        coroutineScope {
            val series = async { api.series(screen.id) }
            val episodes = async { api.episodes(screen.id) }
            SeriesPage(series.await(), episodes.await())
        }
    }
    var season by rememberSaveable { mutableStateOf<Int?>(null) }
    var notice by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val list = rememberLazyListState()

    val state = load
    if (state !is Load.Ready) {
        when (state) {
            is Load.Failed -> Problem(
                title = "Couldn't load this show",
                message = state.message,
                onRetry = { attempt++ },
                above = { Crumbs(libraryCrumbs(model, null, "", null)) },
            )
            else -> Loading()
        }
        return
    }
    val (series, episodes) = state.value
    val all = episodes.entries.filterNot { it.isGap }
    val playable = all.filter { it.presence == Presence.Present }
    val upNext = episodes.upNext?.let { episodes.entries.getOrNull(it.toInt()) }
    val main = upNext?.takeIf { it.presence == Presence.Present } ?: playable.firstOrNull()
    val seasons = seasonsOf(all)
    // Open where focus is coming back to, or else at the episode up next.
    val shownSeason = season ?: run {
        val wanted = memory?.wanted
        val returning = seasons.indexOfFirst { s ->
            s.episodes.any { "episode-${it.itemId}" == wanted || "tick-${it.itemId}" == wanted }
        }
        val next = seasons.indexOfFirst { s -> s.episodes.any { it.itemId == upNext?.itemId } }
        when {
            returning >= 0 -> returning
            next >= 0 -> next
            else -> 0
        }.also { season = it }
    }
    val rows = seasons.getOrNull(shownSeason)?.episodes.orEmpty()
    val play = { episode: Episode ->
        model.open(Screen.Player(episode.itemId, series.title))
    }

    LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = Tv.safeTopBottom)) {
        item(key = "hero") {
            Box {
                Backdrop(api.artwork(series.id, series.artwork, "backdrop", "poster"), tv(760))
                Column(Modifier.padding(start = Tv.safeSide, end = Tv.safeSide, top = Tv.safeTopBottom)) {
                    Crumbs(libraryCrumbs(model, series.libraryId, "", "series-${series.id}"))
                    Spacer(Modifier.height(tv(120)))
                    Text(series.title, style = MaterialTheme.typography.displaySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Spacer(Modifier.height(tv(8)))
                    Text(
                        facts(series.year?.toString(), series.genres.take(3).joinToString(", "), "${playable.size} episodes"),
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.textSecondary,
                    )
                    series.overview?.let {
                        Spacer(Modifier.height(tv(12)))
                        Text(
                            it,
                            style = MaterialTheme.typography.bodyMedium,
                            maxLines = 3,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.width(tv(1200)),
                        )
                    }
                    notice?.let {
                        Spacer(Modifier.height(tv(12)))
                        Text(it, color = Palette.missing)
                    }
                    Spacer(Modifier.height(tv(24)))
                    if (main != null) {
                        val verb = when {
                            main.watch.started() -> "Resume"
                            else -> "Play"
                        }
                        TvButton(
                            "$verb ${episodeLabel(main.number)}".trim(),
                            onClick = { play(main) },
                            focusKey = "play",
                            first = true,
                            primary = true,
                            icon = TvIcons.Play,
                        )
                    } else {
                        Text("No episodes to play yet.", color = Palette.textSecondary)
                    }
                }
            }
        }
        if (seasons.size > 1) {
            item(key = "seasons") {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = Tv.safeSide, vertical = tv(16)),
                    horizontalArrangement = Arrangement.spacedBy(tv(16)),
                    modifier = Modifier.focusRestorer(),
                ) {
                    items(seasons.size) { i ->
                        val selected = i == shownSeason
                        // Moving onto a tab shows that season.
                        Pressable(
                            onClick = { season = i },
                            focusKey = "season-$i",
                            onFocus = { season = i },
                        ) { focused ->
                            Text(
                                seasons[i].name ?: "Episodes",
                                style = MaterialTheme.typography.labelMedium,
                                color = when {
                                    selected -> Palette.accentHover
                                    focused -> Palette.text
                                    else -> Palette.textSecondary
                                },
                                modifier = Modifier
                                    .background(
                                        when {
                                            selected || focused -> Palette.surfaceRaised
                                            else -> Color.Transparent
                                        },
                                    )
                                    .padding(horizontal = tv(32), vertical = tv(12)),
                            )
                        }
                    }
                }
            }
        }
        items(rows.size, key = { rows[it].itemId }) { i ->
            val episode = rows[i]
            EpisodeRow(
                episode = episode,
                image = api.artwork(episode.itemId, episode.artwork, "still"),
                upNext = episode.itemId == upNext?.itemId,
                // Without anything to play, focus starts on the episodes.
                first = main == null && i == 0,
                onPlay = { play(episode) },
                onTogglePlayed = {
                    notice = null
                    scope.launch {
                        try {
                            api.setPlayed(episode.itemId, episode.watch?.played != true)
                            attempt++
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            notice = "Couldn't change that: ${e.explain()}"
                        }
                    }
                },
            )
        }
    }
}

/**
 * An episode: its picture, line and overview, and what state it's in unless
 * it's simply ready. The tick beside it marks it watched or not. Episodes that
 * can't play still take focus, to read them and scroll past.
 */
@Composable
private fun EpisodeRow(
    episode: Episode,
    image: HttpUrl?,
    upNext: Boolean,
    first: Boolean,
    onPlay: () -> Unit,
    onTogglePlayed: () -> Unit,
) {
    val playable = episode.presence == Presence.Present
    val watch = episode.watch
    val watched = when {
        watch.started() -> progress(episode.runtimeSeconds?.toDouble(), watch?.positionSeconds ?: 0.0, false)
        else -> 0f
    }
    val badge = episodeBadge(episode, upNext)
    val dim = when {
        playable -> 1f
        else -> 0.5f
    }
    Row(
        Modifier.padding(horizontal = Tv.safeSide, vertical = tv(6)),
        horizontalArrangement = Arrangement.spacedBy(tv(24)),
    ) {
        Pressable(
            onClick = {
                if (playable) {
                    onPlay()
                }
            },
            modifier = Modifier.weight(1f),
            focusKey = "episode-${episode.itemId}",
            first = first,
            scale = 1.02f,
        ) {
            Row(
                Modifier.fillMaxWidth().height(tv(168)).background(Palette.surface).padding(tv(8)),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.width(tv(256)).height(tv(144)).clip(RoundedCornerShape(Tv.controlRadius))) {
                    Artwork(image, Modifier.fillMaxSize(), alpha = dim)
                    if (watched > 0f) {
                        ProgressBar(watched, Modifier.align(Alignment.BottomCenter))
                    }
                }
                Column(Modifier.weight(1f).padding(horizontal = tv(32))) {
                    Text(
                        episodeLine(episode.number, episode.title),
                        style = MaterialTheme.typography.titleMedium,
                        color = Palette.text.copy(alpha = dim),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    episode.overview?.let {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodySmall,
                            color = Palette.textMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                // "Ready" is what every playable row would say, so it goes unsaid.
                if (badge.tone != Tone.Ready) {
                    Text(
                        badge.label,
                        style = MaterialTheme.typography.labelSmall,
                        color = toneColor(badge.tone),
                        modifier = Modifier.padding(end = tv(24)),
                    )
                }
            }
        }
        if (playable) {
            val played = watch?.played == true
            Pressable(onClick = onTogglePlayed, focusKey = "tick-${episode.itemId}") {
                Box(
                    Modifier.width(tv(104)).height(tv(168)).background(Palette.surface),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        TvIcons.Check,
                        contentDescription = when {
                            played -> "Mark unwatched"
                            else -> "Mark watched"
                        },
                        tint = when {
                            played -> Palette.accent
                            else -> Palette.textMuted
                        },
                        modifier = Modifier.size(tv(56)),
                    )
                }
            }
        } else {
            Spacer(Modifier.width(tv(104)))
        }
    }
}

/** The crew in these jobs, each name once. */
private fun crew(about: About?, vararg jobs: String): String? =
    about?.crew.orEmpty().filter { it.role in jobs }.map { it.name }.distinct().joinToString(", ").ifEmpty { null }

/** `Extended · 4K`, or `Main version` when nothing sets it apart. */
private fun versionName(file: LinkedFile): String =
    listOfNotNull(file.edition, resolution(file.height, file.width), file.part?.let { "part $it" })
        .joinToString(" · ")
        .ifEmpty { "Main version" }

private data class MoviePage(val movie: MovieDetail, val about: About?)

/** A movie, or a video of a folder library: what it is, and playing it. */
@Composable
fun MovieScreen(model: AppModel, screen: Screen.Movie) {
    var attempt by rememberSaveable { mutableIntStateOf(0) }
    val api = remember(model.account.server) { model.api() }
    val load by rememberLoad(screen.id, attempt) {
        coroutineScope {
            val movie = async { api.movie(screen.id) }
            // Cast and crew are extra: folder videos have none, and the page works without.
            val about = async { runCatching { api.about(screen.id) }.getOrNull() }
            MoviePage(movie.await(), about.await())
        }
    }
    var notice by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()

    val state = load
    if (state !is Load.Ready) {
        when (state) {
            is Load.Failed -> Problem(
                title = "Couldn't load this movie",
                message = state.message,
                onRetry = { attempt++ },
                above = { Crumbs(libraryCrumbs(model, null, "", null)) },
            )
            else -> Loading()
        }
        return
    }
    val (movie, about) = state.value
    val played = movie.watch?.played == true
    val position = movie.watch?.positionSeconds ?: 0.0
    val resuming = movie.watch.started()
    val left = minutesLeft(movie.runtimeSeconds?.toDouble(), position).takeIf { resuming }
    val present = movie.files.filter { it.status == "present" }
    val credits = listOf(
        "Director" to crew(about, "Director"),
        "Writer" to crew(about, "Screenplay", "Writer"),
        "Starring" to about?.cast?.take(4)?.joinToString(", ") { it.name }?.ifEmpty { null },
        "Versions" to present.takeIf { it.size > 1 }?.joinToString(", ", transform = ::versionName),
    ).filter { it.second != null }

    Box(Modifier.fillMaxSize()) {
        Backdrop(api.artwork(movie.id, movie.artwork, "backdrop", "thumbnail", "poster"), tv(1080))
        Column(Modifier.fillMaxSize().padding(horizontal = Tv.safeSide, vertical = Tv.safeTopBottom)) {
            Crumbs(libraryCrumbs(model, movie.libraryId, screen.folder.orEmpty(), "movie-${movie.id}"))
            Spacer(Modifier.weight(1f))
            Text(movie.title, style = MaterialTheme.typography.displaySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(tv(8)))
            Text(
                facts(movie.year?.toString(), movie.genres.firstOrNull(), runtimeLabel(movie.runtimeSeconds), about?.contentRating),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.textSecondary,
            )
            about?.tagline?.let {
                Spacer(Modifier.height(tv(12)))
                Text(it, style = MaterialTheme.typography.bodyMedium, color = Palette.textSecondary)
            }
            movie.overview?.let {
                Spacer(Modifier.height(tv(12)))
                Text(it, style = MaterialTheme.typography.bodyMedium, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.width(tv(1200)))
            }
            if (credits.isNotEmpty()) {
                Spacer(Modifier.height(tv(16)))
                for ((label, value) in credits) {
                    Row {
                        Text(label, style = MaterialTheme.typography.bodySmall, color = Palette.textMuted, modifier = Modifier.width(tv(180)))
                        Text(value.orEmpty(), style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
            Spacer(Modifier.height(tv(32)))
            if (present.isNotEmpty()) {
                Row(horizontalArrangement = Arrangement.spacedBy(tv(24))) {
                    TvButton(
                        when {
                            resuming && left != null -> "Resume · $left min left"
                            resuming -> "Resume"
                            else -> "Play"
                        },
                        onClick = { model.open(Screen.Player(movie.id, movie.title)) },
                        focusKey = "play",
                        first = true,
                        primary = true,
                        icon = TvIcons.Play,
                    )
                    TvButton(
                        when {
                            played -> "Mark unwatched"
                            else -> "Mark watched"
                        },
                        onClick = {
                            notice = null
                            scope.launch {
                                try {
                                    api.setPlayed(movie.id, !played)
                                    attempt++
                                } catch (e: CancellationException) {
                                    throw e
                                } catch (e: Exception) {
                                    notice = "Couldn't change that: ${e.explain()}"
                                }
                            }
                        },
                        focusKey = "played",
                    )
                }
                if (resuming) {
                    Spacer(Modifier.height(tv(16)))
                    ProgressBar(progress(movie.runtimeSeconds?.toDouble(), position, false), Modifier.width(tv(480)))
                }
            } else {
                Text(
                    when (movie.presence) {
                        Presence.Offline -> "File offline"
                        else -> "Not in library"
                    },
                    color = Palette.textSecondary,
                )
            }
            notice?.let {
                Spacer(Modifier.height(tv(16)))
                Text(it, color = Palette.missing)
            }
        }
    }
}
