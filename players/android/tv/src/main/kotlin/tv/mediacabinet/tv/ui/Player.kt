package tv.mediacabinet.tv.ui

import android.app.Activity
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import android.graphics.Typeface
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaSession
import androidx.media3.ui.compose.PlayerSurface
import androidx.media3.ui.compose.modifiers.resizeWithContentScale
import androidx.media3.ui.compose.state.rememberPresentationState
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import kotlinx.coroutines.delay
import tv.mediacabinet.core.api.Chapter
import tv.mediacabinet.core.api.Choice
import tv.mediacabinet.core.api.Mode
import tv.mediacabinet.core.api.PlayPlan
import tv.mediacabinet.core.api.Trickplay
import tv.mediacabinet.core.api.Version
import tv.mediacabinet.core.audioLabel
import tv.mediacabinet.core.clock
import tv.mediacabinet.core.episodeLine
import tv.mediacabinet.core.playback.NO_SUBTITLES
import tv.mediacabinet.core.playback.PlaybackSession
import tv.mediacabinet.core.playback.PreviewFrame
import tv.mediacabinet.core.playback.SystemPlayer
import tv.mediacabinet.core.playback.chapterAt
import tv.mediacabinet.core.playback.chapterName
import tv.mediacabinet.core.playback.nextChapter
import tv.mediacabinet.core.playback.previewFrame
import tv.mediacabinet.core.playback.previousChapter
import tv.mediacabinet.core.qualityLabel
import tv.mediacabinet.core.resolution
import tv.mediacabinet.core.subtitlesLabel
import tv.mediacabinet.tv.AppModel
import tv.mediacabinet.tv.Screen
import kotlin.math.abs
import kotlin.math.ceil

// Design D of the player, as players/web/src/screens/Player.tsx draws it, which
// is the reference: docs/design-language.md has the rules.

private const val SEEK_STEP = 10.0

/** The remote's fast-forward and rewind go further. */
private const val REMOTE_SEEK_STEP = 30.0
private const val HIDE_CONTROLS_MS = 4000L

/** A seek left waiting this long plays from there, so nobody is left stuck in it. */
private const val SEEK_COMMIT_MS = 5000L

/** How long before the end the next episode is offered. */
private const val UP_NEXT_SECONDS = 30.0

/** How long after the end the next episode starts by itself. */
private const val COUNTDOWN_SECONDS = 10

private val Scrim = Color.Black.copy(alpha = 0.55f)
private val Chip = Color(0xCC1F232C)

/**
 * What's over the picture. `Timeline` shows the bar without buttons, and
 * `Seeking` moves a target that plays once confirmed; with either, or none,
 * left and right seek. Only `Controls` lets them move focus.
 */
private enum class Overlay { Hidden, Timeline, Seeking, Controls }

/** Which of the player's states has the screen, most pressing first. */
private enum class Layer { Error, Loading, UpNext, Menu, Hidden, Timeline, Seeking, Controls }

private fun String.capitalised() = replaceFirstChar { it.uppercase() }

/** The quality chip's text, short to fit beside the others: `1080p`, or the preset's height. */
private fun qualityChip(plan: PlayPlan): String = when {
    plan.quality != "original" -> qualityLabel(plan).substringBefore(" · ")
    else -> resolution(plan.version.height, plan.version.width) ?: "Original"
}

/** Green plays the file, teal repackages it, amber converts it. */
private fun modeColor(mode: Mode): Color = when (mode) {
    Mode.Direct -> Palette.stateAvailable
    Mode.Remux -> Palette.accent
    else -> Palette.stateAttention
}

private val KeyEvent.isOk: Boolean
    get() = key == Key.DirectionCenter || key == Key.Enter || key == Key.NumPadEnter

