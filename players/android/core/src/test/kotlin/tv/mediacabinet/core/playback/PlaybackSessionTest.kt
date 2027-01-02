package tv.mediacabinet.core.playback

import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import tv.mediacabinet.core.api.ApiException
import tv.mediacabinet.core.api.AudioQuality
import tv.mediacabinet.core.api.Choice
import tv.mediacabinet.core.api.ClientCaps
import tv.mediacabinet.core.api.ItemWatch
import tv.mediacabinet.core.api.Mode
import tv.mediacabinet.core.api.PickedTracks
import tv.mediacabinet.core.api.PlayContext
import tv.mediacabinet.core.api.PlayPlan
import tv.mediacabinet.core.api.PlaybackApi
import tv.mediacabinet.core.api.PlayerState
import tv.mediacabinet.core.api.SubtitleDelay
import tv.mediacabinet.core.api.SubtitleSource
import tv.mediacabinet.core.api.SubtitleTrack
import tv.mediacabinet.core.api.Version
import java.io.IOException
import java.lang.reflect.Proxy

/** The cases of `web/src/core/session.test.ts`, which is the reference: keep them in step. */
@OptIn(ExperimentalCoroutinesApi::class)
class PlaybackSessionTest {
    private val main = UnconfinedTestDispatcher()
    private val server = FakeApi()
    private val screen = FakePlayer()
    private val remembered = mutableListOf<Failure>()
    private val picked = mutableListOf<String>()
    private val caps = object : PlaybackCaps {
        override fun forPlayback() = ClientCaps(containers = listOf("mkv", "mp4"))

        override fun remember(failures: List<Failure>) {
            remembered += failures
        }

        override fun qualityLimit() = "1080p"

        override fun rememberQuality(id: String) {
            picked += id
        }
    }
    private lateinit var session: PlaybackSession

