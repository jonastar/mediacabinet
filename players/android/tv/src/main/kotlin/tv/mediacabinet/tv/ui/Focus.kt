package tv.mediacabinet.tv.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.scale
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.tv.Entry

// The focus rules of docs/design-language.md: something is always focused, each
// screen says where focus starts, and coming back lands where it was.

/**
 * Where focus is on one screen. It's kept on the screen's stack entry, so
 * coming back to the screen puts focus back on the same thing.
 */
class FocusMemory(private val entry: Entry) {
    /** Focus has been placed on this showing of the screen, so nothing else takes it. */
    var placed = false

    val wanted: String?
        get() = entry.focus

    /** Starts focus on `key` on the first showing, rather than on the screen's first thing. */
    fun prefer(key: String) {
        if (entry.focus == null) {
            entry.focus = key
        }
    }

    fun focused(key: String) {
        entry.focus = key
        placed = true
    }
}

val LocalFocusMemory = compositionLocalOf<FocusMemory?> { null }

/**
 * Whether a focus change is the remote's arrows moving it, rather than focus
 * being put somewhere by code, which a group shouldn't stop.
 */
fun FocusDirection.isArrow(): Boolean =
    this == FocusDirection.Left || this == FocusDirection.Right || this == FocusDirection.Up || this == FocusDirection.Down

/**
 * Gives a focusable thing a key, so focus comes back to it: when the screen
 * shows again with this key last focused, or for the first time with `first`.
 * If what focus was on has gone, `first` takes it after a moment.
 * Goes before the focusable modifier, such as `clickable`.
 */
@Composable
fun Modifier.focusKey(key: String, first: Boolean = false): Modifier {
    val memory = LocalFocusMemory.current ?: return this
    val requester = remember { FocusRequester() }
    LaunchedEffect(memory, key, first) {
        val wanted = memory.wanted
        if (wanted != key && !first) {
            return@LaunchedEffect
        }
        // A frame for the thing to be placed; a few more as the fallback, for
        // the one wanted to turn up and take it first.
        val frames = when {
            wanted == null || wanted == key -> 1
            else -> 4
        }
        repeat(frames) {
            withFrameNanos {}
        }
        if (!memory.placed) {
            memory.placed = true
            runCatching { requester.requestFocus() }
        }
    }
    return focusRequester(requester).onFocusChanged {
        if (it.isFocused) {
            memory.focused(key)
        }
    }
}

/**
 * Something to press, with the TV focus effect: 1.08 scale and an accent ring
 * over 150 ms. `scale` is 1.02 for full-width rows, which would otherwise leave
 * the safe area. `content` is told when it's focused, to change its colours.
 */
@Composable
fun Pressable(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    focusKey: String? = null,
    first: Boolean = false,
    shape: Shape = RoundedCornerShape(Tv.controlRadius),
    scale: Float = Tv.focusScale,
    ring: Color = Palette.accent,
    onFocus: () -> Unit = {},
    content: @Composable BoxScope.(focused: Boolean) -> Unit,
) {
    var focused by remember { mutableStateOf(false) }
    val shown by animateFloatAsState(
        targetValue = when {
            focused -> scale
            else -> 1f
        },
        animationSpec = tween(Tokens.DurationMs.focus),
        label = "focus scale",
    )
    val ringColor by animateColorAsState(
        targetValue = when {
            focused -> ring
            else -> Color.Transparent
        },
        animationSpec = tween(Tokens.DurationMs.focus),
        label = "focus ring",
    )
    val keyed = when (focusKey) {
        null -> Modifier
        else -> Modifier.focusKey(focusKey, first)
    }
    Box(
        modifier
            .then(keyed)
            .onFocusChanged {
                focused = it.isFocused
                if (it.isFocused) {
                    onFocus()
                }
            }
            // Scaled when drawn, not as a layer: a layer's scale changes the
            // bounds that scrolling brings into view, so each move along a rail
            // nudged the page up and down while the card grew.
            .drawWithContent {
                scale(shown) {
                    this@drawWithContent.drawContent()
                }
            }
            .border(Tv.focusRing, ringColor, shape)
            .clip(shape)
            .clickable(interactionSource = null, indication = null, onClick = onClick),
    ) {
        content(focused)
    }
}
