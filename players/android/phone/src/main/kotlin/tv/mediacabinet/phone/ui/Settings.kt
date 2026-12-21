package tv.mediacabinet.phone.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.toggleable
import androidx.compose.ui.unit.dp
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.playback.OptionState
import tv.mediacabinet.core.playback.PlaybackOption
import tv.mediacabinet.core.playback.playbackGroups
import tv.mediacabinet.core.playback.turned
import tv.mediacabinet.phone.AppModel
import tv.mediacabinet.phone.BuildConfig

/** The same words as the TV app's Settings (`players/web/src/screens/Settings.tsx`). */
private fun status(state: OptionState) = when (state) {
    OptionState.On -> "On"
    OptionState.Off -> "Off, the server converts it"
    OptionState.Always -> "Always available"
    OptionState.Unsupported -> "Not supported here"
    OptionState.Failed -> "Didn't play here. Turn on to try again"
}

/**
 * Settings for this phone: every format, with what it plays, to turn off one
 * that plays badly so the server converts it, or try one again that didn't play.
 */
@Composable
fun SettingsScreen(model: AppModel) {
    val caps = model.caps
    // Read again after each change; they're small and stored on the phone.
    var version by remember { mutableIntStateOf(0) }
    val settings = remember(version) { caps.settings() }
    val failures = remember(version) { caps.remembered() }
    val groups = remember(version) { playbackGroups(caps.known, caps.device(), settings, failures) }
    val changed = { version++ }

    Column(Modifier.fillMaxSize()) {
        PageBar("Settings", onBack = { model.back() })
        LazyColumn(Modifier.fillMaxSize().navigationBarsPadding()) {
            item {
                Text(
                    "Playback on this phone. Settings here are for this phone only.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.textMuted,
                    modifier = Modifier.padding(horizontal = Tokens.Space.space16.dp, vertical = Tokens.Space.space8.dp),
                )
            }
            for (group in groups) {
                item(key = group.title) {
                    GroupTitle(group.title)
                }
                items(group.options, key = { "${it.item.kind}:${it.item.value}" }) { option ->
                    OptionRow(option) { on ->
                        if (option.state == OptionState.Failed && on) {
                            caps.forget(option.item)
                        }
                        caps.saveSettings(settings.turned(option.item, on))
                        changed()
                    }
                }
            }
            item {
                GroupTitle("Sound")
                SettingRow(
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
            item {
                GroupTitle("About this phone")
                Fact("App version", BuildConfig.VERSION_NAME)
                Fact("Server", model.account.server.toString())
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
        modifier = Modifier.padding(
            start = Tokens.Space.space16.dp,
            end = Tokens.Space.space16.dp,
            top = Tokens.Space.space24.dp,
            bottom = Tokens.Space.space8.dp,
        ),
    )
}

@Composable
private fun OptionRow(option: PlaybackOption, onChange: (Boolean) -> Unit) {
    when (option.state) {
        // Always there, so it can't be turned off: a lock instead of a switch.
        OptionState.Always -> SettingRow(option.name, status(option.state), locked = true)
        // Greyed out: there's nothing here to turn on.
        OptionState.Unsupported -> SettingRow(option.name, status(option.state), enabled = false)
        else -> SettingRow(option.name, status(option.state), on = option.state == OptionState.On, onChange = onChange)
    }
}

@Composable
private fun SettingRow(
    name: String,
    status: String,
    on: Boolean? = null,
    locked: Boolean = false,
    enabled: Boolean = true,
    onChange: (Boolean) -> Unit = {},
) {
    val toggles = on != null && enabled
    Row(
        Modifier
            .fillMaxWidth()
            .then(
                when {
                    toggles -> Modifier.toggleable(value = on == true, role = Role.Switch, onValueChange = onChange)
                    else -> Modifier
                },
            )
            .padding(horizontal = Tokens.Space.space16.dp, vertical = Tokens.Space.space12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space16.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                name,
                style = MaterialTheme.typography.bodyLarge,
                color = when {
                    enabled -> Palette.text
                    else -> Palette.textMuted
                },
            )
            Text(status, style = MaterialTheme.typography.bodySmall, color = Palette.textMuted)
        }
        when {
            locked -> Icon(Icons.Default.Lock, contentDescription = null, tint = Palette.textMuted, modifier = Modifier.size(20.dp))
            on != null && enabled -> Switch(
                checked = on,
                // The row toggles it, so the whole row is the target.
                onCheckedChange = null,
                colors = SwitchDefaults.colors(checkedTrackColor = Palette.accent, checkedThumbColor = Palette.accentInk),
            )
        }
    }
}

@Composable
private fun Fact(name: String, value: String) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = Tokens.Space.space16.dp, vertical = Tokens.Space.space8.dp),
        horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space16.dp),
    ) {
        Text(name, style = MaterialTheme.typography.bodyMedium, color = Palette.textMuted, modifier = Modifier.weight(0.4f))
        Text(value, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(0.6f))
    }
}
