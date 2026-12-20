package tv.mediacabinet.phone.ui

import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.api.About
import tv.mediacabinet.core.api.Api
import tv.mediacabinet.core.api.Credit
import tv.mediacabinet.core.api.LinkedFile
import tv.mediacabinet.core.api.MovieDetail
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.resolution
import tv.mediacabinet.core.runtimeLabel
import tv.mediacabinet.phone.AppModel
import tv.mediacabinet.phone.Screen
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

private data class MoviePage(val movie: MovieDetail, val about: About?)

/** A movie, or a video of a folder library: what it is, and playing it. */
@Composable
fun MovieScreen(model: AppModel, movieId: Long, title: String) {
    var attempt by remember { mutableIntStateOf(0) }
    val api = remember(model.account.server) { model.api() }
    val load by rememberLoad(movieId, attempt) {
        coroutineScope {
            // Cast and crew are extra: the page works without them, as folder videos have none.
            val about = async {
                try {
                    api.about(movieId)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    null
                }
            }
            MoviePage(api.movie(movieId), about.await())
        }
    }
    val list = rememberLazyListState()

    Column(Modifier.fillMaxSize()) {
        PageBar(title, onBack = { model.back() })
        when (val state = load) {
            Load.Loading -> Loading()
            is Load.Failed -> Problem("Couldn't load this movie", state.message, onRetry = { attempt++ })
            is Load.Ready -> {
                val (movie, about) = state.value
                val present = movie.files.filter { it.status == "present" }
                LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = Tokens.Space.space32.dp)) {
                    item(key = "header") {
                        Column(Modifier.padding(horizontal = Tokens.Space.space16.dp)) {
                            Artwork(
                                api.artwork(movie.id, movie.artwork, "backdrop", "thumbnail", "poster"),
                                Modifier.fillMaxWidth().aspectRatio(16f / 9f),
                            )
                            Spacer(Modifier.height(Tokens.Space.space12.dp))
                            Text(movie.title, style = MaterialTheme.typography.headlineMedium)
                            MetaLine(
                                movie.year?.toString(),
                                movie.genres.firstOrNull(),
                                runtimeLabel(movie.runtimeSeconds),
                                about?.contentRating,
                            )
                            about?.tagline?.let {
                                Spacer(Modifier.height(Tokens.Space.space8.dp))
                                Text(it, style = MaterialTheme.typography.titleMedium, color = Palette.textSecondary)
                            }
                            Spacer(Modifier.height(Tokens.Space.space16.dp))
                            if (present.isNotEmpty()) {
                                WatchActions(
                                    api,
                                    movie.id,
                                    movie.watch,
                                    movie.runtimeSeconds,
                                    onPlay = { model.open(Screen.Player(movie.id, movie.title)) },
                                    onPlayedChanged = { attempt++ },
                                )
                            } else {
                                Text(
                                    when {
                                        movie.presence == Presence.Offline -> "File offline"
                                        else -> "Not in library"
                                    },
                                    color = Palette.textMuted,
                                )
                            }
                            movie.overview?.let {
                                Spacer(Modifier.height(Tokens.Space.space16.dp))
                                Text(it, color = Palette.textSecondary)
                            }
                            Credits(
                                "Director" to crewNames(about, "Director"),
                                "Writer" to crewNames(about, "Screenplay", "Writer"),
                                "Studio" to about?.studios?.firstOrNull(),
                            )
                        }
                    }
                    if (present.size > 1) {
                        item(key = "versions") {
                            Column(Modifier.padding(horizontal = Tokens.Space.space16.dp)) {
                                Section("Versions")
                                for (file in present) {
                                    Text(versionName(file), style = MaterialTheme.typography.bodyMedium)
                                }
                                Text(
                                    "Choose one in the player.",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = Palette.textMuted,
                                )
                            }
                        }
                    }
                    castRail(api, about?.cast.orEmpty())
                    item(key = "inset") {
                        Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
                    }
                }
            }
        }
    }
}

/** `Extended · 4K`, `Main version` when nothing sets it apart. */
fun versionName(file: LinkedFile): String =
    listOfNotNull(file.edition, resolution(file.height, file.width), file.part?.let { "part $it" })
        .joinToString(" · ")
        .ifEmpty { "Main version" }

/** The crew in these jobs, each name once, as `web/src/lib/people.ts` does. */
fun crewNames(about: About?, vararg jobs: String): String? =
    about?.crew.orEmpty()
        .filter { it.role in jobs }
        .map { it.name }
        .distinct()
        .joinToString(", ")
        .ifEmpty { null }

@Composable
fun Section(title: String) {
    Text(
        title,
        style = MaterialTheme.typography.titleLarge,
        modifier = Modifier.padding(top = Tokens.Space.space24.dp, bottom = Tokens.Space.space8.dp),
    )
}

/** `Director  Lana Wachowski`, a line each, for what's known. */
@Composable
fun Credits(vararg lines: Pair<String, String?>) {
    val known = lines.filter { it.second != null }
    if (known.isEmpty()) {
        return
    }
    Spacer(Modifier.height(Tokens.Space.space16.dp))
    for ((label, value) in known) {
        Row(Modifier.padding(vertical = 2.dp)) {
            Text(label, color = Palette.textMuted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.width(88.dp))
            Text(value!!, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/** People in billing order, with photos where there are any. */
fun LazyListScope.castRail(api: Api, cast: List<Credit>, title: String = "Cast") {
    if (cast.isEmpty()) {
        return
    }
    item(key = "cast-$title") {
        Column {
            Text(
                title,
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.padding(
                    start = Tokens.Space.space16.dp,
                    top = Tokens.Space.space24.dp,
                    bottom = Tokens.Space.space8.dp,
                ),
            )
            LazyRow(
                contentPadding = PaddingValues(horizontal = Tokens.Space.space16.dp),
                horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
            ) {
                items(cast.size, key = { "${cast[it].personId}-$it" }) {
                    val person = cast[it]
                    Column(Modifier.width(88.dp)) {
                        Artwork(
                            when {
                                person.hasPhoto -> api.url("/api/people/${person.personId}/photo")
                                else -> null
                            },
                            Modifier.fillMaxWidth().aspectRatio(1f).clip(CircleShape),
                        )
                        Spacer(Modifier.height(Tokens.Space.space4.dp))
                        Text(person.name, style = MaterialTheme.typography.labelMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        person.role?.let {
                            Text(
                                it,
                                style = MaterialTheme.typography.labelSmall,
                                color = Palette.textMuted,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
        }
    }
}
