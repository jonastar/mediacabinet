package tv.mediacabinet.phone.ui

import android.app.Activity
import android.content.pm.ActivityInfo
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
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
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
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
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.api.Chapter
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
import tv.mediacabinet.core.playback.pictureInPictureAspect
import tv.mediacabinet.core.playback.previewFrame
import tv.mediacabinet.core.playback.previousChapter
import tv.mediacabinet.core.qualityLabel
import tv.mediacabinet.core.resolution
import tv.mediacabinet.core.subtitlesLabel
import tv.mediacabinet.phone.AppModel
import tv.mediacabinet.phone.Screen
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.roundToInt

// Design D of the player, as players/web/src/screens/Player.tsx draws it on TVs:
// docs/design-language.md has the rules. Touch replaces the remote's seeking.

private const val HIDE_CONTROLS_MS = 4000L
private const val SKIP_SECONDS = 10.0
/** How long before the end the next episode is offered. */
private const val UP_NEXT_SECONDS = 30.0
/** How long after the end the next episode starts by itself. */
private const val COUNTDOWN_SECONDS = 10

/** From this width, as on tablets and Android TV, everything sits in one row along the bottom. */
private val WIDE = 840.dp

/** Below this width the audio and subtitle chips show only their icons. */
private val NARROW = 720.dp

private val Scrim = Color.Black.copy(alpha = 0.55f)
private val Chip = Color(0xCC1F232C)

private fun String.capitalised() = replaceFirstChar { it.uppercase() }

/** The quality chip's text, short to fit beside the others: `1080p`, or the preset's height. */
private fun qualityChip(plan: PlayPlan): String = when {
    plan.quality != "original" -> qualityLabel(plan).substringBefore(" · ")
    else -> resolution(plan.version.height, plan.version.width) ?: "Original"
}

