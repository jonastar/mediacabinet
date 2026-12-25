package tv.mediacabinet.tv.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.foundation.focusGroup
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.api.Library
import tv.mediacabinet.tv.Screen

/** Whether the sidebar has focus, and a way to give it focus, on the section showing. */
class SidebarState {
    var hasFocus by mutableStateOf(false)
        internal set
    internal val current = FocusRequester()

    fun focus() {
        runCatching { current.requestFocus() }
    }
}

/** The strip is this wide; screens beside it start at `Tv.sidebarWidth`, with their own margin. */
private val STRIP = tv(192)

/**
 * Search, Home and the libraries down the left of every top-level screen: icons
 * while focus is elsewhere, widening over the screen, with names, when it comes
 * in. Arriving lands on the section showing, and Right goes back to where focus was.
 */
@Composable
fun Sidebar(
    state: SidebarState,
    section: String,
    libraries: List<Library>,
    onSelect: (Screen) -> Unit,
    onSettings: () -> Unit,
    onChangeServer: () -> Unit,
) {
    val open = state.hasFocus
    val width by animateDpAsState(
        targetValue = when {
            open -> Tv.sidebarOpenWidth
            else -> STRIP
        },
        animationSpec = tween(Tokens.DurationMs.focus),
        label = "sidebar width",
    )
    // Arriving from the screen, focus starts on the section showing. Choosing one
    // shows a new screen, so this is forgotten, and the new section is current again.
    var arrivals by remember { mutableIntStateOf(0) }
    Column(
        Modifier
            .fillMaxHeight()
            .width(width)
            .background(
                when {
                    open -> Brush.horizontalGradient(
                        0.7f to Palette.bg.copy(alpha = 0.97f),
                        1f to Palette.bg.copy(alpha = 0f),
                    )
                    else -> Brush.horizontalGradient(listOf(Color.Transparent, Color.Transparent))
                },
            )
            .onFocusChanged {
                if (it.hasFocus && !state.hasFocus) {
                    arrivals++
                }
                state.hasFocus = it.hasFocus
            }
            // Only Right leaves it, back to the screen.
            .focusProperties {
                onExit = {
                    if (requestedFocusDirection.isArrow() && requestedFocusDirection != FocusDirection.Right) {
                        cancelFocusChange()
                    }
                }
            }
            .focusGroup()
            .focusRestorer(state.current)
            .focusGroup()
            .padding(start = tv(80), top = Tv.safeTopBottom, bottom = Tv.safeTopBottom),
    ) {
        val item = @Composable { key: String, label: String, icon: ImageVector, onClick: () -> Unit ->
            SideItem(
                label = label,
                icon = icon,
                current = key == section,
                open = open,
                modifier = when (key) {
                    section -> Modifier.focusRequester(state.current)
                    else -> Modifier
                },
                onClick = onClick,
            )
        }
        item("search", "Search", TvIcons.Search) { onSelect(Screen.Search) }
        item("home", "Home", TvIcons.Home) { onSelect(Screen.Home) }
        for (library in libraries) {
            item("library-${library.id}", library.name, TvIcons.library(library.kind)) {
                onSelect(Screen.Library(library.id, library.name, library.kind))
            }
        }
        Spacer(Modifier.weight(1f))
        item("settings", "Settings", TvIcons.Gear, onSettings)
        item("leave", "Change server", TvIcons.SignOut, onChangeServer)
    }
    // Focus lands on the section showing whenever it comes in, wherever from.
    LaunchedEffect(arrivals) {
        if (arrivals > 0) {
            withFrameNanos {}
            state.focus()
        }
    }
}

@Composable
private fun SideItem(
    label: String,
    icon: ImageVector,
    current: Boolean,
    open: Boolean,
    modifier: Modifier,
    onClick: () -> Unit,
) {
    Pressable(onClick = onClick, modifier = modifier.padding(bottom = tv(8))) { focused ->
        val ink = when {
            current -> Palette.accentHover
            focused -> Palette.text
            else -> Palette.textSecondary
        }
        Row(
            Modifier
                .background(
                    when {
                        focused -> Palette.surfaceRaised
                        else -> Color.Transparent
                    },
                )
                .padding(horizontal = tv(16), vertical = tv(12)),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(icon, contentDescription = label.takeIf { !open }, tint = ink, modifier = Modifier.size(tv(40)))
            if (open) {
                Text(
                    label,
                    style = MaterialTheme.typography.labelMedium,
                    color = ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(start = tv(24)).width(tv(260)),
                )
            }
        }
    }
}

/** Back on Home asks before leaving the app (`docs/design-language.md`). */
@Composable
fun LeaveDialog(onLeave: () -> Unit, onStay: () -> Unit) {
    BackHandler(onBack = onStay)
    val stay = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        withFrameNanos {}
        runCatching { stay.requestFocus() }
    }
    Box(
        Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.7f)),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            Modifier
                .background(Palette.surface, RoundedCornerShape(Tv.cardRadius))
                .padding(tv(48))
                // Focus stays in the question until it's answered.
                .focusProperties {
                    onExit = {
                        if (requestedFocusDirection.isArrow()) {
                            cancelFocusChange()
                        }
                    }
                }
                .focusGroup(),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text("Leave Media Cabinet?", style = MaterialTheme.typography.headlineMedium)
            Spacer(Modifier.height(tv(32)))
            Row(horizontalArrangement = Arrangement.spacedBy(tv(24))) {
                TvButton("Stay", onClick = onStay, modifier = Modifier.focusRequester(stay), primary = true)
                TvButton("Leave", onClick = onLeave)
            }
        }
    }
}
