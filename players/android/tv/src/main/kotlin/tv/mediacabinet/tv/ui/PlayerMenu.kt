package tv.mediacabinet.tv.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.Dp
import tv.mediacabinet.core.api.Chapter
import tv.mediacabinet.core.api.Choice
import tv.mediacabinet.core.api.Mode
import tv.mediacabinet.core.api.PlayPlan
import tv.mediacabinet.core.api.Version
import tv.mediacabinet.core.audioName
import tv.mediacabinet.core.channelLayout
import tv.mediacabinet.core.clock
import tv.mediacabinet.core.codecName
import tv.mediacabinet.core.playback.DELAY_STEP_MS
import tv.mediacabinet.core.playback.NO_SUBTITLES
import tv.mediacabinet.core.playback.chapterName
import tv.mediacabinet.core.playback.delayLabel
import tv.mediacabinet.core.rememberLabel
import tv.mediacabinet.core.resolution
import tv.mediacabinet.core.subtitleName
import tv.mediacabinet.core.versionLabel

// The chip lists of players/web/src/screens/PlayerMenu.tsx, which is the reference.

/** The lists the player's chips open. */
enum class PlayerMenu { Chapters, Quality, Audio, Subtitles }

/** How a plan plays, in the words of `MODES` in the TV app. */
fun modeLabel(mode: Mode): String = when (mode) {
    Mode.Direct -> "Playing the file directly"
    Mode.Remux -> "Repackaging for this TV"
    else -> "Converting for this TV"
}

private class Entry(
    val label: String,
    /** Grey text after the label, such as `SDH`. */
    val note: String?,
    val selected: Boolean,
    /** For a value: moves it by this much, where `pick` puts it back to 0. */
    val adjust: ((Long) -> Unit)? = null,
    val pick: () -> Unit,
)

/** Without a title, it goes with the lists above it. */
private class Group(val title: String?, val entries: List<Entry>, val notes: List<String> = emptyList())

private fun groups(
    menu: PlayerMenu,
    plan: PlayPlan,
    versions: List<Version>,
    choice: Choice,
    chapters: List<Chapter>,
    chapter: Int,
    forTitle: Boolean,
    delay: Long?,
    onDelay: (Long) -> Unit,
    onChoose: (Choice) -> Unit,
    onForTitle: (Boolean) -> Unit,
    onChapter: (Double) -> Unit,
): List<Group> {
    val version = plan.version
    val remember = Group(null, listOf(Entry(rememberLabel(plan), null, forTitle) { onForTitle(!forTitle) }))
    return when (menu) {
        PlayerMenu.Chapters -> listOf(
            Group(
                "Chapters",
                chapters.mapIndexed { i, c ->
                    Entry(chapterName(chapters, i), clock(c.startSeconds), i == chapter) { onChapter(c.startSeconds) }
                },
            ),
        )
        PlayerMenu.Audio -> listOfNotNull(
            Group(
                "Audio",
                version.audio.mapIndexed { i, track ->
                    Entry(
                        audioName(track, i),
                        listOfNotNull(channelLayout(track.channels), codecName(track.codec)).joinToString(" · "),
                        track.index == plan.audioStream,
                    ) { onChoose(choice.copy(audioStream = track.index)) }
                },
            ),
            Group(
                "Audio quality",
                plan.audioQualities.map { q ->
                    Entry(q.label, null, q.id == plan.audioQuality) { onChoose(choice.copy(audioQuality = q.id)) }
                },
            ).takeIf { plan.audioQualities.size > 1 },
            remember,
        )
        PlayerMenu.Subtitles -> listOfNotNull(
            Group(
                "Subtitles",
                listOf(Entry("Off", null, choice.subtitle == NO_SUBTITLES) { onChoose(choice.copy(subtitle = NO_SUBTITLES)) }) +
                    version.subtitles.mapIndexed { i, track ->
                        Entry(
                            subtitleName(track, i),
                            listOfNotNull(
                                "Forced".takeIf { track.forced },
                                "SDH".takeIf { track.hearingImpaired },
                                "Picture".takeIf { !track.text },
                            ).joinToString(" · "),
                            choice.subtitle == track.id,
                        ) { onChoose(choice.copy(subtitle = track.id)) }
                    },
            ),
            delay?.let {
                Group(
                    "Offset",
                    listOf(
                        Entry(delayLabel(it), "OK for 0".takeIf { _ -> it != 0L }, false, adjust = { ms -> onDelay(it + ms) }) { onDelay(0) },
                    ),
                )
            },
            remember,
        )
        PlayerMenu.Quality -> {
            val own = resolution(version.height, version.width)
            // What the server can't convert smoothly is left out.
            val qualities = Group(
                "Quality",
                plan.qualities.filter { it.unavailable == null || it.id == plan.quality }.map { q ->
                    Entry(q.label, own.takeIf { q.id == "original" }, q.id == plan.quality) {
                        onChoose(choice.copy(quality = q.id, maxHeight = null))
                    }
                },
                notes = listOf("${modeLabel(plan.mode)}.") + plan.reasons,
            )
            when {
                versions.size < 2 -> listOf(qualities)
                else -> listOf(
                    Group(
                        "Version",
                        versions.map { option ->
                            Entry(versionLabel(option), null, option.fileId == version.fileId) {
                                // Tracks differ between files; start from the new file's defaults.
                                onChoose(
                                    Choice(
                                        audioQuality = choice.audioQuality,
                                        fileId = option.fileId,
                                        maxHeight = choice.maxHeight,
                                        quality = choice.quality,
                                    ),
                                )
                            }
                        },
                    ),
                    qualities,
                )
            }
        }
    }
}

