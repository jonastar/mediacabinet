package tv.mediacabinet.phone.ui

import android.app.Activity
import android.content.pm.ActivityInfo
import android.view.WindowManager
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.height
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.Lifecycle
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaSession
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import tv.mediacabinet.core.playback.SystemPlayer
import tv.mediacabinet.core.playback.pictureInPictureAspect
import kotlin.math.roundToInt
import tv.mediacabinet.core.api.Chapter
import tv.mediacabinet.core.api.Trickplay
import tv.mediacabinet.core.playback.PreviewFrame
import tv.mediacabinet.core.playback.previewFrame
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import tv.mediacabinet.core.playback.chapterAt
import tv.mediacabinet.core.playback.chapterName
import tv.mediacabinet.core.playback.nextChapter
import tv.mediacabinet.core.playback.previousChapter
import androidx.media3.ui.compose.PlayerSurface
import androidx.media3.ui.compose.modifiers.resizeWithContentScale
import androidx.media3.ui.compose.state.rememberPresentationState
import tv.mediacabinet.core.Tokens
import tv.mediacabinet.core.clock
import tv.mediacabinet.core.episodeLine
import tv.mediacabinet.core.playback.PlaybackSession
import tv.mediacabinet.phone.AppModel
import kotlinx.coroutines.delay

private const val HIDE_CONTROLS_MS = 4000L
private const val SKIP_SECONDS = 10.0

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
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        session.player.pause()
        session.report()
    }

    val state by session.state.collectAsStateWithLifecycle()
    var position by remember { mutableDoubleStateOf(0.0) }
    var subtitle by remember { mutableStateOf("") }
    var scrubbing by remember { mutableStateOf<Double?>(null) }
    var controls by remember { mutableStateOf(true) }
    var lastTouch by remember { mutableStateOf(0L) }

    LaunchedEffect(session) {
        while (true) {
            position = session.position()
            subtitle = session.subtitleText()
            delay(250)
        }
    }
    // Controls hide while playing, a moment after the last touch.
    LaunchedEffect(controls, state.playing, lastTouch, scrubbing) {
        if (controls && state.playing && scrubbing == null) {
            delay(HIDE_CONTROLS_MS)
            controls = false
        }
    }
    val touched = {
        lastTouch = System.currentTimeMillis()
    }

    val presentation = rememberPresentationState(session.player)
    var videoBounds by remember { mutableStateOf<android.graphics.Rect?>(null) }
    val aspect = presentation.videoSizeDp?.let { pictureInPictureAspect(it.width.roundToInt(), it.height.roundToInt()) }
    PictureInPicture(playing = state.playing, aspect = aspect, video = videoBounds)
    val inWindow = inPictureInPicture()

    Box(
        Modifier
            .fillMaxSize()
            .background(Color.Black)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {
                controls = !controls
                touched()
            },
    ) {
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
                            controls -> 96.dp
                            else -> 24.dp
                        },
                        start = 24.dp,
                        end = 24.dp,
                    )
                    .background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(4.dp))
                    .padding(horizontal = 8.dp, vertical = 2.dp),
            )
        }

        val error = state.error
        when {
            error != null -> PlayerProblem(error, onRetry = session::retry, onClose = { model.back() })
            state.loading || state.plan == null -> CircularProgressIndicator(Modifier.align(Alignment.Center))
        }

        // The small window has the system's own buttons, from the media session.
        AnimatedVisibility(controls && error == null && !inWindow, enter = fadeIn(), exit = fadeOut(), modifier = Modifier.fillMaxSize()) {
            val playing = state.plan?.context
            Controls(
                // An episode shows its series above its own number and title.
                title = playing?.seriesTitle ?: playing?.title ?: title,
                detail = playing?.takeIf { it.seriesTitle != null }?.let { episodeLine(it.number, it.title) },
                playing = state.playing,
                position = scrubbing ?: position,
                duration = session.duration(),
                chapters = state.plan?.version?.chapters.orEmpty(),
                trickplay = state.plan?.version?.trickplay,
                scrubbing = scrubbing != null,
                sheetUrl = { model.api().url(it).toString() },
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
                onScrub = { scrubbing = it },
                onScrubEnd = {
                    scrubbing?.let(session::seekTo)
                    scrubbing = null
                    touched()
                },
            )
        }
    }
}

