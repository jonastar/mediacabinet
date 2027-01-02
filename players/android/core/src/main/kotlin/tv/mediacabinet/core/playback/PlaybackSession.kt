package tv.mediacabinet.core.playback

import android.content.Context
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.Loader
import tv.mediacabinet.core.api.Api
import tv.mediacabinet.core.api.ApiException
import tv.mediacabinet.core.api.Choice
import tv.mediacabinet.core.api.ClientCaps
import tv.mediacabinet.core.api.Mode
import tv.mediacabinet.core.api.PickedTracks
import tv.mediacabinet.core.api.PlayPlan
import tv.mediacabinet.core.api.PlaybackApi
import tv.mediacabinet.core.api.PlayerState
import tv.mediacabinet.core.api.SubtitleDelay
import tv.mediacabinet.core.api.await
import tv.mediacabinet.core.episodeLine
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request

/** What a player screen draws from. Times are the file's, in seconds. */
data class PlaybackState(
    val plan: PlayPlan? = null,
    /** The version, quality, audio and subtitles in use. */
    val choice: Choice = Choice(),
    /** Audio and subtitles are remembered for this show or movie, not for its library. */
    val forTitle: Boolean = false,
    /** A request is out, or a seek is waiting to become one. */
    val loading: Boolean = true,
    /** Why playback stopped, such as `no picture after 8 seconds`; the app says that it stopped. */
    val error: String? = null,
    val playing: Boolean = false,
    /** Something has shown, so loading after that is a pause, not the start. */
    val shown: Boolean = false,
    /** Played to the end. */
    val ended: Boolean = false,
    /**
     * Stopped on a stream the player couldn't read, and the server could convert
     * more of it. The app offers that; the session doesn't do it on its own.
     */
    val canConvert: Boolean = false,
    /** Ruled out while playing this item, for the stats panel. */
    val ruledOut: List<Failure> = emptyList(),
    val cues: List<Cue> = emptyList(),
    /** How much later than the file has them the subtitles are shown, in milliseconds; null when they can't be moved. */
    val subtitleDelay: Long? = null,
)

/** What a session needs to know about the device, apart from `Caps` so tests can stand in for it. */
interface PlaybackCaps {
    /** What to ask the server for. */
    fun forPlayback(): ClientCaps

    /** Keeps what didn't play here for next time. */
    fun remember(failures: List<Failure>)

    /** The quality last picked on this device, if any: the most to ask for until one is picked. */
    fun qualityLimit(): String?

    /** Keeps the id of a quality that was picked. */
    fun rememberQuality(id: String)
}

/**
 * Playing one item, as `web/src/core/session.ts` does in browsers, which is the
 * reference: asks the server how, plays the plan in Media3, recovers from
 * failures, seeks past what's converted, and reports progress. It has no UI, so
 * the phone and TV apps draw their own controls from `state` and `position()`.
 *
 * The stream's times start at the plan's `offset_seconds` into the file, since a
 * growing HLS playlist can start partway in. Must be used from the main thread.
 */