@OptIn(UnstableApi::class)
@Composable
fun PlayerScreen(model: AppModel, itemId: Long, title: String) {
    val context = LocalContext.current
    val session = remember(itemId) {
        PlaybackSession(context.applicationContext, model.api(), model.http, itemId, model.caps).also { it.start() }
    }
    DisposableEffect(session) {
        onDispose { session.release() }
    }
    // Headset, Bluetooth and Assistant controls, and the picture-in-picture
    // window's buttons. Released before the session, which this one wraps.
    val mediaSession = remember(session) {
        MediaSession.Builder(context, SystemPlayer(session)).setId("player-${System.nanoTime()}").build()
    }
    DisposableEffect(mediaSession) {
        onDispose { mediaSession.release() }
    }
    FullScreen()
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { session.enterBackground() }
    LifecycleEventEffect(Lifecycle.Event.ON_START) { session.leaveBackground() }

    val state by session.state.collectAsStateWithLifecycle()
    var position by remember { mutableDoubleStateOf(0.0) }
    var subtitle by remember { mutableStateOf("") }
    var scrubbing by remember { mutableStateOf<Double?>(null) }
    var controls by remember { mutableStateOf(true) }
    var menu by remember { mutableStateOf<PlayerMenu?>(null) }
    var lastTouch by remember { mutableStateOf(0L) }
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
    // Controls hide while playing, a moment after the last touch, unless a list is open.
    LaunchedEffect(controls, state.playing, lastTouch, scrubbing, menu) {
        if (controls && state.playing && scrubbing == null && menu == null) {
            delay(HIDE_CONTROLS_MS)
            controls = false
        }
    }
    val touched = {
        lastTouch = System.currentTimeMillis()
    }
    BackHandler(enabled = menu != null) {
        menu = null
    }

    val plan = state.plan
    val playing = plan?.context
    val next = playing?.next
    val duration = session.duration()
    val nearEnd = duration > 0 && position > 0 && duration - position <= UP_NEXT_SECONDS
    val upNext = next?.takeIf { !dismissed && (state.ended || nearEnd) }
    val playNext = {
        if (next != null) {
            model.replace(Screen.Player(next.itemId, playing?.seriesTitle ?: next.title))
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

    val presentation = rememberPresentationState(session.player)
    var videoBounds by remember { mutableStateOf<android.graphics.Rect?>(null) }
    val aspect = presentation.videoSizeDp?.let { pictureInPictureAspect(it.width.roundToInt(), it.height.roundToInt()) }
    PictureInPicture(playing = state.playing, aspect = aspect, video = videoBounds)
    val inWindow = inPictureInPicture()
    val error = state.error
    val starting = !state.shown && error == null

    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .background(Color.Black)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {
                when {
                    menu != null -> menu = null
                    else -> controls = !controls
                }
                touched()
            },
    ) {
        val wide = maxWidth >= WIDE
        val narrow = maxWidth < NARROW
        val height = maxHeight
        PlayerSurface(
            player = session.player,
            modifier = Modifier
                .align(Alignment.Center)
                .resizeWithContentScale(ContentScale.Fit, presentation.videoSizeDp)
                .onGloballyPositioned {
                    val bounds = it.boundsInWindow()
                    videoBounds = android.graphics.Rect(
                        bounds.left.roundToInt(),
                        bounds.top.roundToInt(),
                        bounds.right.roundToInt(),
                        bounds.bottom.roundToInt(),
                    )
                },
        )

        val showsControls = controls && error == null && !starting && upNext == null && !inWindow
        if (subtitle.isNotEmpty()) {
            Text(
                subtitle,
                color = Color.White,
                fontSize = when {
                    inWindow -> 11.sp
                    else -> 20.sp
                },
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .safeDrawingPadding()
                    .padding(
                        bottom = when {
                            inWindow -> 4.dp
                            showsControls -> 150.dp
                            else -> 24.dp
                        },
                        start = 24.dp,
                        end = 24.dp,
                    )
                    .background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(4.dp))
                    .padding(horizontal = 8.dp, vertical = 2.dp),
            )
        }

        if (state.shown && state.loading && error == null) {
            CircularProgressIndicator(Modifier.align(Alignment.Center).size(48.dp), color = Palette.accent)
        }

        // The small window has the system's own buttons, from the media session.
        AnimatedVisibility(showsControls, enter = fadeIn(), exit = fadeOut(), modifier = Modifier.fillMaxSize()) {
            Box(Modifier.fillMaxSize()) {
                if (plan != null && playing != null) {
                    val shown = scrubbing ?: position
                    val chapters = plan.version.chapters
                    val chapter = chapterAt(chapters, shown)
                    Controls(
                        wide = wide,
                        narrow = narrow,
                        title = playing.seriesTitle ?: playing.title,
                        // An episode shows its series above its own number and title.
                        detail = playing.takeIf { it.seriesTitle != null }?.let { episodeLine(it.number, it.title) },
                        plan = plan,
                        choice = state.choice,
                        playingNow = state.playing,
                        position = position,
                        shown = shown,
                        duration = duration,
                        chapters = chapters,
                        chapter = chapter,
                        hasNext = next != null,
                        scrubbing = scrubbing != null,
                        trickplay = plan.version.trickplay,
                        sheetUrl = { model.api().url(it).toString() },
                        menu = menu,
                        onMenu = {
                            menu = it
                            touched()
                        },
                        onBack = { model.back() },
                        onToggle = {
                            session.togglePause()
                            touched()
                        },
                        onSkip = { seconds ->
                            session.seekBy(seconds)
                            touched()
                        },
                        onSeekTo = { seconds ->
                            session.seekTo(seconds)
                            touched()
                        },
                        onNextEpisode = playNext,
                        onScrub = { scrubbing = it },
                        onScrubEnd = {
                            scrubbing?.let(session::seekTo)
                            scrubbing = null
                            touched()
                        },
                    )
                    val open = menu
                    if (open != null) {
                        PlayerMenuList(
                            menu = open,
                            plan = plan,
                            versions = versions,
                            choice = state.choice,
                            chapters = chapters,
                            chapter = chapter,
                            maxHeight = height - 160.dp,
                            forTitle = state.forTitle,
                            onForTitle = session::rememberForTitle,
                            delay = state.subtitleDelay,
                            onDelay = session::delaySubtitles,
                            onChoose = {
                                session.choose(it)
                                menu = null
                                touched()
                            },
                            onChapter = {
                                session.seekTo(it)
                                menu = null
                                touched()
                            },
                            modifier = Modifier
                                .align(
                                    when (open) {
                                        PlayerMenu.Chapters -> Alignment.BottomStart
                                        else -> Alignment.BottomEnd
                                    },
                                )
                                .safeDrawingPadding()
                                .padding(
                                    start = Tokens.Space.space16.dp,
                                    end = Tokens.Space.space16.dp,
                                    bottom = when {
                                        wide -> 96.dp
                                        else -> 64.dp
                                    },
                                ),
                        )
                    }
                }
            }
        }

        if (upNext != null && error == null && !inWindow) {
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
                wide = wide,
                onPlay = playNext,
                onDismiss = { dismissed = true },
            )
        }

        if ((starting || error != null) && !inWindow) {
            Cover(backdrop = playing?.let { model.api().url("/api/artwork/${it.seriesId ?: it.itemId}/backdrop").toString() }) {
                val what = playing?.let { p ->
                    when {
                        p.seriesTitle != null -> episodeLine(p.number, p.title)
                        else -> p.title
                    }
                } ?: title
                when {
                    error != null -> Failed(
                        what = what,
                        converted = plan?.mode == Mode.Transcode,
                        reason = error.capitalised(),
                        onRetry = session::retry,
                        onConvert = session::convertInstead.takeIf { state.canConvert },
                        onBack = { model.back() },
                    )
                    else -> Starting(
                        title = playing?.let { it.seriesTitle ?: it.title } ?: title,
                        detail = listOfNotNull(
                            playing?.takeIf { it.seriesTitle != null }?.let { episodeLine(it.number, it.title) },
                            plan?.startSeconds?.takeIf { it > 0 }?.let { "from ${clock(it)}" },
                        ).joinToString(" · "),
                        mode = plan?.let { modeLabel(it.mode) },
                        onBack = { model.back() },
                    )
                }
            }
        }
    }
}

