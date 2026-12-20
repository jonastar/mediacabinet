package tv.mediacabinet.phone.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.airDate
import tv.mediacabinet.core.api.About
import tv.mediacabinet.core.api.Episode
import tv.mediacabinet.core.api.EpisodeList
import tv.mediacabinet.core.api.NumberStyle
import tv.mediacabinet.core.api.Presence
import tv.mediacabinet.core.episodeBadge
import tv.mediacabinet.core.runtimeLabel
import tv.mediacabinet.core.seasonName
import tv.mediacabinet.phone.AppModel
import tv.mediacabinet.phone.Screen
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

private data class EpisodePage(val episodes: EpisodeList, val about: About?)

/** `Season 1 · Episode 3`, or the plain number in an ordering without seasons. */
private fun position(episode: Episode): String {
    val n = episode.number
    val number = n?.number ?: return "Episode"
    val season = n.season
    if (n.style == NumberStyle.Season && season != null) {
        return "${seasonName(season)} · Episode $number"
    }
    return "Episode $number"
}

/** One episode: what it is, playing it, and the ones before and after it. */
@Composable
fun EpisodeScreen(model: AppModel, seriesId: Long, itemId: Long, seriesTitle: String) {
    var attempt by remember { mutableIntStateOf(0) }
    val api = remember(model.account.server) { model.api() }
    val load by rememberLoad(itemId, attempt) {
        coroutineScope {
            val about = async {
                try {
                    api.about(itemId)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    null
                }
            }
            // In the ordering the viewer picked, so previous and next match the series page.
            EpisodePage(api.episodes(seriesId), about.await())
        }
    }
    val list = rememberLazyListState()

    Column(Modifier.fillMaxSize()) {
        PageBar(seriesTitle, onBack = { model.back() })
        when (val state = load) {
            Load.Loading -> Loading()
            is Load.Failed -> Problem("Couldn't load this episode", state.message, onRetry = { attempt++ })
            is Load.Ready -> {
                val (episodes, about) = state.value
                val entries = episodes.entries.filterNot { it.isGap }
                val index = entries.indexOfFirst { it.itemId == itemId }
                if (index < 0) {
                    Problem("This episode isn't in the show any more", "It may have been removed.", onRetry = { attempt++ })
                    return@Column
                }
                val episode = entries[index]
                val upNextId = episodes.upNext?.let { episodes.entries.getOrNull(it.toInt())?.itemId }
                // Replaces this page rather than stacking, so back returns to the series.
                val go = { other: Episode ->
                    model.back()
                    model.open(Screen.Episode(seriesId, other.itemId, seriesTitle))
                }
                LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = Tokens.Space.space32.dp)) {
                    item(key = "header") {
                        Column(Modifier.padding(horizontal = Tokens.Space.space16.dp)) {
                            Artwork(
                                api.artwork(episode.itemId, episode.artwork, "still"),
                                Modifier.fillMaxWidth().aspectRatio(16f / 9f),
                            )
                            Spacer(Modifier.height(Tokens.Space.space12.dp))
                            Text(position(episode), style = MaterialTheme.typography.labelMedium, color = Palette.textMuted)
                            Text(episode.title, style = MaterialTheme.typography.headlineMedium)
                            MetaLine(
                                episode.airsAt?.let { airDate(it, episode.airsTimeKnown) },
                                runtimeLabel(episode.runtimeSeconds),
                                about?.contentRating,
                            )
                            Spacer(Modifier.height(Tokens.Space.space16.dp))
                            if (episode.presence == Presence.Present) {
                                WatchActions(
                                    api,
                                    episode.itemId,
                                    episode.watch,
                                    episode.runtimeSeconds,
                                    onPlay = { model.open(Screen.Player(episode.itemId, seriesTitle)) },
                                    onPlayedChanged = { attempt++ },
                                )
                            } else {
                                val badge = episodeBadge(episode, false)
                                Text(badge.label, color = toneColor(badge.tone))
                            }
                            episode.overview?.let {
                                Spacer(Modifier.height(Tokens.Space.space16.dp))
                                Text(it, color = Palette.textSecondary)
                            }
                            Credits(
                                "Director" to crewNames(about, "Director"),
                                "Writer" to crewNames(about, "Writer", "Screenplay", "Teleplay", "Story"),
                            )
                        }
                    }
                    castRail(api, about?.guests.orEmpty(), "Guest stars")
                    val neighbours = listOfNotNull(
                        entries.getOrNull(index - 1)?.let { "Previous" to it },
                        entries.getOrNull(index + 1)?.let { "Next" to it },
                    )
                    for ((label, other) in neighbours) {
                        item(key = "neighbour-$label") {
                            Column {
                                Text(
                                    label,
                                    style = MaterialTheme.typography.titleLarge,
                                    modifier = Modifier.padding(
                                        start = Tokens.Space.space16.dp,
                                        top = Tokens.Space.space24.dp,
                                    ),
                                )
                                EpisodeRow(
                                    model,
                                    other,
                                    upNext = other.itemId == upNextId,
                                    onOpen = { go(other) },
                                    onPlayedChanged = { attempt++ },
                                )
                            }
                        }
                    }
                    item(key = "series") {
                        Text(
                            "All episodes of $seriesTitle",
                            color = Palette.accent,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { openSeries(model, seriesId, seriesTitle) }
                                .padding(Tokens.Space.space16.dp),
                        )
                    }
                    item(key = "inset") {
                        Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
                    }
                }
            }
        }
    }
}

/** Back to the series page when that's where this came from, otherwise opens it. */
private fun openSeries(model: AppModel, seriesId: Long, title: String) {
    val below = model.stack.getOrNull(model.stack.lastIndex - 1)
    if (below is Screen.Series && below.id == seriesId) {
        model.back()
    } else {
        model.open(Screen.Series(seriesId, title))
    }
}