@OptIn(UnstableApi::class)
class PlaybackSession internal constructor(
    val player: ExoPlayer,
    private val api: PlaybackApi,
    private val http: OkHttpClient,
    private val itemId: Long,
    private val caps: PlaybackCaps,
    background: CoroutineDispatcher,
) {
    constructor(context: Context, api: Api, http: OkHttpClient, itemId: Long, caps: Caps) :
        this(buildPlayer(context, http), api, http, itemId, caps, Dispatchers.IO)

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    /** For the last report and stop, which outlive the session. */
    private val leaving = CoroutineScope(SupervisorJob() + background)

    private val mutableState = MutableStateFlow(PlaybackState())
    val state: StateFlow<PlaybackState> = mutableState.asStateFlow()

    private var asking: ClientCaps = caps.forPlayback()
    private val qualityLimit = caps.qualityLimit()
    private var unproven = mutableListOf<Failure>()
    private var started = false
    private var failedThisStream = false
    private var retries = 0
    private var lastRetryAt = 0L
    private var request: Job? = null
    private var seekTarget: Double? = null
    private var seekJob: Job? = null
    private var watchJob: Job? = null
    private var reportJob: Job? = null
    /** What the server was last told. */
    private var reported: PlayerState? = null
    private var subtitleJob: Job? = null
    /** Subtitle delays set here, by file and track: newer than the plan's. */
    private val delays = mutableMapOf<Pair<Long, String>, Long>()
    /** One not sent yet, while the presses go on. */
    private var unsavedDelay: SubtitleDelay? = null
    private var delayJob: Job? = null
    /** One on its way: a plan asked for before it's saved wouldn't have it. */
    private var savingDelay: Job? = null
    private var lastPosition = 0.0
    private var inBackground = false
    /** A stream that got ready in the background, to play when the app is back. */
    private var playOnReturn = false

    /** Where `start` was asked to begin; null is where the viewer left off. */
    private var startAt: Double? = null

    private val listener = object : Player.Listener {
        override fun onPlayerError(error: PlaybackException) {
            // 1xxx are general (timeouts, behind the live window) and 2xxx are
            // input and output: worth asking again. The rest are about the media.
            if (unreadable(error)) {
                // The server sent something broken, such as a negative start
                // time. That says nothing about this device, and converting may
                // or may not get around it, so it's offered rather than done.
                val plan = state.value.plan
                giveUp(UNREADABLE, canConvert = plan != null && nextFailure(plan, asking) != null)
                return
            }
            val network = error.errorCode in 1000..2999
            onFatal(error.errorCodeName.removePrefix("ERROR_CODE_").lowercase().replace('_', ' '), network)
        }

        override fun onTracksChanged(tracks: Tracks) {
            // Media3 plays what it can and drops the rest: a stream it can't
            // decode the picture or sound of plays on silently without it.
            for (type in listOf(C.TRACK_TYPE_VIDEO, C.TRACK_TYPE_AUDIO)) {
                if (tracks.containsType(type) && !tracks.isTypeSupported(type, false)) {
                    val what = when (type) {
                        C.TRACK_TYPE_VIDEO -> "picture"
                        else -> "sound"
                    }
                    onDecodeFailed("this device can't play the $what")
                    return
                }
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            reportChange()
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            mutableState.update { it.copy(playing = isPlaying, shown = it.shown || isPlaying) }
        }

        override fun onRenderedFirstFrame() {
            mutableState.update { it.copy(shown = true) }
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            val ended = playbackState == Player.STATE_ENDED
            if (ended != state.value.ended) {
                mutableState.update { it.copy(ended = ended) }
                if (ended) {
                    report()
                }
            }
        }
    }

    init {
        player.addListener(listener)
    }

    /** Starts playing, at `at` seconds or from where the viewer left off. */
    fun start(at: Double? = null) {
        startAt = at
        reportJob = scope.launch {
            while (true) {
                delay(REPORT_EVERY_MS)
                report()
            }
        }
        load(at)
    }

    /** Where playback is in the file; where it's headed while a seek is pending. */
    fun position(): Double {
        seekTarget?.let { return it }
        val plan = state.value.plan ?: return 0.0
        if (player.playbackState == Player.STATE_IDLE) {
            return lastPosition
        }
        lastPosition = player.currentPosition / 1000.0 + plan.offsetSeconds
        return lastPosition
    }

    /**
     * Where a new stream continues. Until one has loaded there's no position,
     * and asking for 0 would lose the viewer's place.
     */
    private fun resumeAt(): Double? = when (state.value.plan) {
        null -> startAt
        else -> position()
    }

    fun duration(): Double = state.value.plan?.version?.durationSeconds ?: 0.0

    /**
     * The subtitles on screen now: their times are the file's, moved by the
     * viewer's delay.
     */
    fun subtitleText(): String {
        if (seekTarget != null || player.playbackState == Player.STATE_IDLE) {
            return ""
        }
        val offset = state.value.plan?.offsetSeconds ?: 0.0
        val delay = (state.value.subtitleDelay ?: 0) / 1000.0
        return state.value.cues.textAt(player.currentPosition / 1000.0 + offset - delay)
    }

    /** The delay of the subtitles shown; null for none, or picture ones in a file of their own. */
    private fun delayOf(plan: PlayPlan, choice: Choice): Long? {
        val shown = plan.subtitles.firstOrNull { it.id == choice.subtitle } ?: return null
        return delays[plan.version.fileId to shown.id] ?: shown.delayMs
    }

    /**
     * Shows the subtitles this much later than the file has them, now and the
     * next time. Text moves at once; pictures are part of the video, so a new
     * stream starts once the presses stop.
     */
    fun delaySubtitles(ms: Long) {
        val current = state.value
        val plan = current.plan ?: return
        val shown = plan.subtitles.firstOrNull { it.id == current.choice.subtitle } ?: return
        val moved = ms.coerceIn(-MAX_SUBTITLE_DELAY_MS, MAX_SUBTITLE_DELAY_MS)
        delays[plan.version.fileId to shown.id] = moved
        unsavedDelay = SubtitleDelay(delayMs = moved, fileId = plan.version.fileId, subtitle = shown.id)
        mutableState.update { it.copy(subtitleDelay = moved) }
        delayJob?.cancel()
        delayJob = scope.launch {
            delay(DELAY_SETTLE_MS)
            // Not this job's to cancel any more: saving stops waiting ones.
            delayJob = null
            saveDelay()
            if (shown.url == null) {
                load(resumeAt())
            }
        }
    }

    private fun saveDelay() {
        delayJob?.cancel()
        val unsaved = unsavedDelay ?: return
        unsavedDelay = null
        // Saved also when leaving right after, like progress.
        savingDelay = leaving.launch {
            runCatching { api.saveSubtitleDelay(unsaved) }
        }
    }

    /** The app is no longer on screen: pauses, also a stream still on its way. */
    fun enterBackground() {
        inBackground = true
        player.pause()
        report()
    }

    /** Back on screen. What was playing stays paused; a stream that hadn't begun does now. */
    fun leaveBackground() {
        inBackground = false
        if (playOnReturn) {
            playOnReturn = false
            player.play()
        }
    }

    fun togglePause() {
        player.playWhenReady = !player.playWhenReady
    }

    /** Moves by this many seconds, in steps that add up while buttons are pressed. */
    fun seekBy(seconds: Double) {
        seekTo(position() + seconds)
    }

    fun seekTo(target: Double) {
        val plan = state.value.plan ?: return
        val end = duration().takeIf { it > 0 } ?: target
        val to = target.coerceIn(0.0, end)
        val inStream = to - plan.offsetSeconds
        val wholeFile = plan.mode == Mode.Direct || plan.fullLength
        val converted = inStream >= 0 && inStream <= convertedUntil()
        val requesting = request?.isActive == true
        if (!requesting && (wholeFile || converted)) {
            cancelPendingSeek()
            mutableState.update { it.copy(loading = false) }
            player.seekTo(((if (wholeFile) to else inStream) * 1000).toLong())
        } else {
            // Past what's converted, or in a stream about to be replaced, which would
            // start where it was asked to: a new one starts there, once the presses stop.
            seekTarget = to
            mutableState.update { it.copy(loading = true) }
            seekJob?.cancel()
            seekJob = scope.launch {
                delay(SEEK_SETTLE_MS)
                // Not this job's to cancel any more: `load` stops waiting seeks.
                seekJob = null
                load(to)
            }
        }
    }

    /**
     * Seeks to a time in the stream rather than the file, as the system's
     * controls give it: a growing playlist starts partway into the file.
     */
    fun seekInStream(seconds: Double) {
        val plan = state.value.plan ?: return
        seekTo(seconds + plan.offsetSeconds)
    }

    /** Changes the version, quality, audio or subtitles, restarting only if it has to. */
    fun choose(next: Choice) {
        saveDelay()
        val current = state.value
        // Pictures on their way would be part of the video, whatever is picked now.
        val pictures = request?.isActive == true && next.subtitle != current.choice.subtitle &&
            current.plan?.version?.subtitles.orEmpty().any { it.id == current.choice.subtitle && !it.text }
        val restart = current.plan == null || pictures || needsNewStream(current.plan, current.choice, next)
        next.quality?.takeIf { it != current.choice.quality }?.let(caps::rememberQuality)
        val picked = pickedTracks(current.choice, next, current.forTitle)
        if (current.plan != null && picked != null) {
            leaving.launch {
                runCatching { api.saveTracks(current.plan.sessionId, picked) }
            }
        }
        mutableState.update { it.copy(choice = next, subtitleDelay = it.plan?.let { plan -> delayOf(plan, next) }) }
        if (restart) {
            load(resumeAt())
        } else {
            loadSubtitles()
        }
    }

    /**
     * Remembers the audio and subtitles in use for this show or movie; turned
     * off, its library's apply again, from the next video on.
     */
    fun rememberForTitle(on: Boolean) {
        val current = state.value
        val plan = current.plan ?: return
        val picked = when {
            on -> PickedTracks(audioStream = current.choice.audioStream, forTitle = true, subtitle = current.choice.subtitle)
            else -> PickedTracks(forTitle = false)
        }
        mutableState.update { it.copy(forTitle = on) }
        // Saved also when leaving right after, like progress.
        val saving = leaving.async { runCatching { api.saveTracks(plan.sessionId, picked) }.isSuccess }
        scope.launch {
            if (!saving.await()) {
                mutableState.update { it.copy(forTitle = !on) }
            }
        }
    }

    /** Tries again after an error, from what's remembered. */
    fun retry() {
        asking = caps.forPlayback()
        unproven.clear()
        retries = 0
        lastRetryAt = 0
        load(resumeAt())
    }

    /**
     * Asks for a stream converted further, after one the player couldn't read
     * (`canConvert`). Only for this item: it's not remembered as something this
     * device can't play.
     */
    fun convertInstead() {
        val plan = state.value.plan ?: return
        val failure = nextFailure(plan, asking) ?: return
        asking = asking.without(failure)
        retries = 0
        mutableState.update { it.copy(error = null, canConvert = false, ruledOut = it.ruledOut + failure) }
        load(position())
    }

    /** Reports the position when leaving; `Stopped` also ends the server's session. */
    fun release() {
        saveDelay()
        report(PlayerState.Stopped)
        scope.cancel()
        player.removeListener(listener)
        player.release()
    }

    /** Saves the position, and tells the server whether it's playing, paused or done. */
    fun report(now: PlayerState? = null) {
        if (state.value.plan == null) {
            return
        }
        val position = position()
        val duration = duration().takeIf { it > 0 }
        val playerState = now ?: playerState()
        val session = state.value.plan?.sessionId ?: return
        reported = playerState
        leaving.launch {
            val gone = try {
                api.progress(session, position, duration, playerState)
                false
            } catch (e: ApiException) {
                e.status == 404
            } catch (_: Exception) {
                false
            }
            if (gone && playerState != PlayerState.Stopped) {
                scope.launch { renewSession(session) }
            }
        }
    }

    /**
     * Goes on in a new session when the server has ended this one, as after the
     * device slept: without one, nothing more is saved. Not while paused, as a
     * new stream starts playing; playing again reports, and gets here.
     */
    private fun renewSession(gone: String) {
        val current = state.value
        val playingIt = current.plan?.sessionId == gone && request?.isActive != true && seekTarget == null &&
            current.error == null && !current.ended && playerState() == PlayerState.Playing
        if (playingIt && mayRetry()) {
            load(position())
        }
    }

    /**
     * Counts a restart after the connection or the session was lost, and says
     * whether there have been too many. They're forgiven by a quiet spell, not
     * by starting to play: a stream that plays briefly and breaks each time, or
     * two players ending each other's sessions, would otherwise restart forever.
     */
    private fun mayRetry(): Boolean {
        val now = System.currentTimeMillis()
        if (now - lastRetryAt > RETRIES_FORGIVEN_AFTER_MS) {
            retries = 0
        }
        if (retries >= NETWORK_RETRIES) {
            return false
        }
        retries += 1
        lastRetryAt = now
        return true
    }

    /** Buffering still counts as playing. */
    private fun playerState() = if (player.playWhenReady) PlayerState.Playing else PlayerState.Paused

    /** Reports pausing and playing as they happen, once the stream has started. */
    private fun reportChange() {
        if (started && reported != playerState()) {
            report()
        }
    }

    /** How far the stream is converted, in the stream's own time. */
    private fun convertedUntil(): Double {
        val duration = player.duration
        return if (duration == C.TIME_UNSET) {
            0.0
        } else {
            duration / 1000.0
        }
    }

    private fun cancelPendingSeek() {
        seekJob?.cancel()
        seekTarget = null
    }

    private fun stopServerSide(plan: PlayPlan?) {
        val session = plan?.sessionId ?: return
        leaving.launch {
            runCatching { api.stopStream(session) }
        }
    }

    private fun load(at: Double?) {
        request?.cancel()
        saveDelay()
        // This one goes where the seek was going.
        seekJob?.cancel()
        mutableState.update { it.copy(loading = true) }
        request = scope.launch {
            savingDelay?.join()
            val asked = state.value.choice
            val plan = try {
                requestPlan(asked, at)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                seekTarget = null
                mutableState.update { it.copy(loading = false, error = e.message ?: "The server couldn't be reached") }
                return@launch
            }
            attach(plan, asked)
        }
    }

    /**
     * A new plan for the session playing this item, or a new session. A
     * session the server no longer has (it restarted, or the session went
     * quiet) is replaced by a new one.
     */
    private suspend fun requestPlan(asked: Choice, at: Double?): PlayPlan {
        val current = state.value.plan
        val choice = asked.copy(qualityLimit = qualityLimit)
        if (current == null || current.context.itemId != itemId) {
            return newSession(choice, at)
        }
        return try {
            api.replan(current.sessionId, choice, asking, at)
        } catch (e: ApiException) {
            if (e.status != 404) {
                throw e
            }
            newSession(choice, at)
        }
    }

    /**
     * A new session. The server may have made it by the time the request is given
     * up, on leaving or for another choice, so the answer is waited for to end it.
     */
    private suspend fun newSession(choice: Choice, at: Double?): PlayPlan {
        val caps = asking
        val answer = leaving.async { api.play(itemId, choice, caps, at) }
        try {
            return answer.await()
        } catch (e: CancellationException) {
            leaving.launch {
                runCatching { api.stopStream(answer.await().sessionId) }
            }
            throw e
        }
    }

    /**
     * The subtitles to show with `plan`: its own, unless others were picked while
     * it was on its way. Picking text ones, or none, doesn't ask for another plan.
     */
    private fun subtitleFor(plan: PlayPlan, asked: Choice): String {
        val current = state.value
        val picked = current.choice.subtitle
        val here = picked == NO_SUBTITLES ||
            (plan.version.fileId == current.plan?.version?.fileId && plan.subtitles.any { it.id == picked })
        if (picked != null && picked != asked.subtitle && here) {
            return picked
        }
        return plan.subtitle ?: NO_SUBTITLES
    }

    /** Plays `plan`, the answer to asking for `asked`. */
    private fun attach(plan: PlayPlan, asked: Choice) {
        val subtitle = subtitleFor(plan, asked)
        val old = state.value.plan
        if (old != null && old.sessionId != plan.sessionId) {
            stopServerSide(old)
        }
        watchJob?.cancel()
        val hls = plan.url.substringBefore('?').endsWith(".m3u8")
        val item = MediaItem.Builder().setUri(api.url(plan.url).toString())
        // What the system shows: the title, and an episode's number and name under its series.
        val playing = plan.context
        val metadata = MediaMetadata.Builder()
            .setTitle(playing.seriesTitle ?: playing.title)
            .setIsPlayable(true)
        if (playing.seriesTitle != null) {
            metadata.setArtist(episodeLine(playing.number, playing.title))
        }
        item.setMediaMetadata(metadata.build())
        if (hls) {
            item.setMimeType(MimeTypes.APPLICATION_M3U8)
        }
        if (hls && !plan.fullLength) {
            // The playlist grows as ffmpeg works, so Media3 sees a live stream.
            // Play it from the start at normal speed, not near its live edge.
            item.setLiveConfiguration(
                MediaItem.LiveConfiguration.Builder().setMinPlaybackSpeed(1f).setMaxPlaybackSpeed(1f).build(),
            )
        }
        // The file and a full-length playlist start at the resume point; a
        // growing playlist starts there already.
        val startMs = ((plan.startSeconds - plan.offsetSeconds).coerceAtLeast(0.0) * 1000).toLong()
        lastPosition = plan.startSeconds
        seekTarget = null
        started = false
        failedThisStream = false
        mutableState.update {
            val choice = it.choice.copy(
                fileId = plan.version.fileId,
                audioStream = plan.audioStream,
                subtitle = subtitle,
            )
            it.copy(
                plan = plan,
                choice = choice,
                subtitleDelay = delayOf(plan, choice),
                // Later plans may have been made before a change to it was saved.
                forTitle = when (old?.sessionId) {
                    plan.sessionId -> it.forTitle
                    else -> plan.tracksForTitle
                },
                loading = false,
                error = null,
                canConvert = false,
            )
        }
        player.setMediaItem(item.build(), startMs)
        player.prepare()
        // One asked for before the app was left mustn't start playing behind others.
        player.playWhenReady = !inBackground
        playOnReturn = inBackground
        watchJob = scope.launch { watchForPicture() }
        loadSubtitles()
    }

    /**
     * Tells whether the stream starts playing, as `web/src/core/watchdog.ts`
     * does: started once it has played a moment, failed if it has data and
     * shows nothing for a while. A slow network isn't a failure.
     */
    private suspend fun watchForPicture() {
        var stuck = 0
        var played = 0L
        var last = player.currentPosition
        while (true) {
            delay(1000)
            val now = player.currentPosition
            if (player.isPlaying && now > last) {
                played += now - last
            }
            last = now
            if (played > PLAYED_MS) {
                onStarted()
                return
            }
            val buffered = player.bufferedPosition - now
            val waiting = player.playWhenReady && !player.isPlaying && buffered >= BUFFERED_ENOUGH_MS
            if (waiting) {
                stuck += 1
            } else {
                stuck = 0
            }
            if (stuck >= NO_PICTURE_SECONDS) {
                onDecodeFailed("no picture after $NO_PICTURE_SECONDS seconds")
                return
            }
        }
    }

    private fun onStarted() {
        started = true
        caps.remember(unproven)
        unproven.clear()
        reportChange()
    }

    private fun onFatal(message: String, network: Boolean) {
        if (!network) {
            onDecodeFailed(message)
            return
        }
        if (mayRetry()) {
            // A stream that ended on the server (idle too long) restarts where it was.
            load(position())
        } else {
            giveUp(message)
        }
    }

    private fun onDecodeFailed(message: String) {
        // One stream can fail several ways at once; the first one counts.
        if (failedThisStream) {
            return
        }
        failedThisStream = true
        watchJob?.cancel()
        val plan = state.value.plan
        val failure = plan?.let { nextFailure(it, asking) }
        if (failure == null) {
            giveUp(message)
            return
        }
        asking = asking.without(failure)
        // Something that broke partway through a file says little about the device.
        if (!started) {
            unproven += failure
        }
        mutableState.update { it.copy(ruledOut = it.ruledOut + failure) }
        load(position())
    }

    private fun giveUp(message: String, canConvert: Boolean = false) {
        player.stop()
        watchJob?.cancel()
        mutableState.update { it.copy(error = message, loading = false, canConvert = canConvert) }
    }

    private fun loadSubtitles() {
        subtitleJob?.cancel()
        val current = state.value
        val url = current.plan?.let { subtitleUrl(it, current.choice) }
        if (url == null) {
            mutableState.update { it.copy(cues = emptyList()) }
            return
        }
        subtitleJob = scope.launch {
            val cues = try {
                // Reading the body blocks, so not on the main thread.
                withContext(Dispatchers.IO) {
                    http.newCall(Request.Builder().url(api.url(url)).build()).await().use { parseVtt(it.body.string()) }
                }
            } catch (e: CancellationException) {
                // Replaced by another choice, which sets the cues itself.
                throw e
            } catch (e: Exception) {
                emptyList()
            }
            mutableState.update { it.copy(cues = cues) }
        }
    }

    private companion object {
        fun buildPlayer(context: Context, http: OkHttpClient): ExoPlayer = ExoPlayer.Builder(context)
            .setMediaSourceFactory(DefaultMediaSourceFactory(context).setDataSourceFactory(OkHttpDataSource.Factory(http)))
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(),
                true,
            )
            .setHandleAudioBecomingNoisy(true)
            // The steps of the system's skip buttons, as the app's own.
            .setSeekBackIncrementMs(SKIP_MS)
            .setSeekForwardIncrementMs(SKIP_MS)
            .build()

        const val UNREADABLE = "the server sent a stream this player can't read"
        /** Between reports; pausing and playing are reported right away. */
        const val REPORT_EVERY_MS = 30_000L
        const val SKIP_MS = 10_000L
        /** Waits for more presses, so seeking doesn't start a stream per press. */
        const val SEEK_SETTLE_MS = 600L
        /** Waits for more presses, so moving subtitles doesn't save, or start a stream, per press. */
        const val DELAY_SETTLE_MS = 600L
        const val NETWORK_RETRIES = 2
        const val RETRIES_FORGIVEN_AFTER_MS = 5 * 60 * 1000L
        /** How long video may have data to play and still show nothing. */
        const val NO_PICTURE_SECONDS = 8
        /** Enough buffered that not playing can't be the network's fault. */
        const val BUFFERED_ENOUGH_MS = 2000L
        /** Played this much, so it's really playing, and not just a first frame. */
        const val PLAYED_MS = 200L
    }
}

/**
 * A stream Media3 couldn't read. A parser that throws something other than a
 * `ParserException` (such as a negative `tfdt` in an HLS fragment) comes out as
 * an `UnexpectedLoaderException`, under an input and output error code.
 */
@OptIn(UnstableApi::class)
private fun unreadable(error: PlaybackException): Boolean {
    var cause: Throwable? = error.cause
    while (cause != null) {
        if (cause is Loader.UnexpectedLoaderException) {
            return true
        }
        cause = cause.cause
    }
    return false
}
