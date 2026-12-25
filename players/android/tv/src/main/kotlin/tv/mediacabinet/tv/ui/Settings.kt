package tv.mediacabinet.tv.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import tv.mediacabinet.core.playback.OptionState
import tv.mediacabinet.core.playback.PlaybackOption
import tv.mediacabinet.core.playback.playbackGroups
import tv.mediacabinet.core.playback.turned
import tv.mediacabinet.tv.AppModel
import tv.mediacabinet.tv.BuildConfig

/** The same words as the TV app's Settings (`players/web/src/screens/Settings.tsx`). */
private fun status(state: OptionState) = when (state) {
    OptionState.On -> "On"
    OptionState.Off -> "Off, the server converts it"
    OptionState.Always -> "Always available"
    OptionState.Unsupported -> "Not supported here"
    OptionState.Failed -> "Didn't play here. Turn on to try again"
}

/**
 * Settings for this TV: every format, with what it plays, to turn off one that
 * plays badly so the server converts it, or try one again that didn't play.
 */
@Composable
fun SettingsScreen(model: AppModel) {
    val caps = model.caps
    // Read again after each change; they're small and stored on the TV.
    var version by remember { mutableIntStateOf(0) }
    val settings = remember(version) { caps.settings() }
    val failures = remember(version) { caps.remembered() }
    val groups = remember(version) { playbackGroups(caps.known, caps.device(), settings, failures) }
    val changed = { version++ }

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = Tv.safeSide, vertical = Tv.safeTopBottom),
    ) {
        item(key = "top") {
            Column {
                Crumbs(listOf(Crumb("Close") { model.back() }))
                Text("Settings", style = MaterialTheme.typography.headlineMedium)
                Text(
                    "Playback on this TV. Settings here are for this TV only.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.textSecondary,
                )
            }
        }
        for (group in groups) {
            item(key = group.title) {
                GroupTitle(group.title)
            }
            items(group.options.size, key = { "${group.options[it].item.kind}:${group.options[it].item.value}" }) { i ->
                val option = group.options[i]
                OptionRow(option, first = group == groups.first() && i == 0) { on ->
                    if (option.state == OptionState.Failed && on) {
                        caps.forget(option.item)
                    }
                    caps.saveSettings(settings.turned(option.item, on))
                    changed()
                }
            }
        }
        item(key = "sound") {
            Column {
                GroupTitle("Sound")
                SettingRow(
                    key = "stereo",
                    name = "Stereo only",
                    status = when {
                        settings.stereo -> "On"
                        else -> "Off"
                    },
                    on = settings.stereo,
                    onChange = {
                        caps.saveSettings(settings.copy(stereo = it))
                        changed()
                    },
                )
            }
        }
        item(key = "about") {
            Column {
                GroupTitle("About this TV")
                Fact("App version", BuildConfig.VERSION_NAME)
                Fact("Server", model.account.server.toString())
                Fact("Name", model.account.deviceName)
                Fact("Turned off here", settings.off.joinToString { it.value }.ifEmpty { "Nothing" })
                Fact("Didn't play here", failures.joinToString { it.describe() }.ifEmpty { "Nothing" })
            }
        }
    }
}

@Composable
private fun GroupTitle(title: String) {
    Text(
        title.uppercase(),
        style = MaterialTheme.typography.labelMedium,
        color = Palette.textMuted,
        modifier = Modifier.padding(top = tv(48), bottom = tv(16)),
    )
}

@Composable
private fun OptionRow(option: PlaybackOption, first: Boolean, onChange: (Boolean) -> Unit) {
    val key = "${option.item.kind}:${option.item.value}"
    when (option.state) {
        // Always there, so it can't be turned off; nothing to turn on when unsupported.
        OptionState.Always, OptionState.Unsupported -> SettingRow(key, option.name, status(option.state), first = first)
        else -> SettingRow(key, option.name, status(option.state), on = option.state == OptionState.On, first = first, onChange = onChange)
    }
}

/** A row that switches when pressed, or only says how it is when `on` is null. */
@Composable
private fun SettingRow(
    key: String,
    name: String,
    status: String,
    on: Boolean? = null,
    first: Boolean = false,
    onChange: (Boolean) -> Unit = {},
) {
    Pressable(
        onClick = {
            if (on != null) {
                onChange(!on)
            }
        },
        modifier = Modifier.fillMaxWidth().padding(bottom = tv(8)),
        focusKey = key,
        first = first,
        scale = 1.02f,
    ) { focused ->
        Row(
            Modifier
                .fillMaxWidth()
                .background(
                    when {
                        focused -> Palette.surfaceRaised
                        else -> Palette.surface
                    },
                )
                .padding(horizontal = tv(32), vertical = tv(16)),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(tv(32)),
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    name,
                    style = MaterialTheme.typography.titleMedium,
                    color = when {
                        on != null -> Palette.text
                        else -> Palette.textSecondary
                    },
                )
                Text(status, style = MaterialTheme.typography.bodySmall, color = Palette.textMuted)
            }
            if (on != null) {
                Switch(on)
            }
        }
    }
}

/** A drawn switch; the row it's in is what gets pressed. */
@Composable
private fun Switch(on: Boolean) {
    Row(
        Modifier
            .width(tv(88))
            .background(
                when {
                    on -> Palette.accent
                    else -> Palette.borderControl
                },
                androidx.compose.foundation.shape.RoundedCornerShape(50),
            )
            .padding(tv(6)),
        horizontalArrangement = when {
            on -> Arrangement.End
            else -> Arrangement.Start
        },
    ) {
        Icon(
            TvIcons.Check,
            contentDescription = null,
            tint = when {
                on -> Palette.accentInk
                else -> Color.Transparent
            },
            modifier = Modifier
                .size(tv(36))
                .background(Palette.text, androidx.compose.foundation.shape.CircleShape)
                .padding(tv(6)),
        )
    }
}

@Composable
private fun Fact(name: String, value: String) {
    Row(Modifier.fillMaxWidth().padding(vertical = tv(8)), horizontalArrangement = Arrangement.spacedBy(tv(32))) {
        Text(name, style = MaterialTheme.typography.bodyMedium, color = Palette.textMuted, modifier = Modifier.width(tv(400)))
        Text(value, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
    }
}