@Composable
private fun Controls(
    wide: Boolean,
    narrow: Boolean,
    title: String,
    detail: String?,
    plan: PlayPlan,
    choice: tv.mediacabinet.core.api.Choice,
    playingNow: Boolean,
    position: Double,
    shown: Double,
    duration: Double,
    chapters: List<Chapter>,
    chapter: Int,
    hasNext: Boolean,
    scrubbing: Boolean,
    trickplay: Trickplay?,
    sheetUrl: (String) -> String,
    menu: PlayerMenu?,
    onMenu: (PlayerMenu?) -> Unit,
    onBack: () -> Unit,
    onToggle: () -> Unit,
    onSkip: (Double) -> Unit,
    onSeekTo: (Double) -> Unit,
    onNextEpisode: () -> Unit,
    onScrub: (Double) -> Unit,
    onScrubEnd: () -> Unit,
) {
    val open = { which: PlayerMenu ->
        onMenu(
            when (menu) {
                which -> null
                else -> which
            },
        )
    }
    val transport: @Composable RowScope.() -> Unit = {
        if (chapters.isNotEmpty()) {
            RoundButton(PlayerIcons.PreviousChapter, "Previous chapter", 48.dp, 22.dp) {
                previousChapter(chapters, position)?.let(onSeekTo)
            }
        }
        RoundButton(PlayerIcons.SkipBack, "Back 10 seconds", 56.dp, 32.dp, label = "10") { onSkip(-SKIP_SECONDS) }
        PlayButton(playingNow, onToggle)
        RoundButton(PlayerIcons.SkipForward, "Forward 10 seconds", 56.dp, 32.dp, label = "10") { onSkip(SKIP_SECONDS) }
        if (chapters.isNotEmpty()) {
            val next = nextChapter(chapters, position)
            RoundButton(PlayerIcons.NextChapter, "Next chapter", 48.dp, 22.dp, enabled = next != null) {
                next?.let(onSeekTo)
            }
        }
    }
    val leftChips: @Composable RowScope.() -> Unit = {
        if (chapters.isNotEmpty()) {
            PlayerChip(
                text = when {
                    chapter >= 0 -> chapterName(chapters, chapter)
                    else -> "Chapters"
                },
                trailing = PlayerIcons.ChevronUp,
                selected = menu == PlayerMenu.Chapters,
            ) { open(PlayerMenu.Chapters) }
        }
        if (hasNext) {
            PlayerChip(text = "Next episode", icon = PlayerIcons.NextEpisode, onClick = onNextEpisode)
        }
    }
    val rightChips: @Composable RowScope.() -> Unit = {
        PlayerChip(text = qualityChip(plan), dot = modeColor(plan.mode), selected = menu == PlayerMenu.Quality) {
            open(PlayerMenu.Quality)
        }
        if (plan.version.audio.isNotEmpty()) {
            PlayerChip(
                text = audioLabel(plan).takeIf { !narrow },
                icon = PlayerIcons.Audio,
                description = "Audio: ${audioLabel(plan)}",
                selected = menu == PlayerMenu.Audio,
            ) { open(PlayerMenu.Audio) }
        }
        val subtitles = when {
            choice.subtitle != NO_SUBTITLES -> subtitlesLabel(plan, choice)
            else -> "Subtitles off"
        }
        PlayerChip(
            text = subtitles.takeIf { !narrow },
            icon = PlayerIcons.Captions,
            description = "Subtitles: $subtitles",
            selected = menu == PlayerMenu.Subtitles,
        ) { open(PlayerMenu.Subtitles) }
    }

    Box(Modifier.fillMaxSize()) {
        // Shades top and bottom, so the text reads on a bright picture.
        Box(Modifier.fillMaxWidth().height(120.dp).background(Brush.verticalGradient(listOf(Scrim, Color.Transparent))))
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .height(220.dp)
                .background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.85f)))),
        )
        if (!wide) {
            Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.25f)))
        }
        Box(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = Tokens.Space.space16.dp, vertical = Tokens.Space.space8.dp)) {
            Row(
                Modifier.align(Alignment.TopStart),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
            ) {
                RoundButton(PlayerIcons.Back, "Back", 44.dp, 22.dp, onClick = onBack)
                Column {
                    Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.ExtraBold, color = Color.White, maxLines = 1)
                    detail?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = Palette.textSecondary, maxLines = 1) }
                }
            }
            if (!wide) {
                // On a phone, the transport sits in the middle of the picture, under the thumbs.
                Row(
                    Modifier.align(Alignment.Center),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space24.dp),
                    content = transport,
                )
            }
            Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth()) {
                Timeline(position, shown, duration, chapters, trickplay.takeIf { scrubbing }, sheetUrl, chapter, onScrub, onScrubEnd)
                Row(Modifier.fillMaxWidth()) {
                    Text(clock(shown), color = Color.White, fontWeight = FontWeight.Bold, fontSize = 13.sp)
                    Text(" / ${clock(duration)}", color = Palette.textSecondary, fontSize = 13.sp, modifier = Modifier.weight(1f))
                    Text("−${clock((duration - shown).coerceAtLeast(0.0))}", color = Palette.textSecondary, fontSize = 13.sp)
                }
                Row(
                    Modifier.fillMaxWidth().padding(top = Tokens.Space.space8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        Modifier.weight(1f),
                        horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        content = leftChips,
                    )
                    if (wide) {
                        Row(
                            Modifier.padding(horizontal = Tokens.Space.space12.dp),
                            horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space16.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            content = transport,
                        )
                    }
                    Row(
                        Modifier.weight(1f),
                        horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space8.dp, Alignment.End),
                        verticalAlignment = Alignment.CenterVertically,
                        content = rightChips,
                    )
                }
            }
        }
    }
}