@OptIn(UnstableApi::class)
@Composable
fun PlayerScreen(model: AppModel, screen: Screen.Player) {
    val context = LocalContext.current
    val itemId = screen.itemId
    val session = remember(itemId) {
        PlaybackSession(context.applicationContext, model.api(), model.http, itemId, model.caps).also { it.start() }
    }
    DisposableEffect(session) {
        onDispose { session.release() }
    }
    // The remote's media keys when another app has focus, and the Assistant.
    // Released before the session, which this one wraps.
    val mediaSession = remember(session) {
        MediaSession.Builder(context, SystemPlayer(session)).setId("player-${System.nanoTime()}").build()
    }
    DisposableEffect(mediaSession) {
        onDispose { mediaSession.release() }
    }
    KeepScreenOn()
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { session.enterBackground() }
    LifecycleEventEffect(Lifecycle.Event.ON_START) { session.leaveBackground() }

    val state by session.state.collectAsStateWithLifecycle()
    var position by remember { mutableDoubleStateOf(0.0) }
    var subtitle by remember { mutableStateOf("") }
    var overlay by remember { mutableStateOf(Overlay.Hidden) }
    var menu by remember { mutableStateOf<PlayerMenu?>(null) }
    var lastMenu by remember { mutableStateOf(PlayerMenu.Quality) }
    var seekAt by remember { mutableStateOf<Double?>(null) }
    var lastInput by remember { mutableLongStateOf(0L) }
    var dismissed by remember { mutableStateOf(false) }
    var countdown by remember { mutableIntStateOf(COUNTDOWN_SECONDS) }
    var versions by remember { mutableStateOf<List<Version>>(emptyList()) }

    LaunchedEffect(itemId) {
        versions = runCatching { model.api().versions(itemId) }.getOrDefault(emptyList())
    }
    LaunchedEffect(session) {
        while (true) {
            position = session.position()
            delay(250)
        }
    }
    LaunchedEffect(session) {
        while (true) {
            subtitle = session.subtitleText()
            // Finer than the position, for subtitles moved by 0.1 seconds.
            delay(100)
        }
    }

    val plan = state.plan
    val playing = plan?.context
    val next = playing?.next
    val duration = session.duration()
    val nearEnd = duration > 0 && position > 0 && duration - position <= UP_NEXT_SECONDS
    val upNext = next?.takeIf { !dismissed && (state.ended || nearEnd) }
    val error = state.error
    val layer = when {
        error != null -> Layer.Error
        !state.shown -> Layer.Loading
        upNext != null -> Layer.UpNext
        menu != null -> Layer.Menu
        else -> when (overlay) {
            Overlay.Hidden -> Layer.Hidden
            Overlay.Timeline -> Layer.Timeline
            Overlay.Seeking -> Layer.Seeking
            Overlay.Controls -> Layer.Controls
        }
    }
    val seeks = layer == Layer.Hidden || layer == Layer.Timeline || layer == Layer.Seeking

    val playNext = {
        if (next != null) {
            model.replace(Screen.Player(next.itemId, playing.seriesTitle ?: next.title))
        }
    }
    // Once it's over: on to the next episode, or back if there's none or it's been turned down.
    LaunchedEffect(state.ended, upNext != null, countdown) {
        when {
            !state.ended -> Unit
            upNext == null -> model.back()
            countdown <= 0 -> playNext()
            else -> {
                delay(1000)
                countdown -= 1
            }
        }
    }
    // What's showing fades after a while, unless it's wanted: paused, seeking or choosing.
    LaunchedEffect(overlay, lastInput, state.playing, menu) {
        if ((overlay == Overlay.Controls || overlay == Overlay.Timeline) && state.playing && menu == null) {
            delay(HIDE_CONTROLS_MS)
            overlay = Overlay.Hidden
        }
    }

    fun commitSeek() {
        val to = seekAt
        seekAt = null
        if (to != null) {
            session.seekTo(to)
        }
        overlay = Overlay.Timeline
    }

    /** Moves the seek's target, starting one from where playback is. */
    fun moveSeek(by: Double) {
        val from = seekAt ?: session.position()
        val end = duration.takeIf { it > 0 } ?: (from + by)
        seekAt = (from + by).coerceIn(0.0, end)
        overlay = Overlay.Seeking
    }
    LaunchedEffect(seekAt) {
        if (seekAt != null) {
            delay(SEEK_COMMIT_MS)
            commitSeek()
        }
    }

    // Where focus goes for each layer: the picture itself takes the keys while
    // seeking, play or pause when the controls open, and a list's choice.
    val surface = remember { FocusRequester() }
    val playButton = remember { FocusRequester() }
    val menuEntry = remember { FocusRequester() }
    val chips = remember { PlayerMenu.entries.associateWith { FocusRequester() } }
    val coverButton = remember { FocusRequester() }
    var lastLayer by remember { mutableStateOf(layer) }
    LaunchedEffect(layer) {
        val was = lastLayer
        lastLayer = layer
        withFrameNanos {}
        val target = when (layer) {
            Layer.Hidden, Layer.Timeline, Layer.Seeking -> surface
            // A list gives focus back to its chip when it closes.
            Layer.Controls -> when (was) {
                Layer.Menu -> chips.getValue(lastMenu)
                else -> playButton
            }
            Layer.Menu -> menuEntry
            Layer.Error, Layer.Loading, Layer.UpNext -> coverButton
        }
        runCatching { target.requestFocus() }
    }

    // Back closes an open list, then turns down a seek, then hides the controls,
    // then leaves the player, which the app's own Back does.
    BackHandler(enabled = layer == Layer.Menu || layer == Layer.Seeking || layer == Layer.Controls || layer == Layer.Timeline || (layer == Layer.UpNext && !state.ended)) {
        when (layer) {
            Layer.UpNext -> dismissed = true
            Layer.Menu -> menu = null
            Layer.Seeking -> {
                seekAt = null
                overlay = Overlay.Hidden
            }
            else -> overlay = Overlay.Hidden
        }
    }

    /** OK's key up after a key down that was used here, so it doesn't press what gets focus next. */
    var swallowOk by remember { mutableStateOf(false) }
    val onKey = { event: KeyEvent ->
        if (event.type == KeyEventType.KeyUp) {
            when {
                event.isOk && swallowOk -> {
                    swallowOk = false
                    true
                }
                else -> false
            }
        } else if (event.type != KeyEventType.KeyDown) {
            false
        } else {
            lastInput = System.currentTimeMillis()
            when (event.key) {
                Key.MediaPlayPause, Key.MediaPlay -> {
                    if (layer == Layer.Seeking) {
                        commitSeek()
                        if (!state.playing) {
                            session.togglePause()
                        }
                    } else if (event.key == Key.MediaPlayPause || !state.playing) {
                        session.togglePause()
                    }
                    if (seeks) {
                        overlay = Overlay.Timeline
                    }
                    true
                }
                Key.MediaPause -> {
                    if (state.playing) {
                        session.togglePause()
                    }
                    if (seeks) {
                        overlay = Overlay.Timeline
                    }
                    true
                }
                Key.MediaStop -> {
                    model.back()
                    true
                }
                Key.MediaFastForward, Key.MediaRewind -> {
                    val by = when (event.key) {
                        Key.MediaFastForward -> REMOTE_SEEK_STEP
                        else -> -REMOTE_SEEK_STEP
                    }
                    when {
                        seeks -> moveSeek(by)
                        else -> session.seekBy(by)
                    }
                    true
                }
                Key.DirectionLeft, Key.DirectionRight -> when {
                    seeks -> {
                        moveSeek(
                            when (event.key) {
                                Key.DirectionRight -> SEEK_STEP
                                else -> -SEEK_STEP
                            },
                        )
                        true
                    }
                    // Left and right do nothing in a list.
                    layer == Layer.Menu -> true
                    else -> false
                }
                Key.DirectionUp, Key.DirectionDown -> when {
                    layer == Layer.Seeking -> true
                    seeks -> {
                        overlay = Overlay.Controls
                        true
                    }
                    else -> false
                }
                else -> when {
                    event.isOk && seeks -> {
                        when (layer) {
                            Layer.Seeking -> commitSeek()
                            else -> overlay = Overlay.Controls
                        }
                        swallowOk = true
                        true
                    }
                    else -> false
                }
            }
        }
    }

    val presentation = rememberPresentationState(session.player)
    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .background(Color.Black)
            .onPreviewKeyEvent(onKey),
    ) {
        val height = maxHeight
        PlayerSurface(
            player = session.player,
            modifier = Modifier
                .align(Alignment.Center)
                .resizeWithContentScale(ContentScale.Fit, presentation.videoSizeDp),
        )
        // The picture takes the keys while seeking, and is out of the way otherwise.
        Box(
            Modifier
                .fillMaxSize()
                .focusProperties { canFocus = seeks }
                .focusRequester(surface)
                .focusable(),
        )

        val showsBar = layer == Layer.Controls || layer == Layer.Menu || layer == Layer.Timeline || layer == Layer.Seeking
        if (subtitle.isNotEmpty() && layer != Layer.Loading && layer != Layer.Error) {
            Text(
                subtitle,
                color = Color.White,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(
                        bottom = when {
                            showsBar -> tv(300)
                            else -> Tv.safeTopBottom
                        },
                        start = Tv.safeSide,
                        end = Tv.safeSide,
                    )
                    .background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(4.dp))
                    .padding(horizontal = tv(16), vertical = tv(4)),
            )
        }

        if (state.shown && state.loading && error == null) {
            CircularProgressIndicator(Modifier.align(Alignment.Center).size(tv(96)), color = Palette.accent)
        }

        if (plan != null && playing != null) {
            val shown = seekAt ?: position
            val chapters = plan.version.chapters
            val chapter = chapterAt(chapters, shown)
            AnimatedVisibility(showsBar, enter = fadeIn(), exit = fadeOut(), modifier = Modifier.fillMaxSize()) {
                Controls(
                    buttons = layer == Layer.Controls || layer == Layer.Menu,
                    title = playing.seriesTitle ?: playing.title,
                    // An episode shows its series above its own number and title.
                    detail = playing.takeIf { it.seriesTitle != null }?.let { episodeLine(it.number, it.title) },
                    plan = plan,
                    choice = state.choice,
                    playingNow = state.playing,
                    position = position,
                    seekAt = seekAt,
                    duration = duration,
                    chapters = chapters,
                    chapter = chapter,
                    hasNext = next != null,
                    trickplay = plan.version.trickplay,
                    sheetUrl = { model.api().url(it).toString() },
                    menu = menu,
                    playButton = playButton,
                    chips = chips,
                    onMenu = { which ->
                        lastMenu = which
                        menu = when (menu) {
                            which -> null
                            else -> which
                        }
                    },
                    onBack = { model.back() },
                    onToggle = session::togglePause,
                    onSkip = session::seekBy,
                    onSeekTo = session::seekTo,
                    onNextEpisode = playNext,
                )
            }
            val open = menu
            if (open != null && layer == Layer.Menu) {
                PlayerMenuList(
                    menu = open,
                    plan = plan,
                    versions = versions,
                    choice = state.choice,
                    chapters = chapters,
                    chapter = chapter,
                    maxHeight = height - tv(300),
                    selected = menuEntry,
                    forTitle = state.forTitle,
                    onForTitle = session::rememberForTitle,
                    delay = state.subtitleDelay,
                    onDelay = session::delaySubtitles,
                    onChoose = {
                        session.choose(it)
                        menu = null
                    },
                    onChapter = {
                        session.seekTo(it)
                        menu = null
                    },
                    modifier = Modifier
                        .align(
                            when (open) {
                                PlayerMenu.Chapters -> Alignment.BottomStart
                                else -> Alignment.BottomEnd
                            },
                        )
                        .padding(start = Tv.safeSide, end = Tv.safeSide, bottom = tv(160)),
                )
            }
        }

        if (layer == Layer.UpNext && upNext != null) {
            val seconds = when {
                state.ended -> countdown
                else -> ceil(duration - position).toInt() + COUNTDOWN_SECONDS
            }
            UpNext(
                episode = episodeLine(upNext.number, upNext.title),
                still = model.api().artwork(upNext.itemId, upNext.artwork, "still")?.toString(),
                ended = state.ended,
                seconds = seconds,
                watched = (position / duration.coerceAtLeast(1.0)).toFloat(),
                playButton = coverButton,
                onPlay = playNext,
                onDismiss = {
                    when {
                        state.ended -> model.back()
                        else -> dismissed = true
                    }
                },
            )
        }

        if (layer == Layer.Loading || layer == Layer.Error) {
            Cover(backdrop = playing?.let { model.api().url("/api/artwork/${it.seriesId ?: it.itemId}/backdrop").toString() }) {
                val what = playing?.let { p ->
                    when {
                        p.seriesTitle != null -> episodeLine(p.number, p.title)
                        else -> p.title
                    }
                } ?: screen.title
                when {
                    error != null -> Failed(
                        what = what,
                        converted = plan?.mode == Mode.Transcode,
                        reason = error.capitalised(),
                        retry = coverButton,
                        onRetry = session::retry,
                        onConvert = session::convertInstead.takeIf { state.canConvert },
                        onBack = { model.back() },
                    )
                    else -> Starting(
                        title = playing?.let { it.seriesTitle ?: it.title } ?: screen.title,
                        detail = facts(
                            playing?.takeIf { it.seriesTitle != null }?.let { episodeLine(it.number, it.title) },
                            plan?.startSeconds?.takeIf { it > 0 }?.let { "from ${clock(it)}" },
                        ),
                        mode = plan?.let { modeLabel(it.mode) },
                        back = coverButton,
                        onBack = { model.back() },
                    )
                }
            }
        }
    }
}

