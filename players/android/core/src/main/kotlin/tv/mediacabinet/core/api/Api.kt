package tv.mediacabinet.core.api

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.serializer
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** A request the server turned down, with its `error` message when it gave one. */
class ApiException(val status: Int, message: String) : IOException(message)

/**
 * The JSON settings every call uses: responses may have fields this app doesn't
 * know yet. Requests send every field but nulls: the generated models give required
 * booleans and lists a default, and leaving those out would drop `false` and `[]`.
 */
val ApiJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    encodeDefaults = true
}

/** What a playback session asks the server, apart from `Api` so tests can stand in for it. */
interface PlaybackApi {
    /** Starts a session for an item. Without a start, it continues where the viewer left off. */
    suspend fun play(itemId: Long, choice: Choice, caps: ClientCaps, startSeconds: Double?): PlayPlan

    /** Changes how a session plays: version, quality, audio, or where it starts. */
    suspend fun replan(sessionId: String, choice: Choice, caps: ClientCaps, startSeconds: Double?): PlayPlan

    /** Remembers the audio and subtitles picked, for the title or its library. */
    suspend fun saveTracks(sessionId: String, picked: PickedTracks)

    /** Remembers how much later or earlier a file's subtitles are shown. */
    suspend fun saveSubtitleDelay(delay: SubtitleDelay)

    suspend fun stopStream(sessionId: String)

    suspend fun progress(sessionId: String, position: Double, duration: Double?, state: PlayerState? = null)

    /** A server path such as a plan's `url` or an artwork path, as a full URL. */
    fun url(path: String): HttpUrl
}

/**
 * The calls this app makes, typed with the generated models. Like
 * `players/web/src/api.ts`, it lists only what the app uses; add calls here as
 * screens need them. The bearer token is added by the client (`Http.client`), so
 * images and streams get it too.
 */
class Api(val server: HttpUrl, private val http: OkHttpClient) : PlaybackApi {
    suspend fun serverInfo(): ServerInfo = get(SERVER_INFO)

    /**
     * The server at this address, and the address it really answers at. A proxy
     * may redirect HTTP to HTTPS, and requests that are redirected lose their
     * body, and the token when the address changes, so later ones go there directly.
     */
    suspend fun connect(): Pair<ServerInfo, HttpUrl> {
        var answered = server
        val info = send(
            "GET",
            SERVER_INFO,
            null,
            emptyMap(),
            serializer<Unit>(),
            serializer<ServerInfo>(),
        ) { answered = it }
        val path = answered.encodedPath
        // Anywhere else isn't this server at another address.
        val home = if (path.endsWith(SERVER_INFO)) {
            answered.newBuilder().encodedPath(path.removeSuffix(SERVER_INFO) + "/").query(null).fragment(null).build()
        } else {
            server
        }
        return info to home
    }

    suspend fun signIn(name: String, password: String, deviceName: String): DeviceSession =
        post("/api/auth/device", DeviceCredentials(deviceName = deviceName, name = name, password = password))

    suspend fun guest(deviceName: String): DeviceSession =
        post("/api/auth/device/guest", GuestDevice(deviceName = deviceName))

    suspend fun startPairing(deviceName: String): PairingStarted =
        post("/api/auth/pair", PairingRequest(deviceName = deviceName))

    suspend fun pollPairing(secret: String): PairingStatus =
        post("/api/auth/pair/poll", PairingPoll(secret = secret))

    /** Ends a device session; with `token`, that one, whatever the account holds by now. */
    suspend fun signOut(token: String? = null) {
        val headers = token?.let { mapOf("Authorization" to "Bearer $it") } ?: emptyMap()
        send<Unit, Unit>("POST", "/api/auth/logout", null, headers)
    }

    suspend fun home(): Home = get("/api/home")

    suspend fun libraries(): List<Library> = get("/api/libraries")

    /** A movie library's movies, or every movie the viewer can see. */
    suspend fun movies(library: Long? = null): List<MovieSummary> =
        get("/api/movies" + (library?.let { "?library=$it" } ?: ""))

    /** A TV library's series, or every series the viewer can see. */
    suspend fun shows(library: Long? = null): List<SeriesSummary> =
        get("/api/series" + (library?.let { "?library=$it" } ?: ""))

    /** A folder of a folder library; an empty `path` is its top. */
    suspend fun browse(library: Long, path: String): FolderPage =
        get("/api/libraries/$library/browse?path=${encode(path)}")

    suspend fun movie(id: Long): MovieDetail = get("/api/movies/$id")

    /** Cast, crew, ratings and tagline of a movie, series or episode. */
    suspend fun about(id: Long): About = get("/api/items/$id/about")

    suspend fun search(query: String): SearchResults = get("/api/search?q=${encode(query)}")

    /** Marks a movie, episode or whole series watched or not. */
    suspend fun setPlayed(itemId: Long, played: Boolean): PlayedChanged =
        send("PUT", "/api/items/$itemId/played", SetPlayed(played = played))

    suspend fun series(id: Long): SeriesDetail = get("/api/series/$id")

    /** In the viewer's chosen ordering or playlist for the series. */
    suspend fun episodes(seriesId: Long): EpisodeList = get("/api/series/$seriesId/episodes")

    /** Starts a playback session, ending the one this device had. */
    /** The files an item has, for the player's version choice. */
    suspend fun versions(itemId: Long): List<Version> = get("/api/items/$itemId/versions")