/** Green plays the file, teal repackages it, amber converts it. */
private fun modeColor(mode: Mode): Color = when (mode) {
    Mode.Direct -> Palette.stateAvailable
    Mode.Remux -> Palette.accent
    else -> Palette.stateAttention
}

@Composable
private fun RoundButton(
    icon: ImageVector,
    description: String,
    size: Dp,
    iconSize: Dp,
    label: String? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    Box(
        Modifier
            .size(size)
            .clip(CircleShape)
            .background(Chip)
            .clickable(enabled = enabled, onClickLabel = description, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        val tint = when {
            enabled -> Color.White
            else -> Color.White.copy(alpha = 0.4f)
        }
        Icon(icon, contentDescription = description, tint = tint, modifier = Modifier.size(iconSize))
        // The 10 sits inside the skip arrow.
        label?.let { Text(it, color = tint, fontSize = 9.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.padding(top = 2.dp)) }
    }
}

@Composable
private fun PlayButton(playing: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .size(72.dp)
            .clip(CircleShape)
            .background(Palette.text)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            when {
                playing -> PlayerIcons.Pause
                else -> PlayerIcons.Play
            },
            contentDescription = when {
                playing -> "Pause"
                else -> "Play"
            },
            tint = Palette.bg,
            modifier = Modifier.size(30.dp),
        )
    }
}

