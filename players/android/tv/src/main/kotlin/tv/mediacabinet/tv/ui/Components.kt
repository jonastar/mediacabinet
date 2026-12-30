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
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import coil3.compose.AsyncImage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.map
import okhttp3.HttpUrl
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.refreshOnReturn
import tv.mediacabinet.core.api.ApiException

/** Something fetched for a screen. */
sealed interface Load<out T> {
    data object Loading : Load<Nothing>
    data class Failed(val message: String) : Load<Nothing>
    data class Ready<T>(val value: T) : Load<T>
}

/** A failure in words for the person, from whatever was thrown. */
fun Throwable.explain(): String = when (this) {
    is ApiException -> message ?: "The server said no ($status)"
    else -> "Couldn't reach the server: ${message ?: javaClass.simpleName}"
}

/**
 * Fetches again whenever a key changes, such as a retry count, and when the app
 * comes back to the front. What's showing stays while it does, so a refresh
 * doesn't take focus away from the screen.
 */
@Composable
fun <T> rememberLoad(vararg keys: Any?, fetch: suspend () -> T): State<Load<T>> {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    return produceState<Load<T>>(Load.Loading, *keys) {
        if (value !is Load.Ready) {
            value = Load.Loading
        }
        value = try {
            Load.Ready(fetch())
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Load.Failed(e.explain())
        }
        val inFront = lifecycle.currentStateFlow.map { it.isAtLeast(Lifecycle.State.STARTED) }
        refreshOnReturn(inFront, fetch) { value = Load.Ready(it) }
    }
}

private val Grey = ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(0f) })