    override suspend fun play(itemId: Long, choice: Choice, caps: ClientCaps, startSeconds: Double?): PlayPlan =
        post("/api/items/$itemId/play", playRequest(choice, caps, startSeconds))

    override suspend fun replan(sessionId: String, choice: Choice, caps: ClientCaps, startSeconds: Double?): PlayPlan =
        send("PUT", "/api/sessions/$sessionId/plan", playRequest(choice, caps, startSeconds))

    private fun playRequest(choice: Choice, caps: ClientCaps, startSeconds: Double?) = PlayRequest(
        audioQuality = choice.audioQuality,
        audioStream = choice.audioStream,
        fileId = choice.fileId,
        maxHeight = choice.maxHeight,
        quality = choice.quality,
        qualityLimit = choice.qualityLimit,
        subtitle = choice.subtitle,
        caps = caps,
        startSeconds = startSeconds,
    )

    override suspend fun saveTracks(sessionId: String, picked: PickedTracks) {
        send<PickedTracks, Unit>("PUT", "/api/sessions/$sessionId/tracks", picked)
    }

    override suspend fun saveSubtitleDelay(delay: SubtitleDelay) {
        send<SubtitleDelay, Unit>("PUT", "/api/me/subtitle-delay", delay)
    }

    /** Ends a playback session. */
    override suspend fun stopStream(sessionId: String) {
        send<Unit, Unit>("DELETE", "/api/sessions/$sessionId", null)
    }

    override suspend fun progress(sessionId: String, position: Double, duration: Double?, state: PlayerState?) {
        send<Progress, Unit>("PUT", "/api/sessions/$sessionId/progress", Progress(positionSeconds = position, durationSeconds = duration, state = state))
    }

    override fun url(path: String): HttpUrl = server.resolve(path) ?: throw IllegalArgumentException("not a URL: $path")

    /** Artwork for an item, picking the first of `wanted` it has. */
    fun artwork(itemId: Long, kinds: List<String>, vararg wanted: String): HttpUrl? =
        wanted.firstOrNull { it in kinds }?.let { url("/api/artwork/$itemId/$it") }

    private suspend inline fun <reified T> get(path: String): T = send<Unit, T>("GET", path, null)

    private suspend inline fun <reified B, reified T> post(path: String, body: B): T = send<B, T>("POST", path, body)

    private suspend inline fun <reified B, reified T> send(
        method: String,
        path: String,
        body: B?,
        headers: Map<String, String> = emptyMap(),
    ): T = send(method, path, body, headers, serializer<B>(), serializer<T>())

    private suspend fun <B, T> send(
        method: String,
        path: String,
        body: B?,
        headers: Map<String, String>,
        bodySerializer: KSerializer<B>,
        resultSerializer: KSerializer<T>,
        answeredAt: (HttpUrl) -> Unit = {},
    ): T {
        val requestBody = body?.let { ApiJson.encodeToString(bodySerializer, it).toRequestBody(JSON) }
            ?: if (method == "GET" || method == "DELETE") {
                null
            } else {
                ByteArray(0).toRequestBody(null)
            }
        val request = Request.Builder().url(url(path)).method(method, requestBody)
            .apply { headers.forEach { (name, value) -> header(name, value) } }
            .build()
        // Callers are on the main thread, and reading the body is blocking network I/O.
        return withContext(Dispatchers.IO) {
            http.newCall(request).await().use { response ->
                answeredAt(response.request.url)
                val text = response.body.string()
                if (!response.isSuccessful) {
                    val message = runCatching { ApiJson.decodeFromString<ErrorBody>(text).error }.getOrNull()
                    throw ApiException(response.code, message ?: "$method $path: ${response.code}")
                }
                if (resultSerializer.descriptor == Unit.serializer().descriptor) {
                    @Suppress("UNCHECKED_CAST")
                    Unit as T
                } else {
                    ApiJson.decodeFromString(resultSerializer, text)
                }
            }
        }
    }

    companion object {
        private val JSON = "application/json".toMediaType()
        private const val SERVER_INFO = "/api/server-info"

        /** A value for a query string, encoded the way OkHttp encodes query parameters. */
        private fun encode(value: String): String =
            "http://x/".toHttpUrl().newBuilder().addQueryParameter("v", value).build().encodedQuery!!.removePrefix("v=")

        /** `tv.local:8420` as `http://tv.local:8420/`, or null if it can't be an address. */
        fun normaliseAddress(typed: String): HttpUrl? {
            val trimmed = typed.trim().trimEnd('/')
            if (trimmed.isEmpty()) {
                return null
            }
            val withScheme = if (Regex("^https?://", RegexOption.IGNORE_CASE).containsMatchIn(trimmed)) {
                trimmed
            } else {
                "http://$trimmed"
            }
            return "$withScheme/".toHttpUrlOrNull()
        }
    }
}

/** Runs a call without blocking, and cancels it with the coroutine. */
suspend fun Call.await(): Response = suspendCancellableCoroutine { continuation ->
    continuation.invokeOnCancellation { cancel() }
    enqueue(
        object : Callback {
            override fun onResponse(call: Call, response: Response) {
                continuation.resume(response)
            }

            override fun onFailure(call: Call, e: IOException) {
                continuation.resumeWithException(e)
            }
        },
    )
}