/** A pill that says what's in use and opens its list; `text` null shows only the icon. */
@Composable
private fun PlayerChip(
    text: String?,
    icon: ImageVector? = null,
    trailing: ImageVector? = null,
    dot: Color? = null,
    description: String? = null,
    selected: Boolean = false,
    onClick: () -> Unit,
) {
    val ink = when {
        selected -> Palette.bg
        else -> Color.White
    }
    Row(
        Modifier
            .height(40.dp)
            .clip(RoundedCornerShape(Tokens.Radius.pill.dp))
            .background(
                when {
                    selected -> Palette.text
                    else -> Chip
                },
            )
            .clickable(onClickLabel = description, onClick = onClick)
            .padding(horizontal = Tokens.Space.space12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        dot?.let { Box(Modifier.size(8.dp).clip(CircleShape).background(it)) }
        icon?.let { Icon(it, contentDescription = description.takeIf { text == null }, tint = ink, modifier = Modifier.size(20.dp)) }
        text?.let {
            Text(
                it,
                color = ink,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.widthIn(max = 140.dp),
            )
        }
        trailing?.let { Icon(it, contentDescription = null, tint = ink, modifier = Modifier.size(14.dp)) }
    }
}

/**
 * The slider, its track drawn with a gap where each chapter starts. While it's
 * dragged, where it's playing is grey and the way to the target teal, and the
 * frame there shows above it with its time and chapter.
 */
@Composable
private fun Timeline(
    position: Double,
    shown: Double,
    duration: Double,
    chapters: List<Chapter>,
    /** Given while scrubbing. */
    trickplay: Trickplay?,
    sheetUrl: (String) -> String,
    chapter: Int,
    onScrub: (Double) -> Unit,
    onScrubEnd: () -> Unit,
) {
    val end = duration.toFloat().coerceAtLeast(1f)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        if (trickplay != null) {
            val frame = previewFrame(trickplay, shown)
            val width = SCRUB_FRAME_WIDTH.dp
            val height = frame?.let { width * it.height / it.width } ?: 0.dp
            val fraction = (shown.toFloat() / end).coerceIn(0f, 1f)
            val x = (maxWidth * fraction - width / 2).coerceIn(0.dp, (maxWidth - width).coerceAtLeast(0.dp))
            Column(
                Modifier.offset(x = x, y = -(height + 52.dp)).width(width),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                frame?.let { ScrubFrame(it, sheetUrl(it.url), Modifier.size(width, height)) }
                Text(clock(shown), color = Color.White, fontWeight = FontWeight.ExtraBold, fontSize = 15.sp)
                if (chapter >= 0) {
                    Text(chapterName(chapters, chapter), color = Palette.textSecondary, fontSize = 12.sp, maxLines = 1)
                }
            }
        }
        TimelineSlider(position, shown, end, chapters, trickplay != null, onScrub, onScrubEnd)
    }
}

