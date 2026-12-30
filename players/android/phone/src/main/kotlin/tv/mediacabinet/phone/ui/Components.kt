package tv.mediacabinet.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.api.Api
import tv.mediacabinet.core.api.MovieSummary
import tv.mediacabinet.core.api.SeriesSummary
import tv.mediacabinet.core.api.WatchState
import tv.mediacabinet.core.minutesLeft
import tv.mediacabinet.core.moviePosterLine
import tv.mediacabinet.core.progress
import tv.mediacabinet.core.seriesIsEmpty
import tv.mediacabinet.core.refreshOnReturn
import tv.mediacabinet.core.seriesPosterBadge
import tv.mediacabinet.core.seriesPosterLine
import kotlinx.coroutines.launch
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import coil3.compose.AsyncImage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.map
import okhttp3.HttpUrl
import tv.mediacabinet.core.api.Presence

/** Something fetched for a screen. */
sealed interface Load<out T> {
    data object Loading : Load<Nothing>
    data class Failed(val message: String) : Load<Nothing>
    data class Ready<T>(val value: T) : Load<T>
}

/**
 * Fetches again whenever a key changes, such as a retry count, and when the app
 * comes back to the front, where what's showing stays until the answer comes.
 */
@Composable
fun <T> rememberLoad(vararg keys: Any?, fetch: suspend () -> T): State<Load<T>> {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    return produceState<Load<T>>(Load.Loading, *keys) {
        value = Load.Loading
        value = try {
            Load.Ready(fetch())
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Load.Failed(e.message ?: "The server couldn't be reached")
        }
        val inFront = lifecycle.currentStateFlow.map { it.isAtLeast(Lifecycle.State.STARTED) }
        refreshOnReturn(inFront, fetch) { value = Load.Ready(it) }
    }
}

val CardShape = RoundedCornerShape(Tokens.Radius.card.dp)

/** A titled row that scrolls sideways. With `onMore`, the title opens everything in it. */
fun <T> LazyListScope.rail(
    title: String,
    items: List<T>,
    key: (T) -> Any,
    railKey: String = "rail-$title",
    onMore: (() -> Unit)? = null,
    item: @Composable (T) -> Unit,
) {
    if (items.isEmpty()) {
        return
    }
    item(key = railKey) {
        Column(Modifier.padding(top = Tokens.Space.space24.dp)) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .then(
                        when {
                            onMore != null -> Modifier.clickable(onClick = onMore)
                            else -> Modifier
                        },
                    )
                    .padding(horizontal = Tokens.Space.space16.dp, vertical = Tokens.Space.space8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(title, style = MaterialTheme.typography.titleLarge)
                if (onMore != null) {
                    Icon(
                        Icons.AutoMirrored.Filled.KeyboardArrowRight,
                        contentDescription = "See all",
                        tint = Palette.textMuted,
                    )
                }
            }
            LazyRow(
                contentPadding = PaddingValues(horizontal = Tokens.Space.space16.dp),
                horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
            ) {
                items(items.size, key = { key(items[it]) }) { item(items[it]) }
            }
        }
    }
}

/** Accent on a dim track, the same on every card and in the player. */
@Composable
fun ProgressBar(fraction: Float, modifier: Modifier = Modifier) {
    Box(
        modifier
            .fillMaxWidth()
            .height(4.dp)
            .clip(RoundedCornerShape(Tokens.Radius.pill.dp))
            .background(Palette.text.copy(alpha = 0.25f)),
    ) {
        Box(
            Modifier
                .fillMaxWidth(fraction.coerceIn(0f, 1f))
                .height(4.dp)
                .background(Palette.accent),
        )
    }
}

private val Grey = ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(0f) })

