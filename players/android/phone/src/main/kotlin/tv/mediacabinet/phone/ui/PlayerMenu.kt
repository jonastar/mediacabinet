package tv.mediacabinet.phone.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import tv.mediacabinet.core.Tokens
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

/** How a plan plays, in the words of `MODES` in the TV app, for a phone. */
fun modeLabel(mode: Mode): String = when (mode) {
    Mode.Direct -> "Playing the file directly"
    Mode.Remux -> "Repackaging for this phone"
    else -> "Converting for this phone"
}

private class Entry(
    val key: String,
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
    val remember = Group(null, listOf(Entry("remember", rememberLabel(plan), null, forTitle) { onForTitle(!forTitle) }))
    return when (menu) {
        PlayerMenu.Chapters -> listOf(
            Group(
                "Chapters",
                chapters.mapIndexed { i, c ->
                    Entry("${c.startSeconds}", chapterName(chapters, i), clock(c.startSeconds), i == chapter) {
                        onChapter(c.startSeconds)
                    }
                },
            ),
        )
        PlayerMenu.Audio -> listOfNotNull(
            Group(
                "Audio",
                version.audio.mapIndexed { i, track ->
                    Entry(
                        "${track.index}",
                        audioName(track, i),
                        listOfNotNull(channelLayout(track.channels), codecName(track.codec)).joinToString(" · "),
                        track.index == plan.audioStream,
                    ) { onChoose(choice.copy(audioStream = track.index)) }
                },
            ),
            Group(
                "Audio quality",
                plan.audioQualities.map { q ->
                    Entry("quality-${q.id}", q.label, null, q.id == plan.audioQuality) { onChoose(choice.copy(audioQuality = q.id)) }
                },
            ).takeIf { plan.audioQualities.size > 1 },
            remember,
        )
        PlayerMenu.Subtitles -> listOfNotNull(
            Group(
                "Subtitles",
                listOf(Entry("off", "Off", null, choice.subtitle == NO_SUBTITLES) { onChoose(choice.copy(subtitle = NO_SUBTITLES)) }) +
                    version.subtitles.mapIndexed { i, track ->
                        Entry(
                            track.id,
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
                        Entry("offset", delayLabel(it), null, false, adjust = { ms -> onDelay(it + ms) }) { onDelay(0) },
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
                    Entry(q.id, q.label, own.takeIf { q.id == "original" }, q.id == plan.quality) {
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
                            Entry("${option.fileId}", versionLabel(option), null, option.fileId == version.fileId) {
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
 * The list a chip opens, just above the chips, with a tick on what's in use.
 * It scrolls when it's taller than the room there.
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
    forTitle: Boolean,
    delay: Long?,
    onDelay: (Long) -> Unit,
    onChoose: (Choice) -> Unit,
    onForTitle: (Boolean) -> Unit,
    onChapter: (Double) -> Unit,
    modifier: Modifier = Modifier,
) {
    val shown = groups(menu, plan, versions, choice, chapters, chapter, forTitle, delay, onDelay, onChoose, onForTitle, onChapter)
    Column(
        modifier
            .width(320.dp)
            .heightIn(max = maxHeight)
            .clip(RoundedCornerShape(Tokens.Radius.card.dp))
            .background(Palette.surface.copy(alpha = 0.97f))
            // Taps on the list stay on it, rather than closing it.
            .pointerInput(Unit) { detectTapGestures {} }
            .verticalScroll(rememberScrollState())
            .padding(Tokens.Space.space8.dp),
    ) {
        for (group in shown) {
            group.title?.let { title ->
                Text(
                    title.uppercase(),
                    style = MaterialTheme.typography.labelMedium,
                    color = Palette.textMuted,
                    modifier = Modifier.padding(
                        start = Tokens.Space.space12.dp,
                        top = Tokens.Space.space8.dp,
                        bottom = Tokens.Space.space4.dp,
                    ),
                )
            }
            for (entry in group.entries) {
                when (entry.adjust) {
                    null -> MenuEntry(entry)
                    else -> Stepper(entry, entry.adjust)
                }
            }
            for (note in group.notes) {
                Text(
                    note,
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.textMuted,
                    modifier = Modifier.padding(horizontal = Tokens.Space.space12.dp, vertical = Tokens.Space.space4.dp),
                )
            }
        }
    }
}

@Composable
private fun MenuEntry(entry: Entry) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(Tokens.Radius.control.dp))
            .clickable(onClick = entry.pick)
            .padding(horizontal = Tokens.Space.space12.dp, vertical = Tokens.Space.space12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
    ) {
        Box(Modifier.size(20.dp)) {
            if (entry.selected) {
                Icon(PlayerIcons.Check, contentDescription = "In use", tint = Palette.accentHover)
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
        entry.note?.takeIf { it.isNotEmpty() }?.let {
            Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.textMuted)
        }
    }
}

/** A value with buttons either side, by 0.1 and 1 second. Tapping it puts it back to 0. */
@Composable
private fun Stepper(entry: Entry, adjust: (Long) -> Unit) {
    @Composable
    fun Step(text: String, name: String, ms: Long) {
        Box(
            Modifier
                .size(48.dp)
                .clip(RoundedCornerShape(Tokens.Radius.control.dp))
                .clickable(onClickLabel = name) { adjust(ms) },
            contentAlignment = Alignment.Center,
        ) {
            Text(text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = Color.White)
        }
    }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Step("−1", "1 second earlier", -10 * DELAY_STEP_MS)
        Step("−0.1", "0.1 seconds earlier", -DELAY_STEP_MS)
        Box(
            Modifier
                .weight(1f)
                .height(48.dp)
                .clip(RoundedCornerShape(Tokens.Radius.control.dp))
                .clickable(onClickLabel = "Back to 0", onClick = entry.pick),
            contentAlignment = Alignment.Center,
        ) {
            Text(entry.label, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Bold, color = Color.White)
        }
        Step("+0.1", "0.1 seconds later", DELAY_STEP_MS)
        Step("+1", "1 second later", 10 * DELAY_STEP_MS)
    }
}