/**
 * The list a chip opens, just above the chips, with a tick on what's in use,
 * where focus starts (`selected`). Up and down stay in the list.
 */
@Composable
fun PlayerMenuList(
    menu: PlayerMenu,
    plan: PlayPlan,
    versions: List<Version>,
    choice: Choice,
    chapters: List<Chapter>,
    chapter: Int,
    maxHeight: Dp,
    selected: FocusRequester,
    forTitle: Boolean,
    delay: Long?,
    onDelay: (Long) -> Unit,
    onChoose: (Choice) -> Unit,
    onForTitle: (Boolean) -> Unit,
    onChapter: (Double) -> Unit,
    modifier: Modifier = Modifier,
) {
    val shown = groups(menu, plan, versions, choice, chapters, chapter, forTitle, delay, onDelay, onChoose, onForTitle, onChapter)
    // The first entry in use takes focus, or the first entry when none is.
    val focusAt = shown.flatMap { it.entries }.let { all -> all.firstOrNull { it.selected } ?: all.firstOrNull() }
    Column(
        modifier
            .width(tv(560))
            .heightIn(max = maxHeight)
            .clip(RoundedCornerShape(Tv.cardRadius))
            .background(Palette.surface.copy(alpha = 0.97f))
            // Up and down stay in the list, and left and right only move the offset.
            .focusProperties {
                onExit = {
                    if (requestedFocusDirection.isArrow()) {
                        cancelFocusChange()
                    }
                }
            }
            .focusGroup()
            .verticalScroll(rememberScrollState())
            .padding(start = tv(16), end = tv(16), top = tv(20), bottom = tv(16)),
    ) {
        shown.forEachIndexed { index, group ->
            group.title?.let { title ->
                Text(
                    title.uppercase(),
                    style = MaterialTheme.typography.labelSmall,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 0.06.em,
                    color = Palette.textMuted,
                    modifier = Modifier.padding(
                        start = tv(20),
                        top = when (index) {
                            0 -> 0.dp
                            else -> tv(16)
                        },
                        bottom = tv(8),
                    ),
                )
            }
            for (entry in group.entries) {
                MenuEntry(
                    entry,
                    when (entry) {
                        focusAt -> Modifier.focusRequester(selected)
                        else -> Modifier
                    },
                )
            }
            for (note in group.notes) {
                Text(
                    note,
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.textMuted,
                    modifier = Modifier.padding(start = tv(20), end = tv(20), top = tv(8)),
                )
            }
        }
    }
}

@Composable
private fun MenuEntry(entry: Entry, modifier: Modifier) {
    // A value moves with left and right, faster when held.
    val keys = when (val adjust = entry.adjust) {
        null -> Modifier
        else -> Modifier.onPreviewKeyEvent { event ->
            val step = when (event.key) {
                Key.DirectionLeft -> -DELAY_STEP_MS
                Key.DirectionRight -> DELAY_STEP_MS
                else -> return@onPreviewKeyEvent false
            }
            if (event.type == KeyEventType.KeyDown) {
                adjust(step)
            }
            true
        }
    }
    Pressable(onClick = entry.pick, modifier = modifier.then(keys).padding(top = tv(4)).fillMaxWidth(), scale = 1.02f) { focused ->
        Row(
            Modifier
                .fillMaxWidth()
                .background(
                    when {
                        focused -> Palette.surfaceRaised
                        else -> Color.Transparent
                    },
                )
                .padding(horizontal = tv(20), vertical = tv(10)),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(tv(16)),
        ) {
            Box(Modifier.size(tv(26)), contentAlignment = Alignment.Center) {
                if (entry.selected) {
                    Icon(TvIcons.Check, contentDescription = "In use", tint = Palette.accentHover)
                } else if (entry.adjust != null) {
                    Text("−", style = MaterialTheme.typography.bodyLarge, color = Color.White)
                }
            }
            Text(
                entry.label,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = when {
                    entry.selected -> FontWeight.Bold
                    else -> FontWeight.SemiBold
                },
                color = when {
                    entry.selected -> Palette.accentHover
                    else -> Color.White
                },
            )
            if (entry.adjust != null) {
                Text("+", style = MaterialTheme.typography.bodyLarge, color = Color.White)
            }
            entry.note?.takeIf { it.isNotEmpty() }?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold, color = Palette.textMuted)
            }
        }
    }
}