/** How wide the frame shows while scrubbing, in dp. */
private const val SCRUB_FRAME_WIDTH = 200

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
    Box(modifier.clip(RoundedCornerShape(Tokens.Radius.card.dp)).background(Color.Black)) {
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

@kotlin.OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TimelineSlider(
    position: Double,
    shown: Double,
    end: Float,
    chapters: List<Chapter>,
    scrubbing: Boolean,
    onScrub: (Double) -> Unit,
    onScrubEnd: () -> Unit,
) {
    Slider(
        value = shown.toFloat(),
        onValueChange = { onScrub(it.toDouble()) },
        onValueChangeFinished = onScrubEnd,
        valueRange = 0f..end,
        colors = SliderDefaults.colors(thumbColor = Palette.text),
        track = {
            Canvas(Modifier.fillMaxWidth().height(4.dp)) {
                val y = size.height / 2
                val at = { seconds: Double -> size.width * (seconds.toFloat() / end).coerceIn(0f, 1f) }
                drawLine(Color.White.copy(alpha = 0.25f), Offset(0f, y), Offset(size.width, y), size.height, StrokeCap.Round)
                when {
                    scrubbing -> {
                        drawLine(Color.White.copy(alpha = 0.6f), Offset(0f, y), Offset(at(position), y), size.height, StrokeCap.Round)
                        val from = minOf(position, shown)
                        val to = maxOf(position, shown)
                        if (abs(to - from) > 0) {
                            drawLine(Palette.accent, Offset(at(from), y), Offset(at(to), y), size.height)
                        }
                    }
                    else -> drawLine(Palette.accent, Offset(0f, y), Offset(at(shown), y), size.height, StrokeCap.Round)
                }
                for (chapter in chapters.drop(1)) {
                    val x = at(chapter.startSeconds)
                    drawLine(Palette.bg, Offset(x, -2.dp.toPx()), Offset(x, size.height + 2.dp.toPx()), 2.dp.toPx())
                }
            }
        },
    )
}

/**
 * The next episode, near the end: its picture with a bar counting down to it,
 * and a thin line along the bottom for what's left of this one.
 */
@Composable
private fun UpNext(
    episode: String,
    still: String?,
    ended: Boolean,
    seconds: Int,
    watched: Float,
    wide: Boolean,
    onPlay: () -> Unit,
    onDismiss: () -> Unit,
) {
    val span = UP_NEXT_SECONDS.toFloat() + COUNTDOWN_SECONDS
    val waited = ((span - seconds) / span).coerceIn(0f, 1f)
    val width = when {
        wide -> 360.dp
        else -> 260.dp
    }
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
                .safeDrawingPadding()
                .padding(Tokens.Space.space16.dp)
                .width(width),
        ) {
            Box(Modifier.fillMaxWidth().height(width * 9 / 16).clip(RoundedCornerShape(Tokens.Radius.card.dp)).background(Palette.surfaceRaised)) {
                still?.let {
                    AsyncImage(model = it, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                }
                Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp).background(Color(0x990F1115))) {
                    Box(Modifier.fillMaxWidth(waited).fillMaxHeight().background(Palette.accent))
                }
            }
            Text(
                "Up next in $seconds",
                color = Palette.accentHover,
                fontWeight = FontWeight.Bold,
                fontSize = 13.sp,
                modifier = Modifier.padding(top = Tokens.Space.space12.dp),
            )
            Text(episode, color = Color.White, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.ExtraBold, maxLines = 2)
            Row(Modifier.padding(top = Tokens.Space.space12.dp), horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space8.dp)) {
                Button(
                    onClick = onPlay,
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.text, contentColor = Palette.bg),
                ) {
                    Icon(PlayerIcons.Play, contentDescription = null, modifier = Modifier.size(16.dp))
                    Text("Play now", fontWeight = FontWeight.Bold, modifier = Modifier.padding(start = Tokens.Space.space8.dp))
                }
                Button(
                    onClick = onDismiss,
                    colors = ButtonDefaults.buttonColors(containerColor = Chip, contentColor = Color.White),
                ) {
                    Text(
                        when {
                            ended -> "Back"
                            else -> "Keep watching"
                        },
                    )
                }
            }
        }
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .safeDrawingPadding()
                .padding(horizontal = Tokens.Space.space16.dp, vertical = 6.dp)
                .fillMaxWidth()
                .height(3.dp)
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