@Composable
private fun Controls(
    title: String,
    detail: String?,
    playing: Boolean,
    position: Double,
    duration: Double,
    chapters: List<Chapter>,
    trickplay: Trickplay?,
    scrubbing: Boolean,
    sheetUrl: (String) -> String,
    onBack: () -> Unit,
    onToggle: () -> Unit,
    onSkip: (Double) -> Unit,
    onSeekTo: (Double) -> Unit,
    onScrub: (Double) -> Unit,
    onScrubEnd: () -> Unit,
) {
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f)).safeDrawingPadding()) {
        Row(Modifier.align(Alignment.TopStart).padding(Tokens.Space.space8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back", tint = Color.White)
            }
            Column {
                Text(title, style = MaterialTheme.typography.titleMedium, color = Color.White, maxLines = 1)
                detail?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = Palette.textSecondary, maxLines = 1) }
            }
        }
        Column(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(horizontal = Tokens.Space.space16.dp, vertical = Tokens.Space.space8.dp),
        ) {
            // Left to right: play or pause, skip back and forward, then the timeline.
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space4.dp)) {
                IconButton(onClick = onToggle, modifier = Modifier.size(48.dp)) {
                    Icon(
                        when {
                            playing -> PauseIcon
                            else -> Icons.Default.PlayArrow
                        },
                        contentDescription = when {
                            playing -> "Pause"
                            else -> "Play"
                        },
                        tint = Color.White,
                    )
                }
                SkipButton("−10", "Back 10 seconds") { onSkip(-SKIP_SECONDS) }
                SkipButton("+10", "Forward 10 seconds") { onSkip(SKIP_SECONDS) }
                if (chapters.isNotEmpty()) {
                    IconButton(onClick = { previousChapter(chapters, position)?.let(onSeekTo) }, modifier = Modifier.size(48.dp)) {
                        Icon(SkipPreviousIcon, contentDescription = "Previous chapter", tint = Color.White)
                    }
                    val next = nextChapter(chapters, position)
                    IconButton(onClick = { next?.let(onSeekTo) }, enabled = next != null, modifier = Modifier.size(48.dp)) {
                        Icon(
                            SkipNextIcon,
                            contentDescription = "Next chapter",
                            tint = if (next != null) Color.White else Palette.textSecondary,
                        )
                    }
                }
                Text(
                    "${clock(position)} / ${clock(duration)}",
                    color = Color.White,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 13.sp,
                    modifier = Modifier.padding(start = Tokens.Space.space8.dp),
                )
                val chapter = chapterAt(chapters, position)
                if (chapter >= 0) {
                    Text(
                        chapterName(chapters, chapter),
                        color = Palette.textSecondary,
                        fontSize = 13.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(start = Tokens.Space.space8.dp),
                    )
                }
            }
            Timeline(position, duration, chapters, trickplay.takeIf { scrubbing }, sheetUrl, onScrub, onScrubEnd)
        }
    }
}

/**
 * The slider, its track drawn with a gap where each chapter starts. While it's
 * dragged, the frame there shows above it, when the file has preview frames.
 */