/** `empty`: grey, for a title with nothing to watch yet. */
@Composable
fun Artwork(url: HttpUrl?, modifier: Modifier, empty: Boolean = false) {
    Box(modifier.clip(CardShape).background(Palette.surfaceRaised)) {
        if (url != null) {
            AsyncImage(
                model = url.toString(),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                alpha = when {
                    empty -> 0.4f
                    else -> 1f
                },
                colorFilter = Grey.takeIf { empty },
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

/** 2:3, title below it, and a line under that such as the year. `badge` sits on the picture. */
@Composable
fun Poster(
    title: String,
    image: HttpUrl?,
    width: Dp? = 120.dp,
    line: String? = null,
    badge: String? = null,
    empty: Boolean = false,
    onClick: () -> Unit,
) {
    val sized = when (width) {
        null -> Modifier.fillMaxWidth()
        else -> Modifier.width(width)
    }
    Column(sized.clickable(onClick = onClick)) {
        Box {
            Artwork(image, Modifier.fillMaxWidth().aspectRatio(2f / 3f), empty)
            if (image == null) {
                Text(
                    title,
                    style = MaterialTheme.typography.labelMedium,
                    color = Palette.textSecondary,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.align(Alignment.Center).padding(Tokens.Space.space8.dp),
                )
            }
            if (badge != null) {
                Text(
                    badge,
                    style = MaterialTheme.typography.labelSmall,
                    color = Palette.accentInk,
                    modifier = Modifier
                        .align(Alignment.TopStart)
                        .padding(Tokens.Space.space4.dp)
                        .clip(RoundedCornerShape(Tokens.Radius.pill.dp))
                        .background(Palette.accent)
                        .padding(horizontal = Tokens.Space.space8.dp, vertical = 2.dp),
                )
            }
        }
        Spacer(Modifier.height(Tokens.Space.space8.dp))
        Text(title, style = MaterialTheme.typography.labelMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (!line.isNullOrEmpty()) {
            Text(
                line,
                style = MaterialTheme.typography.labelSmall,
                color = Palette.textMuted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** A series poster, with its episode count and what's new. */
@Composable
fun SeriesPoster(api: Api, series: SeriesSummary, width: Dp? = 120.dp, onClick: () -> Unit) {
    Poster(
        series.title,
        api.artwork(series.id, series.artwork, "poster"),
        width = width,
        line = seriesPosterLine(series.counts),
        badge = seriesPosterBadge(series),
        empty = seriesIsEmpty(series.counts),
        onClick = onClick,
    )
}

/** A movie poster, or a frame from the video when there's none; marked once watched. */
@Composable
fun MoviePoster(api: Api, movie: MovieSummary, width: Dp? = 120.dp, onClick: () -> Unit) {
    Poster(
        movie.title,
        api.artwork(movie.id, movie.artwork, "poster", "thumbnail"),
        width = width,
        line = moviePosterLine(movie.year, movie.runtimeSeconds, movie.presence),
        empty = movie.presence == Presence.Absent,
        badge = when {
            movie.watch?.played == true -> "Watched"
            else -> null
        },
        onClick = onClick,
    )
}

/** A screen's top row: back, its title, and room for actions. */
@Composable
fun PageBar(title: String, onBack: () -> Unit, actions: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().statusBarsPadding(), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
        }
        Text(
            title,
            style = MaterialTheme.typography.titleLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        actions()
    }
}

/**
 * Play, or Resume with how much is left once started, and the watched switch
 * beside it. The page reloads after `onPlayedChanged`.
 */
@Composable
fun WatchActions(
    api: Api,
    itemId: Long,
    watch: WatchState?,
    runtimeSeconds: Long?,
    onPlay: () -> Unit,
    onPlayedChanged: () -> Unit,
) {
    val played = watch?.played ?: false
    val position = watch?.positionSeconds ?: 0.0
    val resuming = position > 0 && !played
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf<String?>(null) }
    Column {
        Row(horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp)) {
            Button(onClick = onPlay) {
                Icon(Icons.Default.PlayArrow, contentDescription = null)
                Spacer(Modifier.width(Tokens.Space.space4.dp))
                val left = minutesLeft(runtimeSeconds?.toDouble(), position)
                Text(
                    when {
                        resuming && left != null -> "Resume · $left min left"
                        resuming -> "Resume"
                        else -> "Play"
                    },
                )
            }
            OutlinedButton(
                enabled = !busy,
                onClick = {
                    busy = true
                    failed = null
                    scope.launch {
                        try {
                            api.setPlayed(itemId, !played)
                            onPlayedChanged()
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            failed = "Couldn't change it: ${e.message}"
                        } finally {
                            busy = false
                        }
                    }
                },
            ) {
                Text(
                    when {
                        played -> "Mark unwatched"
                        else -> "Mark watched"
                    },
                )
            }
        }
        if (resuming) {
            Spacer(Modifier.height(Tokens.Space.space8.dp))
            ProgressBar(progress(runtimeSeconds?.toDouble(), position, false))
        }
        failed?.let {
            Spacer(Modifier.height(Tokens.Space.space8.dp))
            Text(it, color = Palette.missing, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/** `2020 · Drama · 1 h 52 min`, skipping what isn't known. */
@Composable
fun MetaLine(vararg parts: String?) {
    val shown = parts.filterNot { it.isNullOrEmpty() }
    if (shown.isNotEmpty()) {
        Text(shown.joinToString(" · "), color = Palette.textMuted, style = MaterialTheme.typography.bodyMedium)
    }
}

/** 16:9, with a progress bar when started. For keep watching and episodes. */
@Composable
fun LandscapeCard(title: String, detail: String?, image: HttpUrl?, watched: Float, onClick: () -> Unit) {
    Column(Modifier.width(240.dp).clickable(onClick = onClick)) {
        Box {
            Artwork(image, Modifier.fillMaxWidth().aspectRatio(16f / 9f))
            if (watched > 0f) {
                ProgressBar(watched, Modifier.align(Alignment.BottomCenter).padding(Tokens.Space.space8.dp))
            }
        }
        Spacer(Modifier.height(Tokens.Space.space8.dp))
        Text(title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (detail != null) {
            Text(
                detail,
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.textSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
fun Loading() {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        CircularProgressIndicator()
    }
}

/** A problem in words, with what can be done about it. */
@Composable
fun Problem(
    title: String,
    message: String,
    onRetry: () -> Unit,
    otherLabel: String? = null,
    onOther: () -> Unit = {},
) {
    Column(
        Modifier.fillMaxSize().padding(Tokens.Space.space24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(title, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
        Spacer(Modifier.height(Tokens.Space.space8.dp))
        Text(message, color = Palette.textSecondary, textAlign = TextAlign.Center)
        Spacer(Modifier.height(Tokens.Space.space24.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp)) {
            Button(onClick = onRetry) {
                Text("Try again")
            }
            if (otherLabel != null) {
                OutlinedButton(onClick = onOther) {
                    Text(otherLabel)
                }
            }
        }
    }
}