@Composable
private fun Starting(title: String, detail: String, mode: String?, onBack: () -> Unit) {
    Box(Modifier.fillMaxSize().safeDrawingPadding().padding(Tokens.Space.space16.dp)) {
        RoundButton(PlayerIcons.Back, "Back", 44.dp, 22.dp, onClick = onBack)
        Column(
            Modifier.align(Alignment.Center),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(Tokens.Space.space8.dp),
        ) {
            CircularProgressIndicator(Modifier.size(56.dp), color = Palette.accent)
            Text(
                title,
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.ExtraBold,
                color = Color.White,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = Tokens.Space.space12.dp),
            )
            if (detail.isNotEmpty()) {
                Text(detail, color = Palette.textSecondary, textAlign = TextAlign.Center)
            }
            mode?.let { Text(it, color = Palette.textMuted, fontSize = 13.sp) }
        }
    }
}

@Composable
private fun Failed(
    what: String,
    converted: Boolean,
    reason: String,
    onRetry: () -> Unit,
    onConvert: (() -> Unit)?,
    onBack: () -> Unit,
) {
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(Tokens.Space.space24.dp),
        verticalArrangement = Arrangement.spacedBy(Tokens.Space.space8.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(PlayerIcons.Alert, contentDescription = null, tint = Palette.missing, modifier = Modifier.size(48.dp))
        Text("Playback stopped", style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.ExtraBold, color = Color.White)
        Text(
            when {
                converted -> "$what didn't play here, even converted for this phone."
                else -> "$what didn't play here."
            },
            color = Palette.textSecondary,
            textAlign = TextAlign.Center,
        )
        Text(reason, color = Palette.textMuted, fontSize = 13.sp, textAlign = TextAlign.Center)
        Row(
            Modifier.padding(top = Tokens.Space.space16.dp),
            horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
        ) {
            Button(
                onClick = onRetry,
                colors = ButtonDefaults.buttonColors(containerColor = Palette.text, contentColor = Palette.bg),
            ) {
                Text("Try again", fontWeight = FontWeight.Bold)
            }
            if (onConvert != null) {
                Button(
                    onClick = onConvert,
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.surfaceRaised, contentColor = Color.White),
                ) {
                    Text("Convert instead")
                }
            }
            Button(
                onClick = onBack,
                colors = ButtonDefaults.buttonColors(containerColor = Palette.surfaceRaised, contentColor = Color.White),
            ) {
                Text("Back")
            }
        }
    }
}

/**
 * Landscape, edge to edge without system bars (a swipe brings them back), and the
 * screen kept on, for as long as the player shows.
 */
@Composable
private fun FullScreen() {
    val view = LocalView.current
    DisposableEffect(view) {
        val activity = view.context as Activity
        val window = activity.window
        val insets = WindowCompat.getInsetsController(window, view)
        val orientation = activity.requestedOrientation
        activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        insets.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        insets.hide(WindowInsetsCompat.Type.systemBars())
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            insets.show(WindowInsetsCompat.Type.systemBars())
            activity.requestedOrientation = orientation
        }
    }
}