@kotlin.OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Timeline(
    position: Double,
    duration: Double,
    chapters: List<Chapter>,
    /** Given while scrubbing. */
    trickplay: Trickplay?,
    sheetUrl: (String) -> String,
    onScrub: (Double) -> Unit,
    onScrubEnd: () -> Unit,
) {
    val end = duration.toFloat().coerceAtLeast(1f)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val frame = trickplay?.let { previewFrame(it, position) }
        if (frame != null) {
            val width = SCRUB_FRAME_WIDTH.dp
            val height = width * frame.height / frame.width
            val fraction = (position.toFloat() / end).coerceIn(0f, 1f)
            val x = (maxWidth * fraction - width / 2).coerceIn(0.dp, (maxWidth - width).coerceAtLeast(0.dp))
            ScrubFrame(
                frame,
                sheetUrl(frame.url),
                Modifier.offset(x = x, y = -(height + Tokens.Space.space8.dp)).size(width, height),
            )
        }
        TimelineSlider(position, end, chapters, onScrub, onScrubEnd)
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
    Box(modifier.clip(RoundedCornerShape(6.dp)).background(Color.Black)) {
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
    end: Float,
    chapters: List<Chapter>,
    onScrub: (Double) -> Unit,
    onScrubEnd: () -> Unit,
) {
    Slider(
        value = position.toFloat(),
        onValueChange = { onScrub(it.toDouble()) },
        onValueChangeFinished = onScrubEnd,
        valueRange = 0f..end,
        colors = SliderDefaults.colors(thumbColor = Palette.accent),
        track = { state ->
            Canvas(Modifier.fillMaxWidth().height(4.dp)) {
                val y = size.height / 2
                val played = size.width * ((state.value - state.valueRange.start) / end).coerceIn(0f, 1f)
                drawLine(Color.White.copy(alpha = 0.25f), Offset(0f, y), Offset(size.width, y), size.height, StrokeCap.Round)
                drawLine(Palette.accent, Offset(0f, y), Offset(played, y), size.height, StrokeCap.Round)
                for (chapter in chapters.drop(1)) {
                    val x = size.width * (chapter.startSeconds.toFloat() / end)
                    drawLine(Color.Black.copy(alpha = 0.7f), Offset(x, 0f), Offset(x, size.height), 2.dp.toPx())
                }
            }
        },
    )
}

@Composable
private fun SkipButton(label: String, description: String, onClick: () -> Unit) {
    Box(
        Modifier
            .size(48.dp)
            .clickable(onClick = onClick, onClickLabel = description),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = Color.White, style = MaterialTheme.typography.labelLarge)
    }
}

@Composable
private fun PlayerProblem(message: String, onRetry: () -> Unit, onClose: () -> Unit) {
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(Tokens.Space.space24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(message, color = Color.White, textAlign = TextAlign.Center)
        Row(
            Modifier.padding(top = Tokens.Space.space24.dp),
            horizontalArrangement = Arrangement.spacedBy(Tokens.Space.space12.dp),
        ) {
            Button(onClick = onRetry) {
                Text("Try again")
            }
            OutlinedButton(onClick = onClose) {
                Text("Close")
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

/** Material's pause icon, which the core icon set leaves out. */
private val SkipPreviousIcon: ImageVector = ImageVector.Builder("SkipPrevious", 24.dp, 24.dp, 24f, 24f).apply {
    path(fill = SolidColor(Color.White)) {
        moveTo(6f, 6f)
        horizontalLineToRelative(2f)
        verticalLineToRelative(12f)
        horizontalLineTo(6f)
        close()
        moveTo(9.5f, 12f)
        lineToRelative(8.5f, 6f)
        verticalLineTo(6f)
        close()
    }
}.build()

private val SkipNextIcon: ImageVector = ImageVector.Builder("SkipNext", 24.dp, 24.dp, 24f, 24f).apply {
    path(fill = SolidColor(Color.White)) {
        moveTo(6f, 18f)
        lineToRelative(8.5f, -6f)
        lineTo(6f, 6f)
        close()
        moveTo(16f, 6f)
        verticalLineToRelative(12f)
        horizontalLineToRelative(2f)
        verticalLineTo(6f)
        close()
    }
}.build()

private val PauseIcon: ImageVector = ImageVector.Builder("Pause", 24.dp, 24.dp, 24f, 24f).apply {
    path(fill = SolidColor(Color.White)) {
        moveTo(6f, 19f)
        horizontalLineToRelative(4f)
        verticalLineTo(5f)
        horizontalLineTo(6f)
        close()
        moveTo(14f, 5f)
        verticalLineToRelative(14f)
        horizontalLineToRelative(4f)
        verticalLineTo(5f)
        close()
    }
}.build()
