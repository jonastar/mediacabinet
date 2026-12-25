package tv.mediacabinet.tv.ui

import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import tv.mediacabinet.core.R
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.Tone

/** Colours from `design/tokens.json`, as Compose takes them. */
object Palette {
    val bg = Color(Tokens.Color.bg)
    val surface = Color(Tokens.Color.surface)
    val surfaceRaised = Color(Tokens.Color.surfaceRaised)
    val border = Color(Tokens.Color.border)
    val borderControl = Color(Tokens.Color.borderControl)
    val text = Color(Tokens.Color.text)
    val textSecondary = Color(Tokens.Color.textSecondary)
    val textMuted = Color(Tokens.Color.textMuted)
    val accent = Color(Tokens.Color.accent)
    val accentHover = Color(Tokens.Color.accentHover)
    val accentInk = Color(Tokens.Color.accentInk)
    val stateAvailable = Color(Tokens.Color.stateAvailable)
    val stateAttention = Color(Tokens.Color.stateAttention)
    val missing = Color(Tokens.Color.stateMissingText)
    val available = Color(Tokens.Color.stateAvailableText)
    val upcoming = Color(Tokens.Color.stateUpcomingText)
    val neutral = Color(Tokens.Color.stateNeutral)
}

/** A badge's colour, from the state colours. */
fun toneColor(tone: Tone): Color = when (tone) {
    Tone.Ready -> Palette.available
    Tone.Next -> Palette.accentHover
    Tone.Missing -> Palette.missing
    Tone.Upcoming -> Palette.upcoming
    Tone.Watched, Tone.Neutral -> Palette.textSecondary
}

/** A TV token, which is at 1920×1080, in Android TV's 960×540 dp. */
fun tv(px: Int): Dp = (px / 2f).dp

/** The TV layout tokens, halved. */
object Tv {
    val safeSide = tv(Tokens.TvLayout.safeSide)
    val safeTopBottom = tv(Tokens.TvLayout.safeTopBottom)
    val posterWidth = tv(Tokens.TvLayout.posterWidth)
    val posterHeight = tv(Tokens.TvLayout.posterHeight)
    val cardWidth = tv(Tokens.TvLayout.cardWidth)
    val cardHeight = tv(Tokens.TvLayout.cardHeight)
    val focusRing = tv(Tokens.TvLayout.focusRing)
    val focusScale = Tokens.TvLayout.focusScale.toFloat()
    val sidebarWidth = tv(Tokens.TvLayout.sidebarWidth)
    val sidebarOpenWidth = tv(Tokens.TvLayout.sidebarOpenWidth)
    val cardRadius = tv(Tokens.Radius.cardTv)
    val controlRadius = tv(Tokens.Radius.control)

    /** Room around a rail's cards for the focus ring and scale, which would be cut off. */
    val focusRoom = tv(48)
}

private fun manrope(weight: Int) = Font(
    R.font.manrope,
    weight = FontWeight(weight),
    variationSettings = FontVariation.Settings(FontVariation.weight(weight)),
)

val Manrope = FontFamily(manrope(400), manrope(500), manrope(600), manrope(700), manrope(800))

/** A TV type size, halved, as sp. Titles are 800 with tight tracking (-2%). */
private fun style(size: Int, weight: Int, tight: Boolean = false) = TextStyle(
    fontFamily = Manrope,
    fontSize = (size / 2f).sp,
    fontWeight = FontWeight(weight),
    lineHeight = (size / 2f * 1.4f).sp,
    letterSpacing = when {
        tight -> (size / 2f * -0.02f).sp
        else -> 0.sp
    },
)

/** Type sizes from the tokens' TV column. */
private val typography = Typography(
    displaySmall = style(Tokens.TvType.hero, 800, tight = true),
    headlineMedium = style(Tokens.TvType.page, 800, tight = true),
    titleLarge = style(Tokens.TvType.section, 700),
    titleMedium = style(Tokens.TvType.body, 700),
    bodyLarge = style(Tokens.TvType.body, 400),
    bodyMedium = style(Tokens.TvType.meta, 400),
    bodySmall = style(Tokens.TvType.small, 400),
    labelLarge = style(Tokens.TvType.body, 700),
    labelMedium = style(Tokens.TvType.meta, 700),
    labelSmall = style(Tokens.TvType.small, 600),
)

private val colors = darkColorScheme(
    primary = Palette.accent,
    onPrimary = Palette.accentInk,
    background = Palette.bg,
    onBackground = Palette.text,
    surface = Palette.bg,
    onSurface = Palette.text,
    surfaceVariant = Palette.surface,
    onSurfaceVariant = Palette.textSecondary,
    surfaceContainer = Palette.surface,
    surfaceContainerHigh = Palette.surfaceRaised,
    outline = Palette.border,
    error = Palette.missing,
)

/** Text is light unless it says otherwise: nothing here sits on a Material surface to set it. */
@Composable
fun CabinetTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = colors, typography = typography) {
        CompositionLocalProvider(LocalContentColor provides Palette.text, content = content)
    }
}