/** A picture from the server, cropped to fill, on the raised surface until it loads. */
@Composable
fun Artwork(url: HttpUrl?, modifier: Modifier, alpha: Float = 1f, grey: Boolean = false) {
    Box(modifier.background(Palette.surfaceRaised)) {
        if (url != null) {
            AsyncImage(
                model = url.toString(),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                alpha = alpha,
                colorFilter = Grey.takeIf { grey },
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

/** Accent on a dim track, the same on every card and in the player. */
@Composable
fun ProgressBar(fraction: Float, modifier: Modifier = Modifier, height: Dp = tv(8)) {
    Box(modifier.fillMaxWidth().height(height).background(Color.White.copy(alpha = 0.2f))) {
        Box(Modifier.fillMaxWidth(fraction.coerceIn(0f, 1f)).height(height).background(Palette.accent))
    }
}

/**
 * A poster, or with `landscape` a 16:9 card, with its title and a line under it.
 * `badge` sits on the picture, `empty` makes it grey, and `watched` draws the
 * progress bar.
 */
@Composable
fun Card(
    title: String,
    image: HttpUrl?,
    focusKey: String,
    onClick: () -> Unit,
    detail: String? = null,
    badge: String? = null,
    empty: Boolean = false,
    first: Boolean = false,
    landscape: Boolean = false,
    watched: Float = 0f,
    onFocus: () -> Unit = {},
) {
    val width = when {
        landscape -> Tv.cardWidth
        else -> Tv.posterWidth
    }
    val height = when {
        landscape -> Tv.cardHeight
        else -> Tv.posterHeight
    }
    Pressable(
        onClick = onClick,
        modifier = Modifier.width(width),
        focusKey = focusKey,
        first = first,
        shape = RoundedCornerShape(Tv.cardRadius),
        onFocus = onFocus,
    ) {
        Column {
            Box(Modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(Tv.cardRadius))) {
                Artwork(
                    image,
                    Modifier.fillMaxSize(),
                    alpha = when {
                        empty -> 0.4f
                        else -> 1f
                    },
                    grey = empty,
                )
                if (image == null) {
                    Text(
                        title,
                        style = MaterialTheme.typography.labelMedium,
                        color = Palette.textSecondary,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.align(Alignment.Center).padding(tv(24)),
                    )
                }
                if (badge != null) {
                    Text(
                        badge,
                        style = MaterialTheme.typography.labelSmall,
                        color = Palette.accentInk,
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .padding(tv(12))
                            .clip(RoundedCornerShape(Tokens.Radius.pill.dp))
                            .background(Palette.accent)
                            .padding(horizontal = tv(12), vertical = 1.dp),
                    )
                }
                if (watched > 0f) {
                    ProgressBar(watched, Modifier.align(Alignment.BottomCenter))
                }
            }
            Text(
                title,
                style = MaterialTheme.typography.labelMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(start = tv(8), end = tv(8), top = tv(12)),
            )
            Text(
                detail.orEmpty(),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.textMuted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(start = tv(8), end = tv(8), bottom = tv(8)),
            )
        }
    }
}

/**
 * A titled row that scrolls sideways. Left and right stay in it, and coming
 * back to it from another rail lands on the card last used in it.
 */
fun <T> LazyListScope.rail(
    key: String,
    title: String?,
    items: List<T>,
    itemKey: (T) -> Any,
    item: @Composable (index: Int, T) -> Unit,
) {
    if (items.isEmpty()) {
        return
    }
    item(key = key) {
        Column(Modifier.padding(bottom = tv(24))) {
            if (title != null) {
                Text(
                    title,
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.padding(start = Tv.focusRoom),
                )
            }
            LazyRow(
                state = rememberLazyListState(),
                contentPadding = PaddingValues(horizontal = Tv.focusRoom, vertical = tv(24)),
                horizontalArrangement = Arrangement.spacedBy(tv(32)),
                modifier = Modifier.fillMaxWidth().focusRestorer(),
            ) {
                items(items.size, key = { itemKey(items[it]) }) { item(it, items[it]) }
            }
        }
    }
}

/** A button: raised, or the accent colour for a screen's main action. */
@Composable
fun TvButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    focusKey: String? = null,
    first: Boolean = false,
    primary: Boolean = false,
    icon: androidx.compose.ui.graphics.vector.ImageVector? = null,
) {
    Pressable(
        onClick = onClick,
        modifier = modifier,
        focusKey = focusKey,
        first = first,
        ring = when {
            primary -> Palette.text
            else -> Palette.accent
        },
    ) {
        val ink = when {
            primary -> Palette.accentInk
            else -> Palette.text
        }
        Row(
            Modifier
                .background(
                    when {
                        primary -> Palette.accent
                        else -> Palette.surfaceRaised
                    },
                )
                .padding(horizontal = tv(32), vertical = tv(12)),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(tv(12)),
        ) {
            icon?.let { Icon(it, contentDescription = null, tint = ink, modifier = Modifier.size(tv(32))) }
            Text(
                label,
                style = MaterialTheme.typography.labelLarge,
                color = ink,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** One level above a screen, and the key of what focus lands on when going up to it. */
data class Crumb(val label: String, val onClick: () -> Unit)

/**
 * Where this screen is, as a button per level above it: `‹ TV Shows › Some
 * Folder`. The screen's own name is its heading, so it isn't repeated here.
 * It's the place, not the way here: Back already retraces that.
 */
@Composable
fun Crumbs(crumbs: List<Crumb>, modifier: Modifier = Modifier) {
    Row(modifier.padding(bottom = tv(16)), verticalAlignment = Alignment.CenterVertically) {
        crumbs.forEachIndexed { i, crumb ->
            if (i > 0) {
                Text(
                    "›",
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.textMuted,
                    modifier = Modifier.padding(horizontal = tv(8)),
                )
            }
            Pressable(onClick = crumb.onClick, focusKey = "crumb-$i") { focused ->
                Row(
                    Modifier
                        .background(
                            when {
                                focused -> Palette.surfaceRaised
                                else -> Color.Transparent
                            },
                        )
                        .padding(horizontal = tv(16), vertical = tv(8)),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (i == 0) {
                        Icon(
                            TvIcons.Back,
                            contentDescription = null,
                            tint = Palette.textSecondary,
                            modifier = Modifier.size(tv(28)).padding(end = 2.dp),
                        )
                        Spacer(Modifier.width(tv(8)))
                    }
                    Text(
                        crumb.label,
                        style = MaterialTheme.typography.bodyMedium,
                        color = when {
                            focused -> Palette.text
                            else -> Palette.textSecondary
                        },
                    )
                }
            }
        }
    }
}

@Composable
fun Loading(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(color = Palette.accent)
    }
}

/** A problem in words, with what can be done about it; Try again has focus. */
@Composable
fun Problem(
    title: String,
    message: String,
    onRetry: () -> Unit,
    otherLabel: String? = null,
    onOther: () -> Unit = {},
    above: @Composable () -> Unit = {},
) {
    Box(Modifier.fillMaxSize().padding(horizontal = Tv.safeSide, vertical = Tv.safeTopBottom)) {
        Box(Modifier.align(Alignment.TopStart)) {
            above()
        }
        Column(
            Modifier.align(Alignment.Center),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(title, style = MaterialTheme.typography.headlineMedium, textAlign = TextAlign.Center)
            Spacer(Modifier.height(tv(24)))
            Text(message, color = Palette.missing, textAlign = TextAlign.Center)
            Spacer(Modifier.height(tv(32)))
            Row(horizontalArrangement = Arrangement.spacedBy(tv(24))) {
                TvButton("Try again", onClick = onRetry, focusKey = "retry", first = true)
                if (otherLabel != null) {
                    TvButton(otherLabel, onClick = onOther, focusKey = "other")
                }
            }
        }
    }
}

/** `2020 · Drama · 1 h 52 min`, skipping what isn't known. */
fun facts(vararg parts: String?): String = parts.filterNot { it.isNullOrEmpty() }.joinToString(" · ")