    @Before
    fun setUp() {
        Dispatchers.setMain(main)
        session = PlaybackSession(screen.player, server, OkHttpClient(), ITEM, caps, main)
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun test(body: suspend TestScope.() -> Unit) = runTest(StandardTestDispatcher(main.scheduler)) {
        try {
            body()
        } finally {
            // Its reports go on until then, and `runTest` waits for everything scheduled.
            session.release()
        }
    }

    private fun TestScope.wait(ms: Long) {
        advanceTimeBy(ms)
        runCurrent()
    }

    @Test
    fun `pausing and playing are reported at once, and the rest every 30 seconds`() = test {
        session.start()
        // Not started yet.
        assertEquals(emptyList<Report>(), server.reports)
        screen.isPlaying = true
        screen.position += 1000
        wait(1000)
        assertEquals(listOf(PlayerState.Playing), server.reports.map { it.state })
        session.togglePause()
        assertEquals(Report("s1", 301.0, 1200.0, PlayerState.Paused), server.reports.last())
        session.togglePause()
        assertEquals(PlayerState.Playing, server.reports.last().state)
        assertEquals(3, server.reports.size)
        wait(28_000)
        assertEquals(3, server.reports.size)
        wait(1000)
        assertEquals(4, server.reports.size)
    }

    /** Plays a stream that grows, converted from 300 s on, 60 s so far. */
    private fun growing() {
        server.plan = { at -> direct(at).copy(mode = Mode.Transcode, offsetSeconds = at) }
        session.start()
        screen.duration = 60_000
        screen.position = 20_000
    }

    @Test
    fun `trying again after a failed start still continues where the viewer left off`() = test {
        server.failing = true
        session.start()
        assertEquals("offline", session.state.value.error)
        server.failing = false
        session.retry()
        assertEquals(listOf(null, null), server.plays)
        assertNull(session.state.value.error)
        assertEquals(300.0, session.position(), 0.0)
    }

    @Test
    fun `the quality last picked is the limit, and only a new pick is remembered`() = test {
        session.start()
        assertEquals(Choice(qualityLimit = "1080p"), server.choices.last())
        session.choose(session.state.value.choice.copy(quality = "720p"))
        session.choose(Choice(fileId = 8, quality = "720p"))
        session.choose(session.state.value.choice.copy(subtitle = "stream:3"))
        assertEquals(listOf("720p"), picked)
        assertEquals(Choice(fileId = 8, quality = "720p", qualityLimit = "1080p"), server.choices.last())
    }

    @Test
    fun `audio and subtitles are remembered when picked, for the library or the title`() = test {
        server.plan = { at -> direct(at).copy(audioStream = 1, subtitle = "stream:3") }
        session.start()
        val choice = { session.state.value.choice }
        assertEquals("stream:3", choice().subtitle)
        session.choose(choice().copy(subtitle = "off"))
        session.choose(choice().copy(quality = "720p"))
        // Another version starts from what's remembered, so nothing was picked.
        session.choose(Choice(fileId = 8))
        assertEquals(listOf(PickedTracks(forTitle = false, subtitle = "off")), server.saved)
        session.rememberForTitle(true)
        session.choose(choice().copy(audioStream = 2))
        session.rememberForTitle(false)
        assertEquals(
            listOf(
                PickedTracks(forTitle = true, audioStream = 1, subtitle = "stream:3"),
                PickedTracks(forTitle = true, audioStream = 2),
                PickedTracks(forTitle = false),
            ),
            server.saved.drop(1),
        )
        server.failing = true
        session.rememberForTitle(true)
        assertFalse(session.state.value.forTitle)
    }

    @Test
    fun `trying again keeps the start that was asked for`() = test {
        server.failing = true
        session.start(0.0)
        server.failing = false
        session.retry()
        assertEquals(listOf<Double?>(0.0, 0.0), server.plays)
        assertEquals(0.0, session.position(), 0.0)
    }

    @Test
    fun `trying again later continues where playback was, while the player has nothing`() = test {
        session.start()
        screen.position = 450_000
        assertEquals(450.0, session.position(), 0.0)
        screen.state = Player.STATE_IDLE
        screen.position = 0
        session.retry()
        assertEquals(listOf<Double?>(450.0), server.replans)
    }

    @Test
    fun `leaving saves the position, and leaves ending the session to that report`() = test {
        session.start()
        screen.position = 450_000
        session.release()
        assertEquals(Report("s1", 450.0, 1200.0, PlayerState.Stopped), server.reports.last())
        assertEquals(emptyList<String>(), server.stopped)
    }

    @Test
    fun `seeking within what is converted moves the player`() = test {
        growing()
        session.seekTo(350.0)
        assertEquals(50_000, screen.position)
        wait(1000)
        assertEquals(emptyList<Double?>(), server.replans)
    }

    @Test
    fun `seeks past what is converted add up, and ask once they stop`() = test {
        growing()
        session.seekBy(100.0)
        wait(300)
        session.seekBy(100.0)
        assertEquals(520.0, session.position(), 0.0)
        wait(300)
        assertEquals(emptyList<Double?>(), server.replans)
        wait(300)
        assertEquals(listOf<Double?>(520.0), server.replans)
        assertFalse(session.state.value.loading)
    }

    @Test
    fun `seeking back before the new stream is asked for stays with this one`() = test {
        growing()
        session.seekTo(900.0)
        assertTrue(session.state.value.loading)
        session.seekTo(310.0)
        assertFalse(session.state.value.loading)
        wait(1000)
        assertEquals(emptyList<Double?>(), server.replans)
        assertEquals(310.0, session.position(), 0.0)
    }

    @Test
    fun `seeking back while the new stream is on its way ends up there`() = test {
        growing()
        server.hold = CompletableDeferred()
        session.seekTo(900.0)
        wait(600)
        assertEquals(listOf<Double?>(900.0), server.replans)
        // The server is already replacing the stream playing here.
        session.seekTo(310.0)
        server.hold?.complete(Unit)
        wait(600)
        assertEquals(listOf<Double?>(900.0, 310.0), server.replans)
        assertFalse(session.state.value.loading)
        assertEquals(310.0, session.state.value.plan?.startSeconds)
    }

    @Test
    fun `another quality goes where a seek was going`() = test {
        growing()
        session.seekTo(900.0)
        session.choose(session.state.value.choice.copy(quality = "480p"))
        wait(1000)
        assertEquals(listOf<Double?>(900.0), server.replans)
    }

    @Test
    fun `a stream that keeps breaking is given up on, and can be tried again`() = test {
        session.start()
        screen.position = 450_000
        repeat(3) {
            screen.breaks(PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED)
            screen.position = 450_000
        }
        assertEquals(listOf<Double?>(450.0, 450.0), server.replans)
        assertEquals("io network connection failed", session.state.value.error)
        session.retry()
        assertNull(session.state.value.error)
        assertEquals(450.0, server.replans.last())
    }

    @Test
    fun `a plan that arrives after leaving is ended`() = test {
        server.hold = CompletableDeferred()
        session.start()
        session.release()
        assertEquals(emptyList<String>(), server.stopped)
        server.hold?.complete(Unit)
        assertEquals(listOf("s1"), server.stopped)
    }

    @Test
    fun `what doesn't play is converted, and remembered once that plays`() = test {
        session.start()
        screen.breaks(PlaybackException.ERROR_CODE_DECODING_FAILED)
        assertEquals(listOf("mp4"), server.asked.last().containers)
        assertEquals(emptyList<Failure>(), remembered)
        screen.isPlaying = true
        screen.position += 500
        wait(1000)
        assertEquals(listOf(Failure(Failure.Kind.Containers, "mkv")), remembered)
    }

    @Test
    fun `a video that gets ready in the background waits until the app is back`() = test {
        server.hold = CompletableDeferred()
        session.start()
        session.enterBackground()
        server.hold?.complete(Unit)
        assertEquals(300.0, session.state.value.plan?.startSeconds)
        assertFalse(screen.playWhenReady)
        session.leaveBackground()
        assertTrue(screen.playWhenReady)
    }

    /** Text subtitles moved before, another text track, and pictures if chosen. */
    private fun withSubtitles(subtitle: String) = { at: Double ->
        direct(at).copy(
            subtitle = subtitle,
            subtitles = listOfNotNull(
                SubtitleSource(delayMs = 500, id = "stream:2", url = "/subs/2"),
                SubtitleSource(delayMs = 0, id = "sidecar:2", url = "/subs/s2"),
                // Listed only while it's drawn onto the video.
                SubtitleSource(delayMs = 0, id = "stream:3").takeIf { subtitle == "stream:3" },
            ),
        )
    }

    @Test
    fun `text subtitles move at once, each track by its own delay, and it is saved once`() = test {
        server.plan = withSubtitles("stream:2")
        session.start()
        val delay = { session.state.value.subtitleDelay }
        assertEquals(500L, delay())
        session.delaySubtitles(600)
        session.delaySubtitles(700)
        assertEquals(700L, delay())
        assertEquals(emptyList<SubtitleDelay>(), server.delays)
        wait(600)
        assertEquals(listOf(SubtitleDelay(delayMs = 700, fileId = 7, subtitle = "stream:2")), server.delays)
        assertEquals(emptyList<Double?>(), server.replans)

        // Another track has its own, and a change not saved yet isn't lost.
        session.delaySubtitles(800)
        session.choose(session.state.value.choice.copy(subtitle = "sidecar:2"))
        assertEquals(SubtitleDelay(delayMs = 800, fileId = 7, subtitle = "stream:2"), server.delays.last())
        assertEquals(0L, delay())
        session.choose(session.state.value.choice.copy(subtitle = "stream:2"))
        assertEquals(800L, delay())
        session.choose(session.state.value.choice.copy(subtitle = NO_SUBTITLES))
        assertNull(delay())
    }

    @Test
    fun `moving picture subtitles starts a new stream, after the delay is saved`() = test {
        server.plan = withSubtitles("stream:3")
        session.start()
        session.delaySubtitles(100)
        session.delaySubtitles(1100)
        wait(600)
        assertEquals(listOf("delay", "replan"), server.order)
        assertEquals(1100L, session.state.value.subtitleDelay)
    }

    /** Plays from 300 seconds on, and is at 450 by now. */
    private fun TestScope.playing() {
        session.start()
        screen.isPlaying = true
        screen.position += 1000
        wait(1000)
        screen.position = 450_000
    }

    @Test
    fun `a session the server has ended is replaced, where playback is`() = test {
        playing()
        server.gone += "s1"
        server.plan = { at -> direct(at).copy(sessionId = "s2") }
        wait(30_000)
        assertEquals(listOf(null, 450.0), server.plays)
        wait(30_000)
        assertEquals("s2", server.reports.last().session)
        assertEquals(2, server.plays.size)
    }

    @Test
    fun `a session that ended while paused is replaced once it plays again`() = test {
        playing()
        session.togglePause()
        server.gone += "s1"
        server.plan = { at -> direct(at).copy(sessionId = "s2") }
        wait(60_000)
        assertEquals(1, server.plays.size)
        session.togglePause()
        assertEquals(listOf(null, 450.0), server.plays)
    }

    @Test
    fun `players ending each other's sessions stop after two tries, and leaving starts none`() = test {
        playing()
        var n = 1
        server.gone += "s1"
        server.plan = { at ->
            n += 1
            server.gone += "s$n"
            direct(at).copy(sessionId = "s$n")
        }
        wait(150_000)
        assertEquals(3, server.plays.size)
        session.release()
        assertEquals(3, server.plays.size)
    }

    @Test
    fun `subtitles picked while a new stream is on its way are kept`() = test {
        server.plan = withSubtitles("stream:2")
        session.start()
        val choice = { session.state.value.choice }
        val pick = { subtitle: String, quality: String ->
            val hold = CompletableDeferred<Unit>()
            server.hold = hold
            session.choose(choice().copy(quality = quality))
            session.choose(choice().copy(subtitle = subtitle))
            hold.complete(Unit)
        }
        pick("sidecar:2", "720p")
        assertEquals(1, server.replans.size)
        assertEquals("sidecar:2", choice().subtitle)
        pick(NO_SUBTITLES, "480p")
        assertEquals(NO_SUBTITLES, choice().subtitle)
        // Nothing picked meanwhile: what the server says counts.
        session.choose(choice().copy(quality = "720p"))
        assertEquals("stream:2", choice().subtitle)
    }

    @Test
    fun `text subtitles picked while picture ones are on their way get a stream without`() = test {
        val tracks = listOf(
            SubtitleTrack(id = "stream:2", text = true),
            SubtitleTrack(id = "stream:3", text = false),
        )
        server.plan = { at -> withSubtitles("stream:2")(at).let { it.copy(version = it.version.copy(subtitles = tracks)) } }
        session.start()
        server.hold = CompletableDeferred()
        session.choose(session.state.value.choice.copy(subtitle = "stream:3"))
        session.choose(session.state.value.choice.copy(subtitle = "stream:2"))
        assertEquals(listOf("stream:3", "stream:2"), server.choices.drop(1).map { it.subtitle })
    }

    private companion object {
        const val ITEM = 5L

        /** A direct-played file. */
        fun direct(start: Double) = PlayPlan(
            audioQuality = AudioQuality.Original,
            context = PlayContext(itemId = ITEM, kind = "movie", libraryId = 1, title = "The Quiet Meridian"),
            encoder = "software",
            mode = Mode.Direct,
            offsetSeconds = 0.0,
            quality = "original",
            sessionId = "s1",
            startSeconds = start,
            url = "/api/sessions/s1/1/stream",
            version = Version(container = "mkv", durationSeconds = 1200.0, fileId = 7, fileName = "a.mkv", size = 1),
            watch = ItemWatch(itemId = ITEM, playCount = 0, positionSeconds = 300.0),
        )
    }

    private data class Report(val session: String, val position: Double, val duration: Double?, val state: PlayerState?)

    private class FakeApi : PlaybackApi {
        var failing = false
        /** The sessions the server no longer has. */
        val gone = mutableSetOf<String>()
        /** Answers wait for this. */
        var hold: CompletableDeferred<Unit>? = null
        var plan: (Double) -> PlayPlan = ::direct
        /** The starts asked for. */
        val plays = mutableListOf<Double?>()
        val replans = mutableListOf<Double?>()
        val asked = mutableListOf<ClientCaps>()
        val choices = mutableListOf<Choice>()
        val stopped = mutableListOf<String>()
        val saved = mutableListOf<PickedTracks>()
        val delays = mutableListOf<SubtitleDelay>()
        /** Delays saved and plans changed, as they came. */
        val order = mutableListOf<String>()
        val reports = mutableListOf<Report>()

        private suspend fun answer(caps: ClientCaps, at: Double?): PlayPlan {
            asked += caps
            hold?.await()
            if (failing) {
                throw IOException("offline")
            }
            // Without a start, the server continues where the viewer left off.
            return plan(at ?: 300.0)
        }

        override suspend fun play(itemId: Long, choice: Choice, caps: ClientCaps, startSeconds: Double?): PlayPlan {
            plays += startSeconds
            choices += choice
            return answer(caps, startSeconds)
        }

        override suspend fun replan(sessionId: String, choice: Choice, caps: ClientCaps, startSeconds: Double?): PlayPlan {
            replans += startSeconds
            order += "replan"
            choices += choice
            if (sessionId in gone) {
                throw ApiException(404, "not found")
            }
            return answer(caps, startSeconds)
        }

        override suspend fun saveTracks(sessionId: String, picked: PickedTracks) {
            if (failing) {
                throw IOException("offline")
            }
            saved += picked
        }

        override suspend fun saveSubtitleDelay(delay: SubtitleDelay) {
            delays += delay
            order += "delay"
        }

        override suspend fun stopStream(sessionId: String) {
            stopped += sessionId
        }

        override suspend fun progress(sessionId: String, position: Double, duration: Double?, state: PlayerState?) {
            reports += Report(sessionId, position, duration, state)
            if (sessionId in gone) {
                throw ApiException(404, "not found")
            }
        }

        override fun url(path: String): HttpUrl = "http://cabinet.test$path".toHttpUrl()
    }

    /** The few parts of ExoPlayer a session uses; the rest does nothing. */
    private class FakePlayer {
        var state = Player.STATE_IDLE
        var position = 0L
        var duration = C.TIME_UNSET
        var isPlaying = false
        var playWhenReady = false
            set(value) {
                val changed = field != value
                field = value
                if (changed) {
                    listeners.toList().forEach {
                        it.onPlayWhenReadyChanged(value, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
                    }
                }
            }
        private val listeners = mutableListOf<Player.Listener>()

        val player = Proxy.newProxyInstance(javaClass.classLoader, arrayOf(ExoPlayer::class.java)) { self, method, args ->
            when (method.name) {
                "addListener" -> listeners.add(args[0] as Player.Listener)
                "removeListener" -> listeners.remove(args[0])
                "getPlaybackState" -> state
                "getCurrentPosition", "getBufferedPosition" -> position
                "getDuration" -> duration
                "isPlaying" -> isPlaying
                "getPlayWhenReady" -> playWhenReady
                "setPlayWhenReady" -> playWhenReady = args[0] as Boolean
                "play" -> playWhenReady = true
                "pause" -> playWhenReady = false
                "seekTo" -> position = args.last() as Long
                "setMediaItem" -> position = args[1] as Long
                "prepare" -> state = Player.STATE_READY
                "stop", "release" -> state = Player.STATE_IDLE
                "hashCode" -> System.identityHashCode(self)
                "equals" -> self === args[0]
                "toString" -> "FakePlayer"
                else -> throw UnsupportedOperationException(method.name)
            }.takeUnless { method.returnType == Void.TYPE }
        } as ExoPlayer

        fun breaks(code: Int) {
            listeners.toList().forEach { it.onPlayerError(PlaybackException(null, null, code)) }
        }
    }
}