@Composable
private fun Controls(
    /** With the buttons, or only the timeline while seeking. */
    buttons: Boolean,
    title: String,
    detail: String?,
    plan: PlayPlan,
    choice: Choice,
    playingNow: Boolean,
    position: Double,
    seekAt: Double?,
    duration: Double,
    chapters: List<Chapter>,
    chapter: Int,
    hasNext: Boolean,
    trickplay: Trickplay?,
    sheetUrl: (String) -> String,
    menu: PlayerMenu?,
    playButton: FocusRequester,
    chips: Map<PlayerMenu, FocusRequester>,
    onMenu: (PlayerMenu) -> Unit,
    onBack: () -> Unit,
    onToggle: () -> Unit,
    onSkip: (Double) -> Unit,
    onSeekTo: (Double) -> Unit,
    onNextEpisode: () -> Unit,
) {
    val shown = seekAt ?: position
    val transport: @Composable RowScope.() -> Unit = {
        if (chapters.isNotEmpty()) {
            RoundButton(TvIcons.PreviousChapter, "Previous chapter", tv(64), tv(30)) {
                previousChapter(chapters, position)?.let(onSeekTo)
            }
        }
        RoundButton(TvIcons.SkipBack, "Back 10 seconds", tv(72), tv(40), label = "10") { onSkip(-SEEK_STEP) }
        PlayButton(playingNow, playButton, onToggle)
        RoundButton(TvIcons.SkipForward, "Forward 10 seconds", tv(72), tv(40), label = "10") { onSkip(SEEK_STEP) }
        if (chapters.isNotEmpty()) {
            val next = nextChapter(chapters, position)
            RoundButton(TvIcons.NextChapter, "Next chapter", tv(64), tv(30), enabled = next != null) {
                next?.let(onSeekTo)
            }
        }
    }
    val chip = { which: PlayerMenu -> Modifier.focusRequester(chips.getValue(which)) }

    Box(Modifier.fillMaxSize()) {
        // Shades top and bottom, so the text reads on a bright picture.
        if (buttons) {
            Box(Modifier.fillMaxWidth().height(tv(240)).background(Brush.verticalGradient(listOf(Scrim, Color.Transparent))))
        }
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .height(tv(440))
                .background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.85f)))),
        )
        Box(Modifier.fillMaxSize().padding(horizontal = Tv.safeSide, vertical = Tv.safeTopBottom)) {
            if (buttons) {
                Row(
                    Modifier.align(Alignment.TopStart),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(tv(24)),
                ) {
                    RoundButton(TvIcons.Back, "Back", tv(64), tv(30), onClick = onBack)
                    Column {
                        Text(title, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.ExtraBold, color = Color.White, maxLines = 1)
                        detail?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = Palette.textSecondary, maxLines = 1) }
                    }
                }
            }
            Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth()) {
                Timeline(position, seekAt, duration, chapters, trickplay, sheetUrl, chapter)
                Row(Modifier.fillMaxWidth().padding(top = tv(12))) {
                    Text(clock(shown), color = Color.White, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.bodyMedium)
                    Text(" / ${clock(duration)}", color = Palette.textSecondary, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                    Text("−${clock((duration - shown).coerceAtLeast(0.0))}", color = Palette.textSecondary, style = MaterialTheme.typography.bodyMedium)
                }
                if (seekAt != null) {
                    Text(
                        "Left and Right to seek · OK to play from here · Back to go back to ${clock(position)}",
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.textSecondary,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.fillMaxWidth().padding(top = tv(16)),
                    )
                }
                if (buttons) {
                    Row(
                        Modifier.fillMaxWidth().padding(top = tv(16)),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(
                            Modifier.weight(1f),
                            horizontalArrangement = Arrangement.spacedBy(tv(10)),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (chapters.isNotEmpty()) {
                                PlayerChip(
                                    text = when {
                                        chapter >= 0 -> chapterName(chapters, chapter)
                                        else -> "Chapters"
                                    },
                                    trailing = TvIcons.ChevronUp,
                                    selected = menu == PlayerMenu.Chapters,
                                    modifier = chip(PlayerMenu.Chapters),
                                ) { onMenu(PlayerMenu.Chapters) }
                            }
                            if (hasNext) {
                                PlayerChip(text = "Next episode", icon = TvIcons.NextEpisode, onClick = onNextEpisode)
                            }
                        }
                        Row(
                            Modifier.padding(horizontal = tv(12)),
                            horizontalArrangement = Arrangement.spacedBy(tv(16)),
                            verticalAlignment = Alignment.CenterVertically,
                            content = transport,
                        )
                        Row(
                            Modifier.weight(1f),
                            horizontalArrangement = Arrangement.spacedBy(tv(10), Alignment.End),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            PlayerChip(
                                text = qualityChip(plan),
                                dot = modeColor(plan.mode),
                                selected = menu == PlayerMenu.Quality,
                                modifier = chip(PlayerMenu.Quality),
                            ) { onMenu(PlayerMenu.Quality) }
                            if (plan.version.audio.isNotEmpty()) {
                                PlayerChip(
                                    text = audioLabel(plan),
                                    icon = TvIcons.Audio,
                                    selected = menu == PlayerMenu.Audio,
                                    modifier = chip(PlayerMenu.Audio),
                                ) { onMenu(PlayerMenu.Audio) }
                            }
                            PlayerChip(
                                text = when {
                                    choice.subtitle != NO_SUBTITLES -> subtitlesLabel(plan, choice)
                                    else -> "Subtitles off"
                                },
                                icon = TvIcons.Captions,
                                selected = menu == PlayerMenu.Subtitles,
                                modifier = chip(PlayerMenu.Subtitles),
                            ) { onMenu(PlayerMenu.Subtitles) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun RoundButton(
    icon: ImageVector,
    description: String,
    size: Dp,
    iconSize: Dp,
    modifier: Modifier = Modifier,
    label: String? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    Pressable(
        onClick = {
            if (enabled) {
                onClick()
            }
        },
        modifier = modifier,
        shape = CircleShape,
    ) { focused ->
        Box(
            Modifier
                .size(size)
                .background(
                    when {
                        focused -> Palette.text
                        else -> Chip
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            val tint = when {
                focused -> Palette.bg
                enabled -> Color.White
                else -> Color.White.copy(alpha = 0.4f)
            }
            Icon(icon, contentDescription = description, tint = tint, modifier = Modifier.size(iconSize))
            // The 10 sits inside the skip arrow.
            label?.let {
                RingLabel(it, tint, forward = icon == TvIcons.SkipForward, modifier = Modifier.size(iconSize))
            }
        }
    }
}

/**
 * Text centred by its ink on the skip arrow's ring, which is centred at
 * (10, 10.47) on the icon's 20-unit grid (9.98 back, 10.02 forward). Centring
 * the text's line box instead leaves digits low, since they have no descenders.
 */
@Composable
private fun RingLabel(text: String, color: Color, forward: Boolean, modifier: Modifier) {
    val resolver = LocalFontFamilyResolver.current
    val family = MaterialTheme.typography.labelSmall.fontFamily
    val typeface = remember(resolver, family) {
        resolver.resolve(family, FontWeight.ExtraBold).value as Typeface
    }
    Spacer(
        modifier.drawBehind {
            val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
            paint.typeface = typeface
            paint.textSize = (12 / 2f).sp.toPx()
            paint.color = color.toArgb()
            val ink = android.graphics.Rect()
            paint.getTextBounds(text, 0, text.length, ink)
            val centre = when {
                forward -> 10.02f
                else -> 9.98f
            }
            val x = size.width * centre / 20f
            val y = size.height * 10.47f / 20f
            drawContext.canvas.nativeCanvas.drawText(text, x - ink.exactCenterX(), y - ink.exactCenterY(), paint)
        },
    )
}

@Composable
private fun PlayButton(playing: Boolean, requester: FocusRequester, onClick: () -> Unit) {
    // Lit only while focused, as the other round buttons are: lit all the time,
    // it looks focused while a list is open.
    Pressable(onClick = onClick, modifier = Modifier.focusRequester(requester), shape = CircleShape, ring = Palette.accent) { focused ->
        Box(
            Modifier
                .size(tv(104))
                .background(
                    when {
                        focused -> Palette.text
                        else -> Chip
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                when {
                    playing -> TvIcons.Pause
                    else -> TvIcons.Play
                },
                contentDescription = when {
                    playing -> "Pause"
                    else -> "Play"
                },
                tint = when {
                    focused -> Palette.bg
                    else -> Color.White
                },
                modifier = Modifier.size(tv(40)),
            )
        }
    }
}

/** A pill that says what's in use and opens its list. */
@Composable
private fun PlayerChip(
    text: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    trailing: ImageVector? = null,
    dot: Color? = null,
    selected: Boolean = false,
    onClick: () -> Unit,
) {
    Pressable(onClick = onClick, modifier = modifier, shape = RoundedCornerShape(50)) { focused ->
        val light = selected || focused
        val ink = when {
            light -> Palette.bg
            else -> Color.White
        }
        Row(
            Modifier
                .background(
                    when {
                        light -> Palette.text
                        else -> Chip
                    },
                )
                .padding(horizontal = tv(14), vertical = tv(8)),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(tv(8)),
        ) {
            dot?.let { Box(Modifier.size(tv(12)).background(it, CircleShape)) }
            icon?.let { Icon(it, contentDescription = null, tint = ink, modifier = Modifier.size(tv(26))) }
            // Long names are cut short, so the chips never reach the transport.
            Text(
                text,
                color = ink,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.widthIn(max = tv(220)),
            )
            trailing?.let { Icon(it, contentDescription = null, tint = ink, modifier = Modifier.size(tv(18))) }
        }
    }
}

/**
 * The bar, drawn with a gap where each chapter starts. While seeking, where
 * it's playing is grey and the way to the target teal, and the frame there
 * shows above it with its time and chapter.
 */
@Composable
private fun Timeline(
    position: Double,
    seekAt: Double?,
    duration: Double,
    chapters: List<Chapter>,
    trickplay: Trickplay?,
    sheetUrl: (String) -> String,
    chapter: Int,
) {
    val end = duration.coerceAtLeast(1.0)
    val shown = seekAt ?: position
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        if (seekAt != null) {
            val frame = trickplay?.let { previewFrame(it, seekAt) }
            val width = tv(400)
            val height = frame?.let { width * it.height / it.width } ?: 0.dp
            val fraction = (seekAt / end).toFloat().coerceIn(0f, 1f)
            val x = (maxWidth * fraction - width / 2).coerceIn(0.dp, (maxWidth - width).coerceAtLeast(0.dp))
            Column(
                Modifier.offset(x = x, y = -(height + tv(110))).width(width),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                frame?.let { ScrubFrame(it, sheetUrl(it.url), Modifier.size(width, height)) }
                Text(clock(seekAt), color = Color.White, fontWeight = FontWeight.ExtraBold, style = MaterialTheme.typography.titleMedium)
                if (chapter >= 0) {
                    Text(chapterName(chapters, chapter), color = Palette.textSecondary, style = MaterialTheme.typography.bodySmall, maxLines = 1)
                }
            }
        }
        Canvas(Modifier.fillMaxWidth().height(tv(12))) {
            val y = size.height / 2
            val at = { seconds: Double -> size.width * (seconds / end).toFloat().coerceIn(0f, 1f) }
            drawLine(Color.White.copy(alpha = 0.25f), Offset(0f, y), Offset(size.width, y), size.height, StrokeCap.Round)
            if (seekAt != null) {
                drawLine(Color.White.copy(alpha = 0.6f), Offset(0f, y), Offset(at(position), y), size.height, StrokeCap.Round)
                val from = minOf(position, seekAt)
                val to = maxOf(position, seekAt)
                if (abs(to - from) > 0) {
                    drawLine(Palette.accent, Offset(at(from), y), Offset(at(to), y), size.height)
                }
            } else {
                drawLine(Palette.accent, Offset(0f, y), Offset(at(shown), y), size.height, StrokeCap.Round)
            }
            for (start in chapters.drop(1)) {
                val x = at(start.startSeconds)
                drawLine(Color.Black, Offset(x, 0f), Offset(x, size.height), 2.dp.toPx())
            }
            // The thumb, where the time shown is.
            drawCircle(Palette.text, radius = size.height, center = Offset(at(shown), y))
        }
    }
}

/** One frame, cut from its sheet once that's loaded. */
@Composable
private fun ScrubFrame(frame: PreviewFrame, url: String, modifier: Modifier) {
    val context = LocalContext.current
    var sheet by remember { mutableStateOf<Pair<String, ImageBitmap>?>(null) }
    LaunchedEffect(url) {
        val request = ImageRequest.Builder(context)
            .data(url)
            // Cut in the sheet's own pixels, from a bitmap that can be read.
            .size(coil3.size.Size.ORIGINAL)
            .allowHardware(false)
            .build()
        val result = SingletonImageLoader.get(context).execute(request)
        (result as? SuccessResult)?.let { sheet = url to it.image.toBitmap().asImageBitmap() }
    }
    Box(modifier.background(Color.Black, RoundedCornerShape(Tv.controlRadius))) {
        val loaded = sheet?.takeIf { it.first == url }?.second
        if (loaded != null) {
            Image(
                BitmapPainter(loaded, IntOffset(frame.x, frame.y), IntSize(frame.width, frame.height)),
                contentDescription = null,
                contentScale = ContentScale.FillBounds,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

/**
 * The next episode, near the end: its picture with a bar counting down to it,
 * and a thin line along the bottom for what's left of this one. Play now has focus.
 */
@Composable
private fun UpNext(
    episode: String,
    still: String?,
    ended: Boolean,
    seconds: Int,
    watched: Float,
    playButton: FocusRequester,
    onPlay: () -> Unit,
    onDismiss: () -> Unit,
) {
    val span = UP_NEXT_SECONDS.toFloat() + COUNTDOWN_SECONDS
    val waited = ((span - seconds) / span).coerceIn(0f, 1f)
    val width = tv(720)
    Box(Modifier.fillMaxSize()) {
        Box(
            Modifier
                .align(Alignment.CenterEnd)
                .fillMaxHeight()
                .fillMaxWidth(0.55f)
                .background(Brush.horizontalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.8f)))),
        )
        Column(
            Modifier
                .align(Alignment.BottomEnd)
                .padding(horizontal = Tv.safeSide, vertical = Tv.safeTopBottom + tv(24))
                .width(width),
        ) {
            Box(Modifier.fillMaxWidth().height(width * 9 / 16).background(Palette.surfaceRaised, RoundedCornerShape(Tv.cardRadius))) {
                still?.let {
                    AsyncImage(model = it, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                }
                Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(tv(8)).background(Color(0x990F1115))) {
                    Box(Modifier.fillMaxWidth(waited).fillMaxHeight().background(Palette.accent))
                }
            }
            Text(
                "Up next in $seconds",
                color = Palette.accentHover,
                fontWeight = FontWeight.Bold,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = tv(24)),
            )
            Text(episode, color = Color.White, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.ExtraBold, maxLines = 2)
            Row(Modifier.padding(top = tv(24)), horizontalArrangement = Arrangement.spacedBy(tv(24))) {
                TvButton("Play now", onClick = onPlay, modifier = Modifier.focusRequester(playButton), primary = true, icon = TvIcons.Play)
                TvButton(
                    when {
                        ended -> "Back"
                        else -> "Keep watching"
                    },
                    onClick = onDismiss,
                )
            }
        }
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .padding(horizontal = Tv.safeSide, vertical = tv(24))
                .fillMaxWidth()
                .height(tv(6))
                .background(Color.White.copy(alpha = 0.2f)),
        ) {
            Box(Modifier.fillMaxWidth(watched.coerceIn(0f, 1f)).fillMaxHeight().background(Palette.accent))
        }
    }
}

/** Loading and errors cover the screen, over the show's backdrop. */
@Composable
private fun Cover(backdrop: String?, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(Palette.bg)) {
        backdrop?.let {
            AsyncImage(
                model = it,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                alpha = 0.25f,
                modifier = Modifier.fillMaxSize(),
            )
        }
        content()
    }
}

/** The title, the episode line with where it starts and how it plays, and a focused back button. */
@Composable
private fun Starting(title: String, detail: String, mode: String?, back: FocusRequester, onBack: () -> Unit) {
    Box(Modifier.fillMaxSize().padding(horizontal = Tv.safeSide, vertical = Tv.safeTopBottom)) {
        Box(Modifier.align(Alignment.TopStart)) {
            RoundButton(TvIcons.Back, "Back", tv(64), tv(30), modifier = Modifier.focusRequester(back), onClick = onBack)
        }
        Column(
            Modifier.align(Alignment.Center),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(tv(16)),
        ) {
            CircularProgressIndicator(Modifier.size(tv(96)), color = Palette.accent)
            Text(
                title,
                style = MaterialTheme.typography.headlineMedium,
                color = Color.White,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = tv(24)),
            )
            if (detail.isNotEmpty()) {
                Text(detail, color = Palette.textSecondary, textAlign = TextAlign.Center)
            }
            mode?.let { Text(it, color = Palette.textMuted, style = MaterialTheme.typography.bodySmall) }
        }
    }
}

/** "Playback stopped", what didn't play, the reason, and Try again (focused), Convert instead (when offered) and Back. */
@Composable
private fun Failed(
    what: String,
    converted: Boolean,
    reason: String,
    retry: FocusRequester,
    onRetry: () -> Unit,
    onConvert: (() -> Unit)?,
    onBack: () -> Unit,
) {
    Column(
        Modifier.fillMaxSize().padding(horizontal = Tv.safeSide, vertical = Tv.safeTopBottom),
        verticalArrangement = Arrangement.spacedBy(tv(16), Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(TvIcons.Alert, contentDescription = null, tint = Palette.missing, modifier = Modifier.size(tv(96)))
        Text("Playback stopped", style = MaterialTheme.typography.headlineMedium, color = Color.White)
        Text(
            when {
                converted -> "$what didn't play here, even converted for this TV."
                else -> "$what didn't play here."
            },
            color = Palette.textSecondary,
            textAlign = TextAlign.Center,
        )
        Text(reason, color = Palette.textMuted, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
        Spacer(Modifier.height(tv(16)))
        Row(horizontalArrangement = Arrangement.spacedBy(tv(24))) {
            TvButton("Try again", onClick = onRetry, modifier = Modifier.focusRequester(retry), primary = true)
            if (onConvert != null) {
                TvButton("Convert instead", onClick = onConvert)
            }
            TvButton("Back", onClick = onBack)
        }
    }
}

/** Keeps the screen on for as long as the player shows. */
@Composable
private fun KeepScreenOn() {
    val view = LocalView.current
    DisposableEffect(view) {
        val window = (view.context as Activity).window
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
    }
}
