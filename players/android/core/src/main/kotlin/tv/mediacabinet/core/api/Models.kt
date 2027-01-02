// Generated from web/src/api/openapi.json by scripts/generate-api-clients.mjs. Do not edit.

package tv.mediacabinet.core.api

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject

/** What a series, episode or movie is beyond its title: people, companies and ratings. */
@Serializable
data class About(
    /** A series' regulars or a movie's cast, in billing order. */
    val cast: List<Credit> = emptyList(),
    /** The age rating, e.g. PG-13 or TV-MA. */
    @SerialName("content_rating") val contentRating: String? = null,
    /** Directors, writers, creators and other key crew; someone with two jobs is listed twice. */
    val crew: List<Credit> = emptyList(),
    /** An episode's guest stars. */
    val guests: List<Credit> = emptyList(),
    val networks: List<String> = emptyList(),
    /** IMDb, Rotten Tomatoes, Metacritic, then TMDB; only those known. */
    val ratings: List<Rating> = emptyList(),
    val studios: List<String> = emptyList(),
    val tagline: String? = null,
)

@Serializable
data class Accept(
    /** Pin the resulting link so rescans never change it. */
    val pin: Boolean? = null,
)

@Serializable
data class AcceptLink(
    /** For an invite: the name for the new account. The suggested one if left out. */
    val name: String? = null,
    val password: String,
    /** For a password link: also sign out the user's TVs and apps. On by default. */
    @SerialName("sign_out_devices") val signOutDevices: Boolean? = null,
    /** What follows `#` in the link. */
    val token: String,
)

/** One tool's report on an item. */
@Serializable
data class Acquisition(
    val detail: JsonObject? = null,
    @SerialName("expires_at") val expiresAt: Long,
    val group: AcquisitionGroup? = null,
    /**
     * The tool's own words, shown in place of the state's name. When it
     * failed, they say why, and only admins get them.
     */
    val message: String? = null,
    val source: String,
    /** The plugin's name, when a plugin reported it. */
    @SerialName("source_name") val sourceName: String? = null,
    /** Past its expiry: the tool stopped reporting. */
    val stale: Boolean = false,
    val state: AcquisitionState,
    @SerialName("updated_at") val updatedAt: Long,
)

/** Items a tool gets together, such as a season in one download. */
@Serializable
data class AcquisitionGroup(
    /** The tool's own, the same in the report on each of the items. */
    val id: String,
    /** Shown for all of them, like "Example Show · Season 2". */
    val title: String,
)

/** How far a tool is with a group. */
@Serializable
data class AcquisitionGroupCounts(
    val complete: Long,
    /** Failed, or went quiet. */
    val failed: Long,
    val id: String,
    val source: String,
    val title: String,
    val total: Long,
)

/** Where a tool is with an item. */
@Serializable
@JvmInline
value class AcquisitionState(val value: String) {
    companion object {
        val Queued = AcquisitionState("queued")
        val Active = AcquisitionState("active")
        val Importing = AcquisitionState("importing")
        val Complete = AcquisitionState("complete")
        val Failed = AcquisitionState("failed")
    }
}

@Serializable
data class AcquisitionUpdate(
    /** JSON detail, e.g. `{"progress": 0.4, "eta_seconds": 540}`. */
    val detail: JsonObject? = null,
    /** Seconds until it counts as stale. Default one hour, at most a week. */
    @SerialName("expires_in_seconds") val expiresInSeconds: Long? = null,
    /** What it's got together with. Like the rest, it has to be in each report. */
    val group: AcquisitionGroup? = null,
    /** The tool's own words, like "Ripping disc 2"; without it the state's name is shown. */
    val message: String? = null,
    val state: AcquisitionState,
)

@Serializable
data class AcquisitionsPage(
    /** The groups `items` are in, counting those on other pages. */
    val groups: List<AcquisitionGroupCounts> = emptyList(),
    val items: List<ItemAcquisition> = emptyList(),
    val total: Long,
)

@Serializable
data class ActivityEntry(
    val actor: UserRef? = null,
    val at: Long,
    val audience: Audience,
    val id: Long,
    val item: ItemRef? = null,
    val kind: String,
    @SerialName("library_id") val libraryId: Long? = null,
    /**
     * Per kind. `items_added`: `items` (episode or movie IDs) and `new_series`.
     * Watching: `position_start`, `position_end`, `duration_seconds`.
     * `config_changed`: `target`, `action`, `id`, `name`, `fields`.
     * Tasks: `task_id`, `task_kind`, `trigger`, `error`, scope IDs.
     */
    val payload: JsonObject,
    val subject: UserRef? = null,
)

@Serializable
data class ActivityPage(
    val entries: List<ActivityEntry> = emptyList(),
    /** Pass as `before` for older entries; none when there are no more. */
    val next: String? = null,
)

@Serializable
data class AddForImport(
    /** Or a series or movie already in the library. */
    @SerialName("item_id") val itemId: Long? = null,
    @SerialName("library_id") val libraryId: Long,
    /** The series' or movie's ID at the metadata provider, to add it. */
    @SerialName("provider_id") val providerId: String? = null,
    /** The video's path below the folder looked at, to read its episodes from. */
    @SerialName("relative_path") val relativePath: String,
)

@Serializable
data class AddItem(
    /**
     * The library to add it to. Defaults to the library of that kind with an
     * import target, else the first one.
     */
    @SerialName("library_id") val libraryId: Long? = null,
    /** For a series, which episodes to monitor, instead of `monitored`. */
    val mode: MonitorMode? = null,
    val monitored: Boolean? = null,
    /** The metadata provider's ID (TMDB). */
    @SerialName("provider_id") val providerId: String,
    /**
     * A quality profile ID, or null for none. Left out, a new title gets the
     * library's default and one already monitored keeps its own.
     */
    @SerialName("quality_profile_id") val qualityProfileId: Long? = null,
)

@Serializable
data class AddPlugin(
    val name: String,
)

@Serializable
data class AddRoot(
    @SerialName("layout_template") val layoutTemplate: String,
    /** New series and movies of the library go here. */
    @SerialName("new_items") val newItems: Boolean? = null,
    /** Absolute path on the server. */
    val path: String,
    /** Media Cabinet never writes here. Always true in a folder library. */
    @SerialName("read_only") val readOnly: Boolean? = null,
)

@Serializable
data class ApiKey(
    @SerialName("created_at") val createdAt: Long,
    val id: Long,
    @SerialName("last_used_at") val lastUsedAt: Long? = null,
    val name: String,
    /** The key's first characters, to recognise it. */
    val prefix: String,
)

@Serializable
data class ApplyOrganize(
    /** Series folders from a preview, renamed after the moves. */
    val folders: List<FolderRename>? = null,
    /** Moves from a preview, as they were given. */
    val moves: List<PlannedMove>? = null,
)

@Serializable
data class Attention(
    /** Items an external tool failed to get, until its report goes stale. */
    val failed: Long,
    /** Items someone reported a problem with, not resolved or dismissed yet. */
    val flagged: Long,
    @SerialName("gap_series") val gapSeries: Long,
    val gaps: Long,
    /** Items an external tool is working on (queued, active or importing). */
    @SerialName("in_progress") val inProgress: Long,
    /** The tools working on them. */
    @SerialName("in_progress_sources") val inProgressSources: List<String> = emptyList(),
    @SerialName("missing_files") val missingFiles: Long,
    @SerialName("offline_roots") val offlineRoots: List<String> = emptyList(),
    /** Titles people asked for, waiting for a decision. */
    val requests: Long,
    val review: Long,
    val wanted: Long,
)

/** Who may see an entry. */
@Serializable
@JvmInline
value class Audience(val value: String) {
    companion object {
        val Everyone = Audience("everyone")
        val Admins = Audience("admins")
        val Subject = Audience("subject")
    }
}

/** How much of an audio track to send. */
@Serializable
@JvmInline
value class AudioQuality(val value: String) {
    companion object {
        val Original = AudioQuality("original")
        val Surround = AudioQuality("surround")
        val Stereo = AudioQuality("stereo")
    }
}

/** A choice for the audio quality menu. */
@Serializable
data class AudioQualityOption(
    /** None for the original. */
    @SerialName("bitrate_kbps") val bitrateKbps: Int? = null,
    /** To send back as `audio_quality`. */
    val id: AudioQuality,
    /** `Original`, `5.1 · 640 kbps`. */
    val label: String,
)

@Serializable
data class AudioTrack(
    val channels: Long? = null,
    val codec: String? = null,
    val index: Long,
    @SerialName("is_default") val isDefault: Boolean = false,
    val language: String? = null,
)

@Serializable
data class AuthSettingsInput(
    /** Let people continue as a guest. Turning it off removes every guest. */
    @SerialName("guest_access") val guestAccess: Boolean? = null,
    /** Show the password form on the login page up front. */
    @SerialName("password_sign_in") val passwordSignIn: Boolean? = null,
)

@Serializable
data class AuthStatus(
    /** Whether people may continue as a guest (`POST /auth/guest`). */
    @SerialName("guest_access") val guestAccess: Boolean = false,
    /** Whether the login page shows the password form up front. */
    @SerialName("password_sign_in") val passwordSignIn: Boolean = false,
    /** Other accounts people can sign in with. */
    val providers: List<ProviderButton> = emptyList(),
    /**
     * What to call this server, as on the login page and in the browser tab.
     * Always sent; optional for servers before 2026.2.
     */
    @SerialName("server_name") val serverName: String? = null,
    /** No account has a password yet: show the setup screen. */
    @SerialName("setup_needed") val setupNeeded: Boolean = false,
    /** The signed-in user, if any. A pending one may only sign out. */
    val user: User? = null,
)

@Serializable
data class CalendarEntry(
    @SerialName("airs_at") val airsAt: Long,
    @SerialName("airs_time_known") val airsTimeKnown: Boolean = false,
    @SerialName("item_id") val itemId: Long,
    /** `episode` or `movie`. */
    val kind: String,
    /** The library of the movie or the episode's series. */
    @SerialName("library_id") val libraryId: Long,
    val monitored: Boolean = false,
    val number: EpisodeNumber? = null,
    val presence: Presence,
    val release: ReleaseState,
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val title: String,
    val wanted: Boolean = false,
)

@Serializable
data class Candidate(
    val confidence: Double,
    /** The provider's overview, to tell same-named candidates apart. */
    val description: String? = null,
    val id: Long,
    /** File candidates: the item. */
    @SerialName("item_id") val itemId: Long? = null,
    /** Folder candidates: the provider and its ID. */
    val provider: String? = null,
    @SerialName("provider_value") val providerValue: String? = null,
    val reason: String,
    /** `path_id`, `nfo`, `parser`, `search` or `ai`. */
    val source: String,
    /** A title to show: the provider's, or the episode's with its number. */
    val title: String,
    /** The candidate's page at its provider, to check it against. */
    val url: String? = null,
)

/** A chapter of a file, on the player's timeline. */
@Serializable
data class Chapter(
    @SerialName("end_seconds") val endSeconds: Double,
    @SerialName("start_seconds") val startSeconds: Double,
    /** None when the file only numbers it ("Chapter 3", or a time). */
    val title: String? = null,
)

/** What the provider says about the settings, without anyone signing in. */
@Serializable
data class CheckReport(
    /** The issuer as the provider names itself, if it was found. */
    val issuer: String? = null,
    val notes: List<Note> = emptyList(),
    /** The scopes a sign-in would ask for. */
    val scopes: String? = null,
)

@Serializable
data class CheckTemplate(
    /** `tv`, `movies` or `folders`. */
    val kind: String,
    /** Uses this library's files as the examples, when it has any matched. */
    @SerialName("library_id") val libraryId: Long? = null,
    /** Only this root's files; needs `library_id`. */
    @SerialName("root_id") val rootId: Long? = null,
    val template: String,
)

/** The parts of a request that shape the decision. */
@Serializable
data class Choice(
    /**
     * One of `PlayPlan.audio_qualities`; none for what suits the video's
     * quality. One the track doesn't have counts as `original`.
     */
    @SerialName("audio_quality") val audioQuality: AudioQuality? = null,
    /**
     * An audio stream index; defaults to the language the user last picked
     * (`docs/playback-preferences.md`), then to the file's default.
     */
    @SerialName("audio_stream") val audioStream: Long? = null,
    /** Which file; defaults to the best present one. */
    @SerialName("file_id") val fileId: Long? = null,
    /** Older clients' quality choice, e.g. 720: the best preset at or under it. */
    @SerialName("max_height") val maxHeight: Long? = null,
    /**
     * A quality preset's id (see `PlayPlan.qualities`), or `original`. Wins
     * over `max_height`.
     */
    val quality: String? = null,
    /**
     * The quality last picked on this device, as in `quality`: the most to
     * send when this request picks none. The server may still send less when it
     * can't keep up. One it doesn't know is ignored.
     */
    @SerialName("quality_limit") val qualityLimit: String? = null,
    /**
     * `stream:<index>`, `sidecar:<id>` or `off`; defaults to what the user last
     * picked, then to none.
     */
    val subtitle: String? = null,
)

@Serializable
data class Cleared(
    val removed: Long,
)

/**
 * What the client says it can play. Codec names are ffprobe's (`h264`, `hevc`,
 * `av1`, `vp9`, `aac`, `mp3`, `opus`, `flac`, `ac3`, `eac3`, `dts`, `truehd`);
 * containers are `mp4`, `webm`, `mkv`.
 */
@Serializable
data class ClientCaps(
    @SerialName("audio_codecs") val audioCodecs: List<String>? = null,
    val containers: List<String>? = null,
    /**
     * HDR (PQ/HLG) plays correctly: the screen shows it, or the client
     * converts it to SDR itself. Otherwise the server tone-maps it. Ignored
     * when `hdr_formats` lists any.
     */
    val hdr: Boolean? = null,
    /**
     * HDR formats that play correctly: `hdr10`, `hlg`, `dolby_vision`. Shown as
     * HDR, or converted to SDR by the client itself; a client that converts
     * one badly shouldn't list it. Other HDR video is tone-mapped.
     */
    @SerialName("hdr_formats") val hdrFormats: List<String>? = null,
    /**
     * Audio with more channels than this is converted, to stereo when it's
     * under 6. No limit if unset.
     */
    @SerialName("max_audio_channels") val maxAudioChannels: Long? = null,
    /**
     * Video codecs whose open-GOP keyframes this player can start playing
     * at, as after a seek: HEVC CRA frames, and H.264 keyframes that aren't
     * IDR. A repackaged stream of another codec with such keyframes is
     * converted instead.
     */
    @SerialName("open_gop") val openGop: List<String>? = null,
    @SerialName("video_codecs") val videoCodecs: List<String>? = null,
)

@Serializable
data class CloseFlag(
    /** What was done, or why it was dismissed. */
    val note: String? = null,
    /** `resolved` (fixed) or `dismissed` (nothing to fix). */
    val state: FlagState,
)

@Serializable
data class ComingUp(
    val episode: EpisodeRef,
    @SerialName("library_id") val libraryId: Long,
    @SerialName("series_id") val seriesId: Long,
    @SerialName("series_title") val seriesTitle: String,
)

@Serializable
data class ConfirmBody(
    /** The matched account's password. */
    val password: String,
)

/** "Is this you?": an account whose verified email matched a user's. */
@Serializable
data class Confirmation(
    /** The Media Cabinet account with that email. */
    val account: String,
    /** Whether they can prove it with the account's password. */
    @SerialName("has_password") val hasPassword: Boolean = false,
    /** Or by signing in with a provider the account is already linked to. */
    @SerialName("other_providers") val otherProviders: List<ProviderButton> = emptyList(),
    /** The provider they signed in with. */
    val provider: String,
)

/**
 * Something to carry on with: the next episode of a series, or a movie or
 * folder library video that's started.
 */
@Serializable
data class ContinueItem(
    /**
     * Artwork kinds available for `item_id`: `still` for an episode; poster,
     * backdrop and `thumbnail` for a movie or video.
     */
    val artwork: List<String> = emptyList(),
    val episode: EpisodeRef? = null,
    /** What to play: the episode, movie or video. */
    @SerialName("item_id") val itemId: Long,
    @SerialName("last_played_at") val lastPlayedAt: Long,
    @SerialName("library_id") val libraryId: Long,
    @SerialName("position_seconds") val positionSeconds: Double,
    @SerialName("runtime_seconds") val runtimeSeconds: Long? = null,
    /** Null for movies and videos, as `episode` is. */
    @SerialName("series_id") val seriesId: Long? = null,
    /** The series' title, or the movie's or video's own. */
    val title: String,
    /** The ordering or playlist up next follows, when it isn't the series' default. */
    @SerialName("view_name") val viewName: String? = null,
    /** For movies and videos. */
    val year: Long? = null,
)

@Serializable
data class CreateKey(
    /** What it's for, e.g. "Sonarr". */
    val name: String,
)

@Serializable
data class CreateLibrary(
    /** `tv`, `movies` or `folders`. */
    val kind: String,
    val name: String,
)

@Serializable
data class Credentials(
    val name: String,
    val password: String,
)

@Serializable
data class Credit(
    /** Crew only: Directing, Writing... */
    val department: String? = null,
    /** A series' cast: how many episodes they're in. */
    val episodes: Long? = null,
    /** The photo is at `/api/people/{person_id}/photo`. */
    @SerialName("has_photo") val hasPhoto: Boolean = false,
    val name: String,
    @SerialName("person_id") val personId: Long,
    /** The character for cast and guests, the job for crew. */
    val role: String? = null,
)

@Serializable
data class DecideRequest(
    /**
     * Where to add it when approving: a library for its kind, or any folder library,
     * where it isn't monitored. The default library for its kind if left out.
     */
    @SerialName("library_id") val libraryId: Long? = null,
    /**
     * The quality profile to give it when approving, or null for none. Left out, a new
     * title gets the library's default and one already monitored keeps its own.
     */
    @SerialName("quality_profile_id") val qualityProfileId: Long? = null,
    /** Why it's declined. Everyone who sees the request can read it. */
    val reason: String? = null,
    /**
     * `approved` or `declined`; `available` marks one approved for a folder library
     * once it's here.
     */
    val state: RequestState,
)

/** A TV or app signed in to an account. */
@Serializable
data class Device(
    val id: Long,
    /** The address it was last used from. Behind a proxy, as the proxy says. */
    @SerialName("last_address") val lastAddress: String? = null,
    @SerialName("last_seen_at") val lastSeenAt: Long,
    val name: String,
    @SerialName("signed_in_at") val signedInAt: Long,
)

@Serializable
data class DeviceCredentials(
    /** Shown in Account, where it can be signed out. */
    @SerialName("device_name") val deviceName: String,
    val name: String,
    val password: String,
)

@Serializable
data class DeviceSession(
    /** Send as `Authorization: Bearer`. Lasts a year from last use. */
    val token: String,
    val user: User,
)

@Serializable
data class DryRun(
    @SerialName("dry_run") val dryRun: Boolean? = null,
)

@Serializable
data class EditLink(
    /**
     * Which edition of the item the file is, such as "Director's Cut"; null or
     * empty for the only or usual one.
     */
    val edition: String? = null,
)

@Serializable
data class EnvInfo(
    /** The fields set by a variable; the rest have their defaults. */
    val fields: List<String> = emptyList(),
    /** The variables are no longer set. */
    val missing: Boolean = false,
    /** Edited here instead; the variables are ignored. */
    val overridden: Boolean = false,
    /**
     * e.g. `CABINET_OIDC_AUTHENTIK_`; a field's variable is this plus its
     * name in upper case.
     */
    val prefix: String,
)

@Serializable
data class Episode(
    /** Unix seconds, UTC. */
    @SerialName("airs_at") val airsAt: Long? = null,
    /** False when the provider only gave a date: show the date without a time. */
    @SerialName("airs_time_known") val airsTimeKnown: Boolean = false,
    /**
     * Artwork kinds available from `/api/artwork/{item_id}/{kind}`: `still`, the
     * episode's picture. The server chooses it: the provider's if there is one,
     * otherwise a frame from the video.
     */
    val artwork: List<String> = emptyList(),
    @SerialName("item_id") val itemId: Long,
    val number: EpisodeNumber? = null,
    @SerialName("runtime_seconds") val runtimeSeconds: Long? = null,
    val title: String,
    /** What external tools report about getting it, newest first. */
    val acquisitions: List<Acquisition> = emptyList(),
    val files: List<LinkedFile> = emptyList(),
    @SerialName("is_filler") val isFiller: Boolean = false,
    @SerialName("is_gap") val isGap: Boolean = false,
    val monitored: Boolean = false,
    val overview: String? = null,
    val presence: Presence,
    /** Someone reported a problem with it, and it isn't resolved yet. */
    val problem: Problem? = null,
    val release: ReleaseState,
    val wanted: Boolean = false,
    /** Why it's wanted: `absent`, `offline` or `upgrade` (below the quality cutoff). */
    @SerialName("wanted_reason") val wantedReason: String? = null,
    val watch: WatchState? = null,
)

@Serializable
data class EpisodeHit(
    /** Unix seconds, UTC. */
    @SerialName("airs_at") val airsAt: Long? = null,
    /** False when the provider only gave a date: show the date without a time. */
    @SerialName("airs_time_known") val airsTimeKnown: Boolean = false,
    /**
     * Artwork kinds available from `/api/artwork/{item_id}/{kind}`: `still`, the
     * episode's picture. The server chooses it: the provider's if there is one,
     * otherwise a frame from the video.
     */
    val artwork: List<String> = emptyList(),
    @SerialName("item_id") val itemId: Long,
    val number: EpisodeNumber? = null,
    @SerialName("runtime_seconds") val runtimeSeconds: Long? = null,
    val title: String,
    @SerialName("library_id") val libraryId: Long,
    @SerialName("series_id") val seriesId: Long,
    @SerialName("series_title") val seriesTitle: String,
)

@Serializable
data class EpisodeList(
    /** Over this view's entries. */
    val counts: StateCounts,
    val entries: List<Episode> = emptyList(),
    val gaps: Long,
    /** Index into `entries`. */
    @SerialName("up_next") val upNext: Long? = null,
    val view: String? = null,
)

/** An episode's number in one ordering or playlist. Formatting is up to the client. */
@Serializable
data class EpisodeNumber(
    val number: Long? = null,
    val season: Long? = null,
    val style: NumberStyle,
)

@Serializable
data class EpisodeRef(
    /** Unix seconds, UTC. */
    @SerialName("airs_at") val airsAt: Long? = null,
    /** False when the provider only gave a date: show the date without a time. */
    @SerialName("airs_time_known") val airsTimeKnown: Boolean = false,
    /**
     * Artwork kinds available from `/api/artwork/{item_id}/{kind}`: `still`, the
     * episode's picture. The server chooses it: the provider's if there is one,
     * otherwise a frame from the video.
     */
    val artwork: List<String> = emptyList(),
    @SerialName("item_id") val itemId: Long,
    val number: EpisodeNumber? = null,
    @SerialName("runtime_seconds") val runtimeSeconds: Long? = null,
    val title: String,
)

/** Error body for every non-2xx response. */
@Serializable
data class ErrorBody(
    val error: String,
)

@Serializable
data class EventRecord(
    @SerialName("created_at") val createdAt: Long,
    /** Increasing, never reused: a consumer's cursor. */
    val id: Long,
    val payload: JsonObject,
    val type: String,
)

@Serializable
data class EventsPage(
    /** Pass as `after` next time. */
    val cursor: Long,
    val events: List<EventRecord> = emptyList(),
)

@Serializable
data class ExternalId(
    @SerialName("is_primary") val isPrimary: Boolean = false,
    val provider: String,
    val value: String,
)

@Serializable
@JvmInline
value class Extra(val value: String) {
    companion object {
        val Sample = Extra("sample")
        val Trailer = Extra("trailer")
        val Featurette = Extra("featurette")
        val BehindTheScenes = Extra("behind_the_scenes")
        val DeletedScene = Extra("deleted_scene")
        val Interview = Extra("interview")
        val Short = Extra("short")
        val Other = Extra("other")
    }
}

/** A series' folder that couldn't be renamed. */
@Serializable
data class FailedFolder(
    val error: String,
    val from: String,
    @SerialName("root_id") val rootId: Long,
)

@Serializable
data class FailedMove(
    val error: String,
    @SerialName("file_id") val fileId: Long,
)

@Serializable
@JvmInline
value class FeedbackAuthor(val value: String) {
    companion object {
        val User = FeedbackAuthor("user")
        val Developer = FeedbackAuthor("developer")
        val Status = FeedbackAuthor("status")
    }
}

@Serializable
data class FeedbackConversation(
    /** Oldest first. */
    val messages: List<FeedbackMessage> = emptyList(),
    val thread: FeedbackThread,
)

@Serializable
@JvmInline
value class FeedbackKind(val value: String) {
    companion object {
        val Bug = FeedbackKind("bug")
        val Idea = FeedbackKind("idea")
        val Other = FeedbackKind("other")
    }
}

@Serializable
data class FeedbackMessage(
    val author: FeedbackAuthor,
    @SerialName("created_at") val createdAt: Long,
    val id: Long,
    /** It has reached the developers. */
    val sent: Boolean = false,
    /** For a change of status: what it became. */
    val state: FeedbackState? = null,
    /** Plain text; empty for a change of status. */
    val text: String,
    val version: String? = null,
)

@Serializable
data class FeedbackReply(
    /** Up to 5,000 characters. */
    val message: String,
)

/** Where the developers are with it. */
@Serializable
@JvmInline
value class FeedbackState(val value: String) {
    companion object {
        val Open = FeedbackState("open")
        val Planned = FeedbackState("planned")
        val InProgress = FeedbackState("in_progress")
        val Done = FeedbackState("done")
        val Closed = FeedbackState("closed")
    }
}

@Serializable
data class FeedbackThread(
    @SerialName("created_at") val createdAt: Long,
    /** The developers have deleted it, so it takes no more replies. */
    val gone: Boolean = false,
    val id: Long,
    val kind: FeedbackKind,
    /**
     * Everything in it has reached the developers. Until then the server
     * keeps trying.
     */
    val sent: Boolean = false,
    val state: FeedbackState,
    /** The first line of the message, shortened. */
    val title: String,
    /** There's a reply or a change of status the user hasn't seen. */
    val unread: Boolean = false,
    /** When something was last said or changed. */
    @SerialName("updated_at") val updatedAt: Long,
    /** The release it's in, when it's done and that's known. */
    val version: String? = null,
)

/**
 * `fetcher.cancel`, from the server: stop getting this item, or all that's left
 * of this group.
 */
@Serializable
data class FetcherCancel(
    /** The `id` the plugin gave the group in its reports. */
    val group: String? = null,
    @SerialName("item_id") val itemId: Long? = null,
)

@Serializable
data class FetcherCapability(
    /** Answers `fetcher.cancel`. */
    val cancel: Boolean? = null,
    /**
     * Handles results that cover several episodes: answers
     * `fetcher.search_series`, and takes `episodes` in `fetcher.pick`.
     */
    val packs: Boolean? = null,
    /** Answers `fetcher.retry`. */
    val retry: Boolean? = null,
    /** Answers `fetcher.search` and `fetcher.pick`. */
    val search: Boolean? = null,
)

/** The episodes a result has, as its source says it. Any of these together. */
@Serializable
data class FetcherCovers(
    /** Single episodes, by item ID. The web UI gets every episode covered here. */
    val episodes: List<Long>? = null,
    /** Whole seasons, by number in the default ordering. */
    val seasons: List<Long>? = null,
    /** The whole series, without specials. */
    val series: Boolean? = null,
)

@Serializable
data class FetcherGroup(
    /** The group's `id`, from the plugin's reports. */
    val group: String,
)

/** `fetcher.pick`, from the server: get this one. Answered once it's accepted. */
@Serializable
data class FetcherPick(
    /** The episodes to get from a pack, and no others. */
    val episodes: List<PickedEpisode>? = null,
    /** What was searched for; none after `fetcher.search_series`. */
    val item: PluginItem? = null,
    /**
     * Without `episodes`, when `item` has a file: whether to replace it, or
     * keep both. Left out when it has none.
     */
    val replace: Boolean? = null,
    @SerialName("result_id") val resultId: String,
    /** With `episodes`: the series they're in. */
    @SerialName("series_id") val seriesId: Long? = null,
)

/** Something a fetcher can get. */
@Serializable
data class FetcherResult(
    /**
     * Languages of its audio, as ISO 639 codes like `en` or `eng`. Left out when
     * not known.
     */
    @SerialName("audio_languages") val audioLanguages: List<String>? = null,
    /** The episodes it has. Left out for only the one searched for. */
    val covers: FetcherCovers? = null,
    /** Lines of video, like 1080. */
    val height: Long? = null,
    /** Means something only to the plugin; sent back with `fetcher.pick`. */
    val id: String,
    /** Anything else worth knowing, as text. */
    val note: String? = null,
    /** Bytes. */
    val size: Long? = null,
    /** Languages of the subtitles it comes with, likewise. */
    @SerialName("subtitle_languages") val subtitleLanguages: List<String>? = null,
    val title: String,
    /** Its own page, for a closer look: `http` or `https`. */
    val url: String? = null,
)

/**
 * `fetcher.retry`, from the server: try again to get this item, or all that
 * failed of this group.
 */
@Serializable
data class FetcherRetry(
    /** The `id` the plugin gave the group in its reports. */
    val group: String? = null,
    @SerialName("item_id") val itemId: Long? = null,
)

/** `fetcher.search`, from the server: what can you get for this? */
@Serializable
data class FetcherSearch(
    val item: PluginItem,
    /** The episode's series, for plugins with `packs`. */
    val series: PluginSeries? = null,
)

/**
 * `fetcher.search_series`, from the server: what can you get for these
 * episodes? Answered like `fetcher.search`, with `covers` on each result.
 */
@Serializable
data class FetcherSearchSeries(
    /** The episodes asked for, by item ID. */
    val find: List<Long> = emptyList(),
    val series: PluginSeries,
)

@Serializable
data class FileCounts(
    val ignored: Long,
    val missing: Long,
    val present: Long,
)

@Serializable
data class FileReview(
    val candidates: List<Candidate> = emptyList(),
    @SerialName("duration_seconds") val durationSeconds: Double? = null,
    @SerialName("file_id") val fileId: Long,
    /** What the folder name says, for searching. */
    @SerialName("folder_hints") val folderHints: Hints? = null,
    /**
     * The series or movie folder the template puts it in; for a loose movie, the
     * file itself. None for a TV file outside any series folder.
     */
    @SerialName("item_folder") val itemFolder: String? = null,
    /** `tv` or `movies`. */
    val kind: String,
    /** The series or movie its folder belongs to, if known. */
    @SerialName("parent_id") val parentId: Long? = null,
    @SerialName("parent_title") val parentTitle: String? = null,
    val parsed: Parsed,
    @SerialName("path_pieces") val pathPieces: List<PathPiece> = emptyList(),
    @SerialName("relative_path") val relativePath: String,
    @SerialName("root_id") val rootId: Long,
    @SerialName("root_path") val rootPath: String,
)

@Serializable
data class FixFolderIds(
    /** Ignored: read-only roots are never renamed. Kept so older clients still parse. */
    val force: Boolean? = null,
    @SerialName("root_id") val rootId: Long,
)

/** What's wrong, as the reporter sees it. */
@Serializable
@JvmInline
value class FlagReason(val value: String) {
    companion object {
        val WontPlay = FlagReason("wont_play")
        val WrongMatch = FlagReason("wrong_match")
        val AudioSubs = FlagReason("audio_subs")
        val WrongDetails = FlagReason("wrong_details")
        val Other = FlagReason("other")
    }
}

/** One person's report, as admins see it. */
@Serializable
data class FlagReport(
    /** The device or browser it came from. */
    val app: String,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("file_id") val fileId: Long? = null,
    /** The file's full path on the server. */
    @SerialName("file_path") val filePath: String? = null,
    val id: Long,
    val note: String? = null,
    @SerialName("position_seconds") val positionSeconds: Double? = null,
    val reason: FlagReason,
    /** The reporter's name; null once their account is gone. */
    val user: String? = null,
)

@Serializable
@JvmInline
value class FlagState(val value: String) {
    companion object {
        val Open = FlagState("open")
        val Resolved = FlagState("resolved")
        val Dismissed = FlagState("dismissed")
    }
}

/** An item's flag and every report on it, for Manage. */
@Serializable
data class FlaggedItem(
    @SerialName("close_note") val closeNote: String? = null,
    @SerialName("closed_at") val closedAt: Long? = null,
    /** Who resolved or dismissed it. */
    @SerialName("closed_by") val closedBy: String? = null,
    @SerialName("created_at") val createdAt: Long,
    val id: Long,
    @SerialName("item_id") val itemId: Long,
    /** `episode` or `movie`. */
    val kind: String,
    @SerialName("library_id") val libraryId: Long,
    @SerialName("library_name") val libraryName: String,
    /** Number in the series' default ordering. */
    val number: EpisodeNumber? = null,
    /** Newest first. */
    val reports: List<FlagReport> = emptyList(),
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val state: FlagState,
    val title: String,
    val year: Long? = null,
)

@Serializable
data class FolderEntry(
    /** Videos in it and below it whose file has gone missing. */
    val missing: Long,
    val name: String,
    /** Relative to the library's roots; pass it to browse this folder. */
    val path: String,
    /** Videos present in it and everything below it. */
    val videos: Long,
    /** Of those, the ones the viewer has watched. */
    val watched: Long,
)

@Serializable
data class FolderListing(
    /** The path from the top, each part with its full path. */
    val crumbs: List<PathCrumb> = emptyList(),
    /** Folders, then videos when asked for, by name. Hidden ones are left out. */
    val entries: List<PathEntry> = emptyList(),
    val parent: String? = null,
    /** Absolute, with links resolved. */
    val path: String,
    /** More entries than are listed. */
    val truncated: Boolean = false,
    /** The library folder or inbox the folder is, or is inside. */
    val within: PathMark? = null,
)

@Serializable
data class FolderPage(
    val folders: List<FolderEntry> = emptyList(),
    @SerialName("library_id") val libraryId: Long,
    /** This folder, relative to the library's roots. Empty at the top. */
    val path: String,
    val videos: List<FolderVideo> = emptyList(),
)

@Serializable
data class FolderProposal(
    /** The first few titles, without provider IDs, e.g. "Night Harbor (2019)". */
    val examples: List<String> = emptyList(),
    val files: Long,
    /** Files the template groups into an item folder. */
    val grouped: Long,
    /** Why this template, in a sentence. */
    val reason: String,
    /** Seasons across the series, by folder or file name. Specials don't count. */
    val seasons: Long,
    val template: String,
    /**
     * Series or movies it finds: one per item folder, and one per loose movie file,
     * which is matched by its own name. Extras such as samples don't count.
     */
    val titles: Long,
    /** The folder, resolved. */
    val path: String,
    val pieces: List<TemplatePiece> = emptyList(),
)

/** A series' folder renamed as a whole; paths are relative to the root. */
@Serializable
data class FolderRename(
    val from: String,
    @SerialName("root_id") val rootId: Long,
    val to: String,
)

@Serializable
data class FolderReview(
    val candidates: List<Candidate> = emptyList(),
    val files: Long,
    @SerialName("folder_path") val folderPath: String,
    val hints: Hints,
    /** `tv` or `movies`. */
    val kind: String,
    @SerialName("path_pieces") val pathPieces: List<PathPiece> = emptyList(),
    @SerialName("root_id") val rootId: Long,
    @SerialName("root_path") val rootPath: String,
)

@Serializable
data class FolderVideo(
    /** When its first file arrived, Unix seconds; none without files. */
    @SerialName("added_at") val addedAt: Long? = null,
    /**
     * Artwork kinds available from `/api/artwork/{id}/{kind}`: poster, backdrop,
     * and `thumbnail`, a frame from the video.
     */
    val artwork: List<String> = emptyList(),
    val genres: List<String> = emptyList(),
    val id: Long,
    @SerialName("library_id") val libraryId: Long,
    val monitored: Boolean = false,
    val presence: Presence,
    val release: ReleaseState,
    /** ReleaseState date, Unix seconds. */
    @SerialName("released_at") val releasedAt: Long? = null,
    @SerialName("runtime_seconds") val runtimeSeconds: Long? = null,
    val title: String,
    /** Present files: versions and editions. */
    val versions: Long,
    val wanted: Boolean = false,
    val watch: WatchState? = null,
    val year: Long? = null,
    @SerialName("file_name") val fileName: String,
)

/** A series' episode, for choosing what to get from a pack. */
@Serializable
data class FoundEpisode(
    @SerialName("best_height") val bestHeight: Long? = null,
    /** False when it's missing. One whose disk is away has a file. */
    @SerialName("has_file") val hasFile: Boolean = false,
    /** A tool is getting it already. */
    @SerialName("in_progress") val inProgress: Boolean = false,
    @SerialName("item_id") val itemId: Long,
    val number: EpisodeNumber? = null,
)

/** What a plugin found, for the web UI. */
@Serializable
data class FoundResults(
    /** The episodes `covers` names, in order. */
    val episodes: List<FoundEpisode> = emptyList(),
    /** `covers` has every episode of a pack, seasons included. */
    val results: List<FetcherResult> = emptyList(),
)

/** A series with episodes missing before ones it has. */
@Serializable
data class GapSeries(
    /** The missing episodes, in the default ordering. */
    val episodes: List<EpisodeRef> = emptyList(),
    @SerialName("library_id") val libraryId: Long,
    @SerialName("series_id") val seriesId: Long,
    val title: String,
    val year: Long? = null,
)

/** Where to send the browser next. */
@Serializable
data class GoTo(
    val url: String,
)

@Serializable
data class GuessedEpisode(
    val id: Long,
    /** `S01E02`, or `E12` without a season. */
    val label: String,
    val title: String,
)

@Serializable
data class GuestDevice(
    /** Shown in Account, where it can be signed out. */
    @SerialName("device_name") val deviceName: String,
)

@Serializable
data class Health(
    val status: String,
    val version: String,
)

@Serializable
data class Hints(
    val genre: String? = null,
    /** (provider, id) pairs found in the path. */
    val ids: List<List<String>> = emptyList(),
    val season: Long? = null,
    /** The item's name from its folder, without year or IDs. */
    val title: String,
    val year: Long? = null,
)

@Serializable
data class Home(
    val attention: Attention,
    @SerialName("coming_up") val comingUp: List<ComingUp> = emptyList(),
    /** The first of `keep_watching`. */
    val hero: ContinueItem? = null,
    /**
     * The next episode of each series in progress, and started movies and
     * videos, most recently watched first.
     */
    @SerialName("keep_watching") val keepWatching: List<ContinueItem> = emptyList(),
    /** Every library, in the sidebar's order, with what's in it. */
    val libraries: List<HomeLibrary> = emptyList(),
    /** Episodes that aired in the last two days, oldest first. */
    @SerialName("recently_aired") val recentlyAired: List<ComingUp> = emptyList(),
)

/** A library and everything in it, for its section of the home screen. */
@Serializable
data class HomeLibrary(
    val id: Long,
    /** `tv`, `movies` or `folders`. */
    val kind: String,
    /** Movie and folder libraries: their movies or videos, in the same order. */
    val movies: List<MovieSummary> = emptyList(),
    val name: String,
    /**
     * TV libraries: their series, those that got something new first
     * (`added_at`). The ones without files are last.
     */
    val series: List<SeriesSummary> = emptyList(),
)

@Serializable
data class IdentifyFolder(
    @SerialName("folder_path") val folderPath: String,
    /** The provider's ID for the series or movie. */
    @SerialName("provider_id") val providerId: String,
    @SerialName("root_id") val rootId: Long,
)

@Serializable
data class IdentifyImport(
    @SerialName("library_id") val libraryId: Long,
    /**
     * The video's path below the folder looked at: its name, and its folder's
     * if it has one, are what it's searched by.
     */
    @SerialName("relative_path") val relativePath: String,
)

@Serializable
data class IgnoreFolder(
    @SerialName("folder_path") val folderPath: String,
    @SerialName("root_id") val rootId: Long,
)

@Serializable
data class IgnoredFolder(
    /** Files in it, all ignored. */
    val files: Long,
    @SerialName("folder_path") val folderPath: String,
    val id: Long,
    @SerialName("ignored_at") val ignoredAt: Long,
    @SerialName("root_id") val rootId: Long,
    @SerialName("root_path") val rootPath: String,
)

@Serializable
data class ImportCandidate(
    /**
     * A sample, trailer or other extra, by its name or folder. The library
     * doesn't keep extras, so these aren't imported unless a person says
     * they're the episode or movie.
     */
    val extra: Extra? = null,
    val guess: ImportGuess? = null,
    /** What the path says about its title, for searching. */
    val hints: Hints,
    val mtime: Long,
    /** For a movie split over files: which part its name says (`CD1`, `part2`). */
    val part: Long? = null,
    /** Absolute. */
    val path: String,
    /** Relative to the folder looked at. */
    @SerialName("relative_path") val relativePath: String,
    /**
     * On the same filesystem as a writable folder of the library, so a hard
     * link can work.
     */
    @SerialName("same_disk") val sameDisk: Boolean = false,
    val size: Long,
    /** Why it doesn't look finished yet. */
    val waiting: String? = null,
)

@Serializable
data class ImportFile(
    @SerialName("dry_run") val dryRun: Boolean? = null,
    /** The episodes of one series, or a movie. */
    val items: List<Long> = emptyList(),
    /** `copy`, `hardlink` or `move`. */
    val mode: TransferMode,
    /** `layout` (default) renames by the folder's layout; `keep` keeps the name. */
    val naming: Naming? = null,
    /**
     * For a movie split over files: which part it is, 0 for none. Left out,
     * it's read from the name (`CD1`, `part2`).
     */
    val part: Long? = null,
    /** Absolute path of the video on the server. */
    val path: String,
    /**
     * Remove the items' existing files. Off by default: they're kept as other
     * versions, and the new one plays first.
     */
    val replace: Boolean? = null,
    /**
     * The subtitles to bring, each named for the video by its language. Left
     * out, those named after the video come as they are.
     */
    val subtitles: List<SubtitleChoice>? = null,
)

/** The files of one series or movie, or those whose title isn't known. */
@Serializable
data class ImportGroup(
    /** For an unsure or unknown group: the provider's closest results, best first. */
    val candidates: List<TitleCandidate> = emptyList(),
    /**
     * A series' episodes, to choose from: the library's (with their items) or
     * the provider's for a new series. Empty for a movie.
     */
    val episodes: List<PlannedEpisode> = emptyList(),
    /** Absolute path of the folder its files go to; none while the title isn't known. */
    val folder: String? = null,
    @SerialName("folder_exists") val folderExists: Boolean = false,
    /** In the library: the series or movie. */
    @SerialName("item_id") val itemId: Long? = null,
    /** `series` or `movie`. */
    val kind: String,
    /** Why the title isn't known, for an unsure or unknown group. */
    val note: String? = null,
    /** New: its ID at the metadata provider. */
    @SerialName("provider_id") val providerId: String? = null,
    val rows: List<ImportRow> = emptyList(),
    /**
     * `library` (in the library), `new` (the metadata provider is sure of it;
     * added when the import runs), `unsure` (the provider has candidates but
     * isn't sure), `unknown` (nothing found).
     */
    val status: String,
    /** The title, or for an unknown group what the file names say. */
    val title: String,
    val year: Long? = null,
)

/** Which series episode(s) or movie a file probably is. */
@Serializable
data class ImportGuess(
    /** 0–1. */
    val confidence: Double,
    /** For a series: the episodes, if the name says which; empty otherwise. */
    val episodes: List<GuessedEpisode> = emptyList(),
    /**
     * The movie, or one of the episodes, already has a file: importing adds
     * another version, or replaces it.
     */
    @SerialName("has_file") val hasFile: Boolean = false,
    /** The series or movie. */
    @SerialName("item_id") val itemId: Long,
    /** `series` or `movie`. */
    val kind: String,
    val title: String,
    val year: Long? = null,
)

/** Why a file can't simply be imported. */
@Serializable
data class ImportIssue(
    /**
     * `waiting` (doesn't look finished), `unknown` (no title), `unsure` (the
     * title isn't certain), `no_episode`, `duplicate` (another file is the
     * same episode), `has_file` (the episode or movie has a file already).
     */
    val code: String,
    val message: String,
)

@Serializable
data class ImportListing(
    val files: List<ImportCandidate> = emptyList(),
    /**
     * The files by series or movie, with where each goes and what needs a
     * look (`import_plan::plan`).
     */
    val groups: List<ImportGroup> = emptyList(),
    /** The languages a subtitle can be given. */
    val languages: List<SubtitleLanguage> = emptyList(),
    val path: String,
    /** Subtitle files, each with the video it belongs to. */
    val subtitles: List<ImportSubtitle> = emptyList(),
    /** More videos than are listed. */
    val truncated: Boolean = false,
    /** Files skipped because their name says they're still being written. */
    val unfinished: Long,
)

@Serializable
data class ImportReport(
    /** True when the series or movie was new. */
    val created: Boolean = false,
    @SerialName("episodes_added") val episodesAdded: Long,
    /** Dropped by the provider but kept: they have files or watch history. */
    @SerialName("episodes_flagged") val episodesFlagged: Long,
    @SerialName("episodes_removed") val episodesRemoved: Long,
    @SerialName("episodes_updated") val episodesUpdated: Long,
    @SerialName("item_id") val itemId: Long,
)

@Serializable
data class ImportRequest(
    /** Report where it would go without touching anything. */
    @SerialName("dry_run") val dryRun: Boolean? = null,
    /**
     * Episodes of that series, e.g. `["S01E02", "S01E03"]` for a double episode.
     * Without them, a series' episodes are read from the file name.
     */
    val episodes: List<String>? = null,
    /** The episode, movie or series: `item:<id>` or `<provider>:<id>`. */
    val item: String,
    /** `hardlink` (default), `copy` or `move`. */
    val mode: TransferMode? = null,
    /** `layout` (default) renames the file by the root's layout; `keep` keeps its name. */
    val naming: Naming? = null,
    /** Ordering the episode numbers are in; default the series' default. */
    val ordering: String? = null,
    /** Absolute path of the file on the server. */
    val path: String,
    /**
     * Remove the items' existing files. Off by default: they're kept as other
     * versions, and the new one plays first.
     */
    val replace: Boolean? = null,
)

@Serializable
data class ImportResult(
    /**
     * Files the items already have, kept next to this one: all of them unless
     * `replace` was asked, and otherwise those that also hold other episodes
     * not replaced yet, other parts of the movie, and files on read-only
     * folders.
     */
    val existing: List<String> = emptyList(),
    @SerialName("file_id") val fileId: Long,
    val items: List<Long> = emptyList(),
    val note: String,
    val path: String,
    /** Files of the same items removed because `replace` was asked. */
    val replaced: List<String> = emptyList(),
    @SerialName("root_id") val rootId: Long,
    val sidecars: List<String> = emptyList(),
    /**
     * What was done to the file, or would be in a dry run: a hard link that
     * can't be made (another filesystem) is a copy.
     */
    val transfer: TransferMode,
)

@Serializable
data class ImportRow(
    /** For a series: the episodes it is; empty when the name doesn't say. */
    val episodes: List<PlannedEpisode> = emptyList(),
    /** The file: its index in the listing's `files`. */
    val file: Long,
    /** None when it's ready to import. */
    val issue: ImportIssue? = null,
)

/** A subtitle file found with the videos. */
@Serializable
data class ImportSubtitle(
    val forced: Boolean = false,
    @SerialName("hearing_impaired") val hearingImpaired: Boolean = false,
    /** ISO 639-2/B, as the name says. */
    val language: String? = null,
    /** Absolute. */
    val path: String,
    /** Relative to the folder looked at. */
    @SerialName("relative_path") val relativePath: String,
    val size: Long,
    /**
     * The video it belongs to, by its name or its `Subs` folder: an index in
     * `files`. None when nothing says.
     */
    val video: Long? = null,
)

@Serializable
data class ImportWaiting(
    /** The episodes of one series (several for a multi-episode file), or a movie. */
    val items: List<Long> = emptyList(),
    /** Remove the items' existing files. Off by default: the file is another version. */
    val replace: Boolean? = null,
)

@Serializable
data class Inbox(
    /** Videos it couldn't import alone, waiting in the review queue. */
    val attention: List<InboxFile> = emptyList(),
    /** Whether the folder can be reached now. */
    val online: Boolean = false,
    val path: String? = null,
    /** The last files it imported, newest first. */
    val recent: List<InboxImport> = emptyList(),
)

@Serializable
data class InboxCheckStarted(
    /** False when a check was already running; one more runs after it. */
    val started: Boolean = false,
)

@Serializable
data class InboxFile(
    val path: String,
    val reason: String,
    /** Relative to the inbox. */
    @SerialName("relative_path") val relativePath: String,
    @SerialName("seen_at") val seenAt: Long,
)

/** A file the inbox imported, and what it did. */
@Serializable
data class InboxImport(
    /** Absolute path in the library. */
    val destination: String? = null,
    /** Relative to the inbox. */
    @SerialName("relative_path") val relativePath: String,
    @SerialName("seen_at") val seenAt: Long,
    /** `hardlink`, `copy` or `move`. */
    val transfer: TransferMode? = null,
)

/** A file in an inbox that waits for a person. */
@Serializable
data class InboxReview(
    /** The metadata provider's closest results, when nothing in the library matched. */
    val candidates: List<Candidate> = emptyList(),
    /** Its episodes, if known. */
    val episodes: List<GuessedEpisode> = emptyList(),
    /** What the path says, for searching. */
    val hints: Hints,
    /** The inbox file's ID, for deciding. */
    val id: Long,
    @SerialName("inbox_path") val inboxPath: String,
    /** `unknown`, `unsure`, `episode`, `has_file`, `unreadable`, `short` or `failed`. */
    val issue: String,
    /** The series or movie it's thought to be. */
    @SerialName("item_id") val itemId: Long? = null,
    @SerialName("item_title") val itemTitle: String? = null,
    @SerialName("item_year") val itemYear: Long? = null,
    /** `tv` or `movies`. */
    val kind: String,
    @SerialName("library_id") val libraryId: Long,
    @SerialName("library_name") val libraryName: String,
    val reason: String,
    /** Relative to the inbox. */
    @SerialName("relative_path") val relativePath: String,
    @SerialName("seen_at") val seenAt: Long,
    val size: Long,
    /** How importing it hands it over: the library's inbox setting. */
    val transfer: TransferMode,
)

/** How this server was installed, for the instructions to show. */
@Serializable
@JvmInline
value class Install(val value: String) {
    companion object {
        val Docker = Install("docker")
        val Archive = Install("archive")
    }
}

/** An invite nobody has used yet. It may have expired. */
@Serializable
data class Invite(
    @SerialName("created_at") val createdAt: Long,
    /** The admin who made it, unless it was an API key or they're gone. */
    @SerialName("created_by") val createdBy: String? = null,
    @SerialName("expires_at") val expiresAt: Long,
    val id: Long,
    /** Suggested to whoever uses it; they may pick another. */
    val name: String,
)

@Serializable
data class InviteStart(
    /** The name they want here. */
    val name: String,
    /** The invite's token, from its link. */
    val token: String,
)

@Serializable
data class IssuerFound(
    /** The issuer as the provider names itself; save this one. */
    val issuer: String,
)

@Serializable
data class IssuerTest(
    val issuer: String,
)

/** A tool's report, and what it's about. */
@Serializable
data class ItemAcquisition(
    val acquisition: Acquisition,
    @SerialName("item_id") val itemId: Long,
    /** `episode`, `movie` or `series`. */
    val kind: String,
    @SerialName("library_id") val libraryId: Long,
    /** Number in the series' default ordering. */
    val number: EpisodeNumber? = null,
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val title: String,
)

/** Fields people can edit. Absent fields are left alone. */
@Serializable
data class ItemEdit(
    /** Lock the edited fields so metadata refreshes never overwrite them. */
    val lock: Boolean? = null,
    @SerialName("original_title") val originalTitle: String? = null,
    val overview: String? = null,
    @SerialName("sort_title") val sortTitle: String? = null,
    val title: String? = null,
    val year: Long? = null,
)

@Serializable
data class ItemRef(
    val id: Long,
    /** `series`, `episode` or `movie`. */
    val kind: String,
    @SerialName("library_id") val libraryId: Long,
    /** Episodes: the number in the default ordering, or else the first one. */
    val number: EpisodeNumber? = null,
    /** Episodes: their series. */
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val title: String,
)

@Serializable
data class ItemView(
    /** What external tools report about getting it, newest first. */
    val acquisitions: List<Acquisition> = emptyList(),
    @SerialName("airs_at") val airsAt: Long? = null,
    @SerialName("external_ids") val externalIds: List<ExternalId> = emptyList(),
    val files: List<LinkedFile> = emptyList(),
    val id: Long,
    /** `series`, `episode` or `movie`. */
    val kind: String,
    val monitored: Boolean? = null,
    /** Its number in every ordering it appears in. */
    val numbers: List<OrderingNumber> = emptyList(),
    @SerialName("parent_id") val parentId: Long? = null,
    @SerialName("parent_title") val parentTitle: String? = null,
    /** Episodes and movies only. */
    val presence: Presence? = null,
    /** Episodes and movies only. */
    val release: ReleaseState? = null,
    val title: String,
    @SerialName("wanted_reason") val wantedReason: String? = null,
    val year: Long? = null,
)

@Serializable
data class ItemWatch(
    @SerialName("item_id") val itemId: Long,
    @SerialName("last_played_at") val lastPlayedAt: Long? = null,
    @SerialName("play_count") val playCount: Long,
    val played: Boolean = false,
    @SerialName("position_seconds") val positionSeconds: Double,
)

/** How a provider signs people in. */
@Serializable
@JvmInline
value class Kind(val value: String) {
    companion object {
        val Oidc = Kind("oidc")
        val Github = Kind("github")
        val Discord = Kind("discord")
        val Oauth2 = Kind("oauth2")
    }
}

/** A sample file placed by a template, to show what a layout does. */
@Serializable
data class LayoutExample(
    /** Where the file is now, relative to its root; None for a made-up sample. */
    val current: String? = null,
    /** The name the file arrives with. */
    val filename: String,
    /** The item's folder, relative to the root. */
    val folder: String? = null,
    /** Where Organise or a renaming import puts it, relative to the root. */
    val path: String? = null,
    /** Why it can't be placed, e.g. a token this file has no value for. */
    val problem: String? = null,
)

@Serializable
@JvmInline
value class Level(val value: String) {
    companion object {
        val Good = Level("good")
        val Info = Level("info")
        val Warning = Level("warning")
        val Problem = Level("problem")
    }
}

@Serializable
data class Library(
    val id: Long,
    /**
     * Whether the inbox adds a series or movie that isn't in the library yet,
     * when the metadata provider is sure of it.
     */
    @SerialName("inbox_adds") val inboxAdds: Boolean = false,
    /** A folder whose finished videos are imported on their own. */
    @SerialName("inbox_path") val inboxPath: String? = null,
    /**
     * How the inbox hands files over: `hardlink` (copies when it can't),
     * `copy` or `move`.
     */
    @SerialName("inbox_transfer") val inboxTransfer: TransferMode,
    /** `tv`, `movies` or `folders`. */
    val kind: String,
    /** The last metadata refresh of the whole library. */
    @SerialName("last_refresh") val lastRefresh: ScanRun? = null,
    /** The layout its folders follow, unless they override it. */
    @SerialName("layout_template") val layoutTemplate: String,
    val name: String,
    /** The writable folder new series and movies go to. */
    @SerialName("new_items_root_id") val newItemsRootId: Long? = null,
    /**
     * The quality profile titles get when they're requested or added by hand, unless
     * another is chosen. Null for none, always so in a folder library.
     */
    @SerialName("quality_profile_id") val qualityProfileId: Long? = null,
    /** Set while the library's metadata is refreshed; filled in by whoever runs tasks. */
    val refreshing: RefreshProgress? = null,
    val roots: List<Root> = emptyList(),
)

@Serializable
data class LibraryOrder(
    /** Every library once, first to last. */
    @SerialName("library_ids") val libraryIds: List<Long> = emptyList(),
)

/** How much of one library is there to watch. Counts only what has a file present. */
@Serializable
data class LibraryStats(
    val episodes: Long,
    @SerialName("library_id") val libraryId: Long,
    /** Movies, or the videos of a folder library. */
    val movies: Long,
    /**
     * How long everything matched takes to watch: one version of each title, all its
     * parts, and a file with several episodes once. Unread files don't count.
     */
    @SerialName("runtime_seconds") val runtimeSeconds: Long,
    val series: Long,
    /** Bytes of every video file, matched or not. */
    val size: Long,
)

@Serializable
data class LinkFile(
    /** Episodes (several for a multi-episode file) or a movie. */
    @SerialName("item_ids") val itemIds: List<Long> = emptyList(),
    val pin: Boolean? = null,
)

/** What a link is for. */
@Serializable
data class LinkInfo(
    val kind: LinkKind,
    /** What the admin wrote on an invite, as plain text. */
    val message: String? = null,
    /** The suggested name, or for a password link, the user's. */
    val name: String,
    @SerialName("server_name") val serverName: String,
)

/** What a link is for. */
@Serializable
@JvmInline
value class LinkKind(val value: String) {
    companion object {
        val Invite = LinkKind("invite")
        val Password = LinkKind("password")
    }
}

@Serializable
data class LinkToken(
    /** What follows `#` in the link. */
    val token: String,
)

@Serializable
data class LinkedFile(
    val confidence: Double,
    val container: String? = null,
    val edition: String? = null,
    @SerialName("file_id") val fileId: Long,
    @SerialName("hdr_format") val hdrFormat: String? = null,
    val height: Long? = null,
    @SerialName("last_seen") val lastSeen: Long,
    /** How it was matched: `path_id`, `nfo`, `parser`, `ai` or `user`. */
    @SerialName("link_source") val linkSource: String,
    /** For movies split over several files. */
    val part: Long? = null,
    val pinned: Boolean = false,
    /** Chosen to play first. Without one, the best file does. */
    val preferred: Boolean = false,
    @SerialName("relative_path") val relativePath: String,
    @SerialName("root_path") val rootPath: String,
    val size: Long,
    /** `present`, `missing` or `ignored`. */
    val status: String,
    @SerialName("video_codec") val videoCodec: String? = null,
    val width: Long? = null,
)

@Serializable
data class ListImports(
    @SerialName("library_id") val libraryId: Long,
    /** Absolute path of a folder on the server, outside every library folder. */
    val path: String,
)

@Serializable
data class Location(
    /**
     * The path with the provider IDs in the folder's name corrected, when they
     * disagree with the series' own (a wrong `[tmdb-…]` tag, say).
     */
    @SerialName("corrected_path") val correctedPath: String? = null,
    @SerialName("file_count") val fileCount: Long,
    @SerialName("is_primary") val isPrimary: Boolean = false,
    /** Whether the root folder is reachable right now. */
    val online: Boolean = false,
    /** Relative to the root. */
    val path: String,
    /** Its root is read-only: Cabinet never writes there. */
    @SerialName("read_only") val readOnly: Boolean = false,
    @SerialName("root_id") val rootId: Long,
    @SerialName("root_path") val rootPath: String,
)

@Serializable
data class Locks(
    /** Fields refreshes must not overwrite; empty unlocks all. */
    val fields: List<String> = emptyList(),
)

/** A linked account, as its user and admins see it. */
@Serializable
data class Login(
    /** The account's email at the provider, as last seen. */
    val email: String? = null,
    val id: Long,
    @SerialName("last_used_at") val lastUsedAt: Long? = null,
    @SerialName("linked_at") val linkedAt: Long,
    @SerialName("provider_key") val providerKey: String,
    @SerialName("provider_name") val providerName: String,
)

/** A user as admins see them. */
@Serializable
data class ManagedUser(
    @SerialName("created_at") val createdAt: Long,
    val email: String? = null,
    val id: Long,
    /** Hides what the user watches from other users, not from admins. */
    val incognito: Boolean = false,
    val name: String,
    val role: Role,
    val status: UserStatus,
    @SerialName("has_password") val hasPassword: Boolean = false,
    /** Accounts at sign-in providers. */
    val logins: List<Login> = emptyList(),
    /** The provider whose groups decide whether they're an admin, if any. */
    @SerialName("role_from") val roleFrom: String? = null,
)

@Serializable
data class MatchOrdering(
    /** `ordering:<id>` of this series, or null to try the default first. */
    val view: String? = null,
)

@Serializable
data class MeUpdate(
    @SerialName("current_password") val currentPassword: String? = null,
    /** Empty to remove it. */
    val email: String? = null,
    /** Hide what you watch from other users (not from admins), from now on. */
    val incognito: Boolean? = null,
    val name: String? = null,
    /** A new password; needs `current_password` if there is one. */
    val password: String? = null,
    /** With a new password: also sign out your TVs and apps. Off by default. */
    @SerialName("sign_out_devices") val signOutDevices: Boolean? = null,
)

/** A measured speed, for Manage. */
@Serializable
data class Measurement(
    /** `2160p_hdr`, `2160p`, `1080p_hdr` or `1080p`. */
    val `class`: String,
    /** `4K HDR`, `1080p`. */
    @SerialName("class_name") val className: String,
    /** Measured with this ffmpeg, encoder and tone mapper. */
    val current: Boolean = false,
    @SerialName("file_name") val fileName: String? = null,
    @SerialName("measured_at") val measuredAt: Long,
    val preset: String,
    /** `1080p · 8 Mbps`. */
    @SerialName("preset_label") val presetLabel: String,
    /** A multiple of real time. */
    val speed: Double,
    /** At least `SUSTAINED_SPEED`: offered in the player. */
    val sustained: Boolean = false,
)

/** A token for media requests, which can't send a header. */
@Serializable
data class MediaToken(
    @SerialName("expires_at") val expiresAt: Long,
    /** Sent as `?media_token=` on artwork, streams and subtitles only. */
    val token: String,
)

/**
 * The oldest version of each app this server works with. Each app has its own
 * version (`docs/releasing.md`); Android's covers phone and TV, Apple's iOS and
 * tvOS.
 */
@Serializable
data class MinAppVersions(
    val android: String,
    val apple: String,
    val tizen: String,
    val webos: String,
)

/** A file a scan no longer finds. */
@Serializable
data class MissingFile(
    @SerialName("file_id") val fileId: Long,
    /** What it's a file of, when it's matched. */
    @SerialName("item_id") val itemId: Long? = null,
    @SerialName("last_seen") val lastSeen: Long,
    @SerialName("library_id") val libraryId: Long,
    @SerialName("library_name") val libraryName: String,
    /** Relative to the root. */
    val path: String,
    @SerialName("root_id") val rootId: Long,
    /** The folder was unreachable on its last scan. */
    @SerialName("root_offline") val rootOffline: Boolean = false,
    @SerialName("root_path") val rootPath: String,
    /** For episodes. */
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val title: String? = null,
)

@Serializable
data class MissingFiles(
    /** At most 500. */
    val files: List<MissingFile> = emptyList(),
    val total: Long,
)

@Serializable
@JvmInline
value class Mode(val value: String) {
    companion object {
        val Direct = Mode("direct")
        val Remux = Mode("remux")
        val Transcode = Mode("transcode")
    }
}

/** What a series monitors: the rule for its episodes (docs/media-states.md). */
@Serializable
@JvmInline
value class MonitorMode(val value: String) {
    companion object {
        val None = MonitorMode("none")
        val All = MonitorMode("all")
        val Future = MonitorMode("future")
    }
}

@Serializable
data class MonitorPage(
    val cpus: Long,
    @SerialName("interval_seconds") val intervalSeconds: Long,
    @SerialName("memory_total") val memoryTotal: Long,
    /** Oldest first. */
    val samples: List<Sample> = emptyList(),
)

/** Monitoring settings. Leave a field out to keep it; send null to clear it. */
@Serializable
data class Monitoring(
    /**
     * Series only: which episodes it monitors. Changing it sets every episode
     * again, replacing changes made to single episodes.
     */
    val mode: MonitorMode? = null,
    /** Series and movies: a quality profile ID, or null for none. */
    @SerialName("quality_profile_id") val qualityProfileId: Long? = null,
    /** Series only: `playlist:<id>` that wanted follows, or null for all episodes. */
    @SerialName("wanted_follows") val wantedFollows: String? = null,
)

/** The banner at the top of the page. */
@Serializable
data class Motd(
    /** When it last changed. Someone who dismissed it sees it again once this does. */
    @SerialName("changed_at") val changedAt: Long,
    val message: String,
    val tone: MotdTone,
)

/** How the banner looks: news, or something to act on. */
@Serializable
@JvmInline
value class MotdTone(val value: String) {
    companion object {
        val Info = MotdTone("info")
        val Warning = MotdTone("warning")
    }
}

@Serializable
data class MotdView(
    /** `None` when there's no banner. */
    val motd: Motd? = null,
)

@Serializable
data class MovePlan(
    val applied: Boolean = false,
    /**
     * Files left where they are, and why.
     * Series folders Organise renames, after `moves`.
     */
    val folders: List<FolderRename> = emptyList(),
    val moves: List<PlannedMove> = emptyList(),
    val skipped: List<String> = emptyList(),
)

@Serializable
data class MoveSeries(
    @SerialName("dry_run") val dryRun: Boolean? = null,
    @SerialName("root_id") val rootId: Long,
)

@Serializable
data class MovieDetail(
    /** When its first file arrived, Unix seconds; none without files. */
    @SerialName("added_at") val addedAt: Long? = null,
    /**
     * Artwork kinds available from `/api/artwork/{id}/{kind}`: poster, backdrop,
     * and `thumbnail`, a frame from the video.
     */
    val artwork: List<String> = emptyList(),
    val genres: List<String> = emptyList(),
    val id: Long,
    @SerialName("library_id") val libraryId: Long,
    val monitored: Boolean = false,
    val presence: Presence,
    val release: ReleaseState,
    /** ReleaseState date, Unix seconds. */
    @SerialName("released_at") val releasedAt: Long? = null,
    @SerialName("runtime_seconds") val runtimeSeconds: Long? = null,
    val title: String,
    /** Present files: versions and editions. */
    val versions: Long,
    val wanted: Boolean = false,
    val watch: WatchState? = null,
    val year: Long? = null,
    /** What external tools report about getting it, newest first. */
    val acquisitions: List<Acquisition> = emptyList(),
    @SerialName("external_ids") val externalIds: List<ExternalId> = emptyList(),
    val files: List<LinkedFile> = emptyList(),
    @SerialName("locked_fields") val lockedFields: List<String> = emptyList(),
    @SerialName("original_title") val originalTitle: String? = null,
    val overview: String? = null,
    @SerialName("primary_provider") val primaryProvider: String? = null,
    /** Someone reported a problem with it, and it isn't resolved yet. */
    val problem: Problem? = null,
    @SerialName("refresh_error") val refreshError: String? = null,
    @SerialName("refreshed_at") val refreshedAt: Long? = null,
)

@Serializable
data class MovieSummary(
    /** When its first file arrived, Unix seconds; none without files. */
    @SerialName("added_at") val addedAt: Long? = null,
    /**
     * Artwork kinds available from `/api/artwork/{id}/{kind}`: poster, backdrop,
     * and `thumbnail`, a frame from the video.
     */
    val artwork: List<String> = emptyList(),
    val genres: List<String> = emptyList(),
    val id: Long,
    @SerialName("library_id") val libraryId: Long,
    val monitored: Boolean = false,
    val presence: Presence,
    val release: ReleaseState,
    /** ReleaseState date, Unix seconds. */
    @SerialName("released_at") val releasedAt: Long? = null,
    @SerialName("runtime_seconds") val runtimeSeconds: Long? = null,
    val title: String,
    /** Present files: versions and editions. */
    val versions: Long,
    val wanted: Boolean = false,
    val watch: WatchState? = null,
    val year: Long? = null,
)

/** How you sign in: a password, linked accounts, and providers to link. */
@Serializable
data class MySignIn(
    @SerialName("has_password") val hasPassword: Boolean = false,
    val logins: List<Login> = emptyList(),
    val providers: List<ProviderButton> = emptyList(),
)

/** How an imported file is named. */
@Serializable
@JvmInline
value class Naming(val value: String) {
    companion object {
        val Layout = Naming("layout")
        val Keep = Naming("keep")
    }
}

@Serializable
data class NewApiKey(
    @SerialName("created_at") val createdAt: Long,
    val id: Long,
    @SerialName("last_used_at") val lastUsedAt: Long? = null,
    val name: String,
    /** The key's first characters, to recognise it. */
    val prefix: String,
    /** The key itself. Shown only now; store it in the tool that uses it. */
    val secret: String,
)

@Serializable
data class NewFeedback(
    /**
     * Technical details, by name, such as `app`, `app_version`, `platform`,
     * `browser` and `screen`. Show them to the user before sending. The
     * server adds `server_version` to any that are sent.
     */
    val details: Map<String, String>? = null,
    val kind: FeedbackKind,
    /** Up to 5,000 characters. */
    val message: String,
)

@Serializable
data class NewInvite(
    /** Shown to whoever opens the link. Plain text, up to 1000 characters. */
    val message: String? = null,
    /** Suggested to whoever uses it; they may pick another. */
    val name: String,
)

/** A link to pass on. */
@Serializable
data class NewLink(
    @SerialName("expires_at") val expiresAt: Long,
    /**
     * Whether it starts with the server's public address. Otherwise it's the
     * address this request came to, which others may not reach.
     */
    @SerialName("public_address") val publicAddress: Boolean = false,
    /** Shown only now. Works once. */
    val url: String,
)

@Serializable
data class NewPlugin(
    val plugin: Plugin,
    /** What the plugin connects with. Shown only now. */
    val token: String,
)

@Serializable
data class NewReport(
    /** The file being played, when reported from the player. */
    @SerialName("file_id") val fileId: Long? = null,
    val note: String? = null,
    /** Where in that file, in seconds. */
    @SerialName("position_seconds") val positionSeconds: Double? = null,
    val reason: FlagReason,
)

@Serializable
data class NewRequest(
    val kind: RequestKind,
    /**
     * The library it was asked for from, suggested to the admin. Required for
     * `other`: a folder library.
     */
    @SerialName("library_id") val libraryId: Long? = null,
    /** Posted as a comment, which everyone can read. */
    val note: String? = null,
    /** The metadata provider's ID, from a search. Not for `other`. */
    @SerialName("provider_id") val providerId: String? = null,
    /** Required for a series; left out for a movie. */
    val scope: RequestScope? = null,
    /** The season's number, with the scope `season`. */
    val season: Long? = null,
    /** What it is, for `other`. */
    val title: String? = null,
)

@Serializable
data class NewRequestComment(
    val text: String,
)

@Serializable
data class NewUser(
    val name: String,
    val password: String,
    /** `admin` or `user` (the default). */
    val role: Role? = null,
)

@Serializable
data class NewWebhook(
    @SerialName("created_at") val createdAt: Long,
    /** The last event delivered. */
    val cursor: Long,
    val enabled: Boolean = false,
    /** Event types delivered; empty means all. */
    @SerialName("event_types") val eventTypes: List<String> = emptyList(),
    val failures: Long,
    val id: Long,
    @SerialName("last_delivered_at") val lastDeliveredAt: Long? = null,
    @SerialName("last_error") val lastError: String? = null,
    val name: String,
    @SerialName("next_attempt_at") val nextAttemptAt: Long,
    /** Events waiting to be delivered. */
    val pending: Long,
    val url: String,
    /** For verifying signatures. Shown only now. */
    val secret: String,
)

@Serializable
data class Note(
    val level: Level,
    val text: String,
)

@Serializable
data class NowPlaying(
    /** Longest playing first. */
    val streams: List<NowPlayingStream> = emptyList(),
)

/** Something being played right now. */
@Serializable
data class NowPlayingStream(
    /** The device or browser playing it. */
    val client: String,
    /** How it's streamed; admins only. */
    val detail: StreamDetail? = null,
    @SerialName("duration_seconds") val durationSeconds: Double? = null,
    /** The playback session: the same through seeks and quality changes. */
    val id: String,
    /** The user is incognito; only admins see these streams of others. */
    val incognito: Boolean = false,
    val item: PlayingItem,
    val paused: Boolean = false,
    @SerialName("position_seconds") val positionSeconds: Double,
    @SerialName("started_at") val startedAt: Long,
    val user: UserRef,
)

@Serializable
@JvmInline
value class NumberStyle(val value: String) {
    companion object {
        val Season = NumberStyle("season")
        val Absolute = NumberStyle("absolute")
        val Playlist = NumberStyle("playlist")
    }
}

@Serializable
data class OrderingNumber(
    val kind: String,
    val number: Long? = null,
    val ordering: String,
    val season: Long? = null,
)

@Serializable
data class OrganizeApplied(
    val failed: List<FailedMove> = emptyList(),
    @SerialName("failed_folders") val failedFolders: List<FailedFolder> = emptyList(),
    val moved: List<PlannedMove> = emptyList(),
    @SerialName("renamed_folders") val renamedFolders: List<FolderRename> = emptyList(),
)

/** One series or movie's changes on one root. */
@Serializable
data class OrganizeGroup(
    /**
     * The series' folder, renamed as a whole. Applied after `moves`, whose paths
     * are in the folder as it's named now.
     */
    val folder: FolderRename? = null,
    @SerialName("item_id") val itemId: Long,
    /** `series` or `movie`. */
    val kind: String,
    /** Paths relative to the root. */
    val moves: List<PlannedMove> = emptyList(),
    @SerialName("root_id") val rootId: Long,
    @SerialName("root_path") val rootPath: String,
    /** Files and folders left as they are, and why. */
    val skipped: List<String> = emptyList(),
    val title: String,
    val year: Long? = null,
)

@Serializable
data class OrganizePreview(
    /** Files looked at. */
    val files: Long,
    /** Only series and movies with something to change or skip, by title. */
    val groups: List<OrganizeGroup> = emptyList(),
    /** Of those, already where the layout puts them. */
    @SerialName("in_place") val inPlace: Long,
)

@Serializable
data class PairingAnswer(
    val approve: Boolean = false,
    val code: String,
)

@Serializable
data class PairingPoll(
    val secret: String,
)

@Serializable
data class PairingRequest(
    @SerialName("device_name") val deviceName: String,
)

@Serializable
data class PairingStart(
    /** Shown to the person approving, and in Account afterwards. */
    @SerialName("device_name") val deviceName: String,
)

@Serializable
data class PairingStarted(
    /** For the person to enter, as `XXXX-XXXX`. */
    val code: String,
    @SerialName("expires_in_seconds") val expiresInSeconds: Long,
    /**
     * Where to send the person on this server, with the code filled in. Open
     * it in the system browser, or show it as text and a QR code.
     */
    val path: String,
    @SerialName("poll_every_seconds") val pollEverySeconds: Long,
    /** For this device alone, to poll with. */
    val secret: String,
    /**
     * `path` as a full address: on the server's public address when one is
     * set, else on the one this device reached it at. Always sent; optional
     * for servers before 2026.2.
     */
    val url: String? = null,
)

@Serializable
@JvmInline
value class PairingState(val value: String) {
    companion object {
        val Waiting = PairingState("waiting")
        val Approved = PairingState("approved")
        val Declined = PairingState("declined")
        val Expired = PairingState("expired")
    }
}

@Serializable
data class PairingStatus(
    val session: DeviceSession? = null,
    val state: PairingState,
)

@Serializable
data class Parsed(
    /** Absolute numbers, when the name has no season (typical for anime). */
    val absolute: List<Long> = emptyList(),
    /** Date-numbered episodes (daily shows). */
    val date: String? = null,
    val edition: String? = null,
    @SerialName("episode_title") val episodeTitle: String? = null,
    /** Episode numbers within `season`; several for multi-episode files. */
    val episodes: List<Long> = emptyList(),
    val extra: Extra? = null,
    /** Provider IDs written in the name: (provider, id). */
    val ids: List<List<String>> = emptyList(),
    /** For movies split over several files: cd1, part2… */
    val part: Long? = null,
    @SerialName("release_group") val releaseGroup: String? = null,
    val resolution: String? = null,
    val season: Long? = null,
    val title: String? = null,
    val version: Long? = null,
    val year: Long? = null,
)

/** One part of a path, for a breadcrumb: its name and the full path up to it. */
@Serializable
data class PathCrumb(
    val name: String,
    val path: String,
)

@Serializable
data class PathEntry(
    /** `folder` or `video`. */
    val kind: String,
    /** The library folder or inbox this is. */
    val mark: PathMark? = null,
    val name: String,
    /** Absolute. */
    val path: String,
    /** Videos only. */
    val size: Long? = null,
)

/** A library folder or an inbox. */
@Serializable
data class PathMark(
    /** `library_folder` or `inbox`. */
    val kind: String,
    @SerialName("library_id") val libraryId: Long,
    @SerialName("library_name") val libraryName: String,
    val path: String,
    /** A read-only library folder. */
    @SerialName("read_only") val readOnly: Boolean = false,
)

@Serializable
data class PathPiece(
    /** The template level this path component sits at; `file` for the file name. */
    val role: String,
    val text: String,
)

/** A series or movie in the library someone is in, with every role they have there. */
@Serializable
data class PersonCredit(
    /** Artwork kinds available from `/api/artwork/{id}/{kind}`. */
    val artwork: List<String> = emptyList(),
    /** A series' regular: how many episodes they're in. */
    @SerialName("episode_count") val episodeCount: Long? = null,
    /** Episodes they guest in or worked on, in order. */
    val episodes: List<PersonEpisode> = emptyList(),
    @SerialName("item_id") val itemId: Long,
    /** `series` or `movie`. */
    val kind: String,
    @SerialName("library_id") val libraryId: Long,
    /** Characters and jobs, most prominent first, each once. */
    val roles: List<String> = emptyList(),
    val title: String,
    val year: Long? = null,
)

@Serializable
data class PersonDetail(
    val biography: String? = null,
    /** `YYYY-MM-DD`. */
    val birthday: String? = null,
    val birthplace: String? = null,
    /** Newest first. */
    val credits: List<PersonCredit> = emptyList(),
    val deathday: String? = null,
    /** The photo is at `/api/people/{id}/photo`. */
    @SerialName("has_photo") val hasPhoto: Boolean = false,
    val id: Long,
    @SerialName("known_for") val knownFor: String? = null,
    val name: String,
)

/** An episode someone is credited on. */
@Serializable
data class PersonEpisode(
    @SerialName("item_id") val itemId: Long,
    /** In the series' default ordering. */
    val number: EpisodeNumber? = null,
    val role: String? = null,
    val title: String,
)

@Serializable
@JvmInline
value class Phase(val value: String) {
    companion object {
        val Walking = Phase("walking")
        val Hashing = Phase("hashing")
        val Probing = Phase("probing")
        val Matching = Phase("matching")
    }
}

@Serializable
data class PickResult(
    /**
     * What to get from a pack, and which files to replace. Left out for a result
     * that's only the episode or movie searched for.
     */
    val episodes: List<PickedEpisode>? = null,
    /**
     * Without `episodes`, for an episode or movie that has a file: whether to
     * replace it, or keep both.
     */
    val replace: Boolean? = null,
    /** The result's `id`, as the search gave it. */
    @SerialName("result_id") val resultId: String,
)

/** An episode to get from a pack. */
@Serializable
data class PickedEpisode(
    @SerialName("item_id") val itemId: Long,
    /** Replace the files it has, instead of keeping both. */
    val replace: Boolean? = null,
)

@Serializable
data class PickedTracks(
    /** The audio stream picked; left out when it wasn't. */
    @SerialName("audio_stream") val audioStream: Long? = null,
    /**
     * Remember them for the title (a movie, or the whole series) instead of
     * its library.
     */
    @SerialName("for_title") val forTitle: Boolean = false,
    /** The subtitles picked, or `off`; left out when they weren't. */
    val subtitle: String? = null,
)

/** Somewhere to start browsing. */
@Serializable
data class Place(
    val free: Long? = null,
    /**
     * `volume` (mounted into the container), `disk`, `home`, `root`,
     * `library_folder` or `inbox`.
     */
    val kind: String,
    /** What to call it: the folder's or disk's name, the library's. */
    val name: String,
    val path: String,
    @SerialName("read_only") val readOnly: Boolean = false,
    /** Bytes on its disk, and free, when known. */
    val total: Long? = null,
)

@Serializable
data class Placement(
    val note: String,
    /** Relative to the root; None when nothing is written to this root. */
    val path: String? = null,
)

@Serializable
data class PlacementExample(
    /** e.g. `S02E01`. */
    @SerialName("episode_label") val episodeLabel: String,
    @SerialName("episode_title") val episodeTitle: String,
    /** The name the file arrives with. */
    val filename: String,
    /** The series' stored folder on that root. */
    val location: String,
    val outcomes: List<PolicyPlacement> = emptyList(),
    @SerialName("root_path") val rootPath: String,
    @SerialName("series_title") val seriesTitle: String,
)

@Serializable
data class Places(
    /**
     * Running in Docker, Podman or similar: the folders it sees are the
     * container's, not the host's.
     */
    val container: Boolean = false,
    val places: List<Place> = emptyList(),
)

@Serializable
data class PlanImportAs(
    /** A series or movie in the library… */
    @SerialName("item_id") val itemId: Long? = null,
    @SerialName("library_id") val libraryId: Long,
    /** …or one at the metadata provider (the library's, if it's there). */
    @SerialName("provider_id") val providerId: String? = null,
    /** The videos' paths below the folder looked at. */
    @SerialName("relative_paths") val relativePaths: List<String> = emptyList(),
)

/**
 * An episode a file is: one in the library (with its item), or one the
 * metadata provider lists for a series that isn't added yet.
 */
@Serializable
data class PlannedEpisode(
    val id: Long? = null,
    /** `S01E02`. */
    val label: String,
    val title: String,
)

@Serializable
data class PlannedMove(
    @SerialName("file_id") val fileId: Long,
    val from: String,
    val to: String,
)

/** Where an episode or movie sits, for the player. */
@Serializable
data class PlayContext(
    @SerialName("item_id") val itemId: Long,
    /** `episode` or `movie`. */
    val kind: String,
    /** The library of the movie or the episode's series. */
    @SerialName("library_id") val libraryId: Long,
    /** The next available episode there. */
    val next: EpisodeRef? = null,
    /** The episode's number in the user's ordering or playlist. */
    val number: EpisodeNumber? = null,
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val title: String,
    val year: Long? = null,
)

@Serializable
data class PlayPlan(
    /**
     * The audio quality menu for the track playing: the original, then what
     * makes it smaller.
     */
    @SerialName("audio_qualities") val audioQualities: List<AudioQualityOption> = emptyList(),
    /** The audio quality in effect. */
    @SerialName("audio_quality") val audioQuality: AudioQuality,
    @SerialName("audio_stream") val audioStream: Long? = null,
    val context: PlayContext,
    /** The video encoder in use when transcoding: `software`, `vaapi`, `nvenc` or `qsv`. */
    val encoder: String,
    /**
     * The HLS playlist lists the whole file, timed as the file, and starts
     * at `start_seconds` (`EXT-X-START`): seek anywhere in it. Otherwise it
     * grows as ffmpeg works, from `offset_seconds`; to go past what's
     * converted, change the plan to start there.
     */
    @SerialName("full_length") val fullLength: Boolean = false,
    val mode: Mode,
    /**
     * The stream's time 0 is this far into the file. Zero when direct or
     * full-length: seek to `start_seconds` instead.
     */
    @SerialName("offset_seconds") val offsetSeconds: Double,
    /** What the HLS stream carries; none when playing directly. */
    val output: StreamOutput? = null,
    /**
     * The quality menu for this file: the original, then the presets that
     * make it smaller.
     */
    val qualities: List<QualityOption> = emptyList(),
    /** The quality in effect: `original` or a preset's id. */
    val quality: String,
    /** Why it isn't played directly. */
    val reasons: List<String> = emptyList(),
    /**
     * The playback session: report progress to it, change its plan, and end
     * it when done.
     */
    @SerialName("session_id") val sessionId: String,
    @SerialName("start_seconds") val startSeconds: Double,
    val subtitle: String? = null,
    val subtitles: List<SubtitleSource> = emptyList(),
    /**
     * The title (a movie, or an episode's series) has audio and subtitle
     * settings of its own, in place of its library's.
     */
    @SerialName("tracks_for_title") val tracksForTitle: Boolean = false,
    /**
     * The file itself (direct) or an HLS playlist, for this plan of the
     * session. A 404 from it means the session is gone: start a new one.
     */
    val url: String,
    val version: Version,
    val watch: ItemWatch,
)

@Serializable
data class PlayRequest(
    /**
     * One of `PlayPlan.audio_qualities`; none for what suits the video's
     * quality. One the track doesn't have counts as `original`.
     */
    @SerialName("audio_quality") val audioQuality: AudioQuality? = null,
    /**
     * An audio stream index; defaults to the language the user last picked
     * (`docs/playback-preferences.md`), then to the file's default.
     */
    @SerialName("audio_stream") val audioStream: Long? = null,
    /** Which file; defaults to the best present one. */
    @SerialName("file_id") val fileId: Long? = null,
    /** Older clients' quality choice, e.g. 720: the best preset at or under it. */
    @SerialName("max_height") val maxHeight: Long? = null,
    /**
     * A quality preset's id (see `PlayPlan.qualities`), or `original`. Wins
     * over `max_height`.
     */
    val quality: String? = null,
    /**
     * The quality last picked on this device, as in `quality`: the most to
     * send when this request picks none. The server may still send less when it
     * can't keep up. One it doesn't know is ignored.
     */
    @SerialName("quality_limit") val qualityLimit: String? = null,
    /**
     * `stream:<index>`, `sidecar:<id>` or `off`; defaults to what the user last
     * picked, then to none.
     */
    val subtitle: String? = null,
    val caps: ClientCaps? = null,
    /** Where to start; defaults to the resume position. */
    @SerialName("start_seconds") val startSeconds: Double? = null,
)

@Serializable
data class PlayedChanged(
    val changed: Long,
)

/** What a player says it's doing, with its progress. */
@Serializable
@JvmInline
value class PlayerState(val value: String) {
    companion object {
        val Playing = PlayerState("playing")
        val Paused = PlayerState("paused")
        val Stopped = PlayerState("stopped")
    }
}

/** The item a stream plays, as the API shows it. */
@Serializable
data class PlayingItem(
    val id: Long,
    /** `episode` or `movie`. */
    val kind: String,
    @SerialName("library_id") val libraryId: Long,
    /** In the viewer's ordering. */
    val number: EpisodeNumber? = null,
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val title: String,
    val year: Long? = null,
)

@Serializable
data class Playlist(
    /** Smart: the ordering it follows. */
    @SerialName("base_ordering_id") val baseOrderingId: Long? = null,
    /** Smart: episodes with any of these tags are left out. */
    @SerialName("exclude_tags") val excludeTags: List<String> = emptyList(),
    val id: Long,
    /** Manual: the episodes, in order. */
    val items: List<Long> = emptyList(),
    /** `smart` or `manual`. */
    val kind: String,
    val name: String,
    @SerialName("owner_user_id") val ownerUserId: Long? = null,
    @SerialName("series_id") val seriesId: Long,
    /** Everyone sees it; otherwise only its owner. */
    val shared: Boolean = false,
)

@Serializable
data class PlaylistInput(
    /** Smart: an ordering of the series. */
    @SerialName("base_ordering_id") val baseOrderingId: Long? = null,
    @SerialName("exclude_tags") val excludeTags: List<String>? = null,
    /** Manual: episode IDs of one series, in order. */
    val items: List<Long>? = null,
    /** `smart` or `manual` (create only). */
    val kind: String? = null,
    val name: String? = null,
    /** Make it everyone's (admins only; create only). */
    val shared: Boolean? = null,
)

@Serializable
data class Plugin(
    /** None until it has connected. */
    val about: PluginAbout? = null,
    val connected: Boolean = false,
    @SerialName("created_at") val createdAt: Long,
    val id: Long,
    @SerialName("last_connected_at") val lastConnectedAt: Long? = null,
    /** The admin's name for it. */
    val name: String,
    /** Keys of the secrets that have a value. */
    @SerialName("secrets_set") val secretsSet: List<String> = emptyList(),
    /** The settings it has. */
    @SerialName("setting_fields") val settingFields: List<PluginSetting> = emptyList(),
    /** Their values, without secrets. */
    val settings: Map<String, JsonElement>,
    /** What it reports acquisitions as: `plugin:<id>`. */
    val source: String,
    /** The token's first characters, to recognise it. */
    @SerialName("token_prefix") val tokenPrefix: String,
)

/** How a plugin introduced itself. */
@Serializable
data class PluginAbout(
    val capabilities: PluginCapabilities,
    val name: String,
    /** Its own page, if it has one. */
    val url: String? = null,
    val version: String,
)

/** What a plugin says it can do. Capabilities the server doesn't know are ignored. */
@Serializable
data class PluginCapabilities(
    val fetcher: FetcherCapability? = null,
)

/** An episode of a series, as plugins are told about it. */
@Serializable
data class PluginEpisode(
    @SerialName("airs_at") val airsAt: Long? = null,
    /** Height of the best file it has. */
    @SerialName("best_height") val bestHeight: Long? = null,
    @SerialName("item_id") val itemId: Long,
    /** Number in the series' default ordering. */
    val number: EpisodeNumber? = null,
    val title: String,
)

/** `hello`, from the plugin: must be its first message. */
@Serializable
data class PluginHello(
    val capabilities: PluginCapabilities? = null,
    val name: String,
    /** The protocol version it speaks. */
    val protocol: Long,
    val settings: List<PluginSetting>? = null,
    /** The plugin's own page, if it has one: `http` or `https`. */
    val url: String? = null,
    val version: String,
)

/** An episode or movie, as plugins are told about it. */
@Serializable
data class PluginItem(
    /** When it aired or came out. */
    @SerialName("airs_at") val airsAt: Long? = null,
    /** Height of the best file it has, and what its quality profile asks for. */
    @SerialName("best_height") val bestHeight: Long? = null,
    @SerialName("cutoff_height") val cutoffHeight: Long? = null,
    /** Provider IDs, of the series for an episode. */
    @SerialName("external_ids") val externalIds: List<List<String>> = emptyList(),
    @SerialName("item_id") val itemId: Long,
    /** `episode` or `movie`. */
    val kind: String,
    /** Number in the series' default ordering. */
    val number: EpisodeNumber? = null,
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val title: String,
)

/** A series with every episode it has, out or not, in its default order. */
@Serializable
data class PluginSeries(
    /** What its quality profile asks for. */
    @SerialName("cutoff_height") val cutoffHeight: Long? = null,
    val episodes: List<PluginEpisode> = emptyList(),
    @SerialName("external_ids") val externalIds: List<List<String>> = emptyList(),
    @SerialName("series_id") val seriesId: Long,
    val title: String,
)

/** A setting a plugin has, shown in Manage. */
@Serializable
data class PluginSetting(
    /** Used while no value is set. Not for secrets. */
    val default: JsonElement? = null,
    val help: String? = null,
    /** Lower case letters, digits and `_`. */
    val key: String,
    val label: String,
    /** What a `choice` can be. */
    val options: List<PluginSettingOption>? = null,
    val required: Boolean? = null,
    val type: PluginSettingType,
)

@Serializable
data class PluginSettingOption(
    val label: String,
    val value: String,
)

@Serializable
@JvmInline
value class PluginSettingType(val value: String) {
    companion object {
        val Text = PluginSettingType("text")
        val Number = PluginSettingType("number")
        val Switch = PluginSettingType("switch")
        val Choice = PluginSettingType("choice")
        val Secret = PluginSettingType("secret")
    }
}

/** `settings.check`, from the server: would these settings work? */
@Serializable
data class PluginSettingsCheck(
    val settings: Map<String, JsonElement>,
)

/** The answer to `settings.check`. */
@Serializable
data class PluginSettingsCheckResult(
    /** What's wrong, by setting key. Empty when they're fine. */
    val errors: Map<String, String>? = null,
)

@Serializable
data class PluginSettingsSaved(
    /** What's wrong, by setting key. */
    val errors: Map<String, String>,
    /** False if there were errors; nothing was changed then. */
    val saved: Boolean = false,
)

@Serializable
data class PluginSettingsUpdate(
    /** Values by key. Null clears one; those left out stay as they are. */
    val settings: Map<String, JsonElement>,
)

/**
 * The plugin's source and settings: the answer to `hello`, and sent again with
 * `plugin.updated` when any of it changes.
 */
@Serializable
data class PluginState(
    val protocol: Long,
    @SerialName("server_version") val serverVersion: String,
    /** Every setting with a value, defaults and secrets included. */
    val settings: Map<String, JsonElement>,
    /** The source it reports acquisitions as. */
    val source: String,
)

@Serializable
data class PolicyPlacement(
    val note: String,
    /** Relative to the root; None when nothing is written to this root. */
    val path: String? = null,
    /** `managed`, `adaptive` or `read_only`. */
    val policy: String,
)

@Serializable
data class PostedCallback(
    val code: String? = null,
    val error: String? = null,
    @SerialName("error_description") val errorDescription: String? = null,
    val state: String? = null,
    /** Apple's, on someone's first sign-in: their name and email as JSON. */
    val user: String? = null,
)

/** Whether we have an episode or movie, from its linked files. */
@Serializable
@JvmInline
value class Presence(val value: String) {
    companion object {
        val Present = Presence("present")
        val Offline = Presence("offline")
        val Absent = Presence("absent")
    }
}

@Serializable
data class PreviewOrganize(
    /** One series or movie. */
    @SerialName("item_id") val itemId: Long? = null,
    /** Every writable folder of this library. */
    @SerialName("library_id") val libraryId: Long? = null,
    /** One writable folder. */
    @SerialName("root_id") val rootId: Long? = null,
)

/**
 * An item's open flag, as anyone who can see the item sees it: what's wrong
 * and how many reported it, without who or their notes.
 */
@Serializable
data class Problem(
    @SerialName("flag_id") val flagId: Long,
    /** The viewer reported it too. */
    val mine: Boolean = false,
    /** Every reason given, the latest first. */
    val reasons: List<FlagReason> = emptyList(),
    val reports: Long,
    /** When it was first reported. */
    val since: Long,
)

@Serializable
data class Progress(
    /** What the player knows; otherwise the file's probed duration is used. */
    @SerialName("duration_seconds") val durationSeconds: Double? = null,
    @SerialName("position_seconds") val positionSeconds: Double,
    /**
     * Whether it's playing, for what's playing now and for watch time. Players
     * report while paused too, and `stopped` when they close, which ends the
     * session. Without it, a position that doesn't move counts as paused.
     */
    val state: PlayerState? = null,
)

@Serializable
data class Proposal(
    /** The first few titles, without provider IDs, e.g. "Night Harbor (2019)". */
    val examples: List<String> = emptyList(),
    val files: Long,
    /** Files the template groups into an item folder. */
    val grouped: Long,
    /** Why this template, in a sentence. */
    val reason: String,
    /** Seasons across the series, by folder or file name. Specials don't count. */
    val seasons: Long,
    val template: String,
    /**
     * Series or movies it finds: one per item folder, and one per loose movie file,
     * which is matched by its own name. Extras such as samples don't count.
     */
    val titles: Long,
)

@Serializable
data class ProposeTemplate(
    /** `tv`, `movies` or `folders`. */
    val kind: String,
    val path: String,
)

/** A button on the login page. */
@Serializable
data class ProviderButton(
    val key: String,
    val name: String,
)

/** Settings to try, saved or not. */
@Serializable
data class ProviderDraft(
    /** The provider being edited: its secret is used when none is given. */
    val existing: String? = null,
    val provider: ProviderInput,
)

@Serializable
data class ProviderInput(
    @SerialName("admin_group") val adminGroup: String? = null,
    @SerialName("allowed_groups") val allowedGroups: List<String>? = null,
    /** Plain OAuth2 only, as are the fields below. */
    @SerialName("authorize_url") val authorizeUrl: String? = null,
    @SerialName("client_id") val clientId: String,
    /** Leave out to keep the current one. */
    @SerialName("client_secret") val clientSecret: String? = null,
    @SerialName("email_field") val emailField: String? = null,
    val enabled: Boolean? = null,
    @SerialName("groups_claim") val groupsClaim: String? = null,
    @SerialName("id_field") val idField: String? = null,
    /** OIDC only. */
    val issuer: String? = null,
    /** Defaults to one made from the name. */
    val key: String? = null,
    @SerialName("key_id") val keyId: String? = null,
    val kind: Kind? = null,
    val name: String,
    @SerialName("name_field") val nameField: String? = null,
    @SerialName("new_users") val newUsers: UserStatus? = null,
    /** Picked by name in the form, e.g. `keycloak`. */
    val preset: String? = null,
    @SerialName("redirect_url") val redirectUrl: String? = null,
    val scopes: String? = null,
    /**
     * Sign in with Apple only, as is `key_id`; the private key goes in
     * `client_secret`.
     */
    @SerialName("team_id") val teamId: String? = null,
    @SerialName("token_url") val tokenUrl: String? = null,
    @SerialName("userinfo_url") val userinfoUrl: String? = null,
    @SerialName("verified_field") val verifiedField: String? = null,
)

/** A provider as admins see it: never the secret. */
@Serializable
data class ProviderView(
    @SerialName("admin_group") val adminGroup: String? = null,
    @SerialName("allowed_groups") val allowedGroups: List<String> = emptyList(),
    @SerialName("authorize_url") val authorizeUrl: String? = null,
    @SerialName("client_id") val clientId: String,
    @SerialName("email_field") val emailField: String? = null,
    val enabled: Boolean = false,
    /** Set for providers from environment variables. */
    val env: EnvInfo? = null,
    @SerialName("groups_claim") val groupsClaim: String,
    @SerialName("has_secret") val hasSecret: Boolean = false,
    @SerialName("id_field") val idField: String? = null,
    val issuer: String,
    val key: String,
    @SerialName("key_id") val keyId: String? = null,
    val kind: Kind,
    val name: String,
    @SerialName("name_field") val nameField: String? = null,
    @SerialName("new_users") val newUsers: UserStatus,
    val preset: String? = null,
    @SerialName("redirect_url") val redirectUrl: String? = null,
    val scopes: String,
    /** People who can sign in only with this provider. */
    @SerialName("sole_users") val soleUsers: Long,
    @SerialName("team_id") val teamId: String? = null,
    @SerialName("token_url") val tokenUrl: String? = null,
    @SerialName("userinfo_url") val userinfoUrl: String? = null,
    /** People with a linked account. */
    val users: Long,
    @SerialName("verified_field") val verifiedField: String? = null,
)

/** A choice for the quality menu. */
@Serializable
data class QualityOption(
    /** The video's bitrate ceiling, in kbit/s; none for the original. */
    @SerialName("bitrate_kbps") val bitrateKbps: Int? = null,
    /** The height it plays at. */
    val height: Long? = null,
    /** `original` or a preset's id, to send back as `quality`. */
    val id: String,
    /** `Original`, `1080p · 8 Mbps`. */
    val label: String,
    /**
     * Why this server can't convert to it smoothly; shown disabled. None when
     * it can, or hasn't been measured.
     */
    val unavailable: String? = null,
)

@Serializable
data class QualityProfile(
    val id: Long,
    val name: String,
)

/**
 * One movie in a format both Radarr list types read: "Radarr List" uses `id`
 * (TMDB), "StevenLu Custom" uses `title` and `imdb_id`.
 */
@Serializable
data class RadarrListItem(
    val id: Long? = null,
    @SerialName("imdb_id") val imdbId: String? = null,
    val title: String,
)

@Serializable
data class Rating(
    /** What a perfect score is: 10 or 100. */
    val scale: Double,
    /** `imdb`, `rotten_tomatoes`, `metacritic` or `tmdb`. */
    val source: String,
    val value: Double,
    val votes: Long? = null,
)

/** A library refresh in progress. */
@Serializable
data class RefreshProgress(
    /** Series and movies refreshed so far, of `total`. */
    val done: Long,
    /** Another refresh is due when this one finishes. */
    @SerialName("queued_again") val queuedAgain: Boolean = false,
    @SerialName("started_at") val startedAt: Long,
    val total: Long,
    val trigger: String,
)

@Serializable
data class RefreshStarted(
    /** False when a refresh was already running; one more runs after it. */
    val started: Boolean = false,
)

/** A server release. */
@Serializable
data class Release(
    /** What changed, as Markdown: the version's changelog section. */
    val notes: String,
    @SerialName("published_at") val publishedAt: String? = null,
    /** Its page on GitHub, with the downloads. */
    val url: String,
    val version: String,
)

/** Whether an episode or movie can exist yet, from its air or release date. */
@Serializable
@JvmInline
value class ReleaseState(val value: String) {
    companion object {
        val Released = ReleaseState("released")
        val Upcoming = ReleaseState("upcoming")
        val Unannounced = ReleaseState("unannounced")
    }
}

@Serializable
data class Rematch(
    /** The provider's ID for the right series. */
    @SerialName("provider_id") val providerId: String,
)

@Serializable
data class Removed(
    /** People who could only sign in with it, now turned off. */
    @SerialName("disabled_users") val disabledUsers: Long,
)

@Serializable
data class RenameLibrary(
    /**
     * Whether the inbox adds a series or movie that isn't in the library yet,
     * when the metadata provider is sure of it.
     */
    @SerialName("inbox_adds") val inboxAdds: Boolean? = null,
    /** The library's inbox folder, outside every library folder; empty to have none. */
    @SerialName("inbox_path") val inboxPath: String? = null,
    /** How the inbox hands files over: `hardlink` (copies when it can't), `copy` or `move`. */
    @SerialName("inbox_transfer") val inboxTransfer: TransferMode? = null,
    /** The layout the library's folders follow. No file is renamed until Organise is run. */
    @SerialName("layout_template") val layoutTemplate: String? = null,
    val name: String? = null,
    /** The writable folder of the library new series and movies go to. */
    @SerialName("new_items_root_id") val newItemsRootId: Long? = null,
    /**
     * The quality profile titles get when they're requested or added by hand, or null
     * for none. Titles already in the library keep theirs.
     */
    @SerialName("quality_profile_id") val qualityProfileId: Long? = null,
)

@Serializable
data class RequestComment(
    /** The author is an admin. */
    val admin: Boolean = false,
    /** The author is the one who asked. */
    val asker: Boolean = false,
    /** None when they've been removed, or asked for it and the viewer isn't an admin. */
    val author: String? = null,
    @SerialName("created_at") val createdAt: Long,
    val id: Long,
    /** The viewer wrote it. */
    val mine: Boolean = false,
    val text: String,
)

@Serializable
@JvmInline
value class RequestKind(val value: String) {
    companion object {
        val Series = RequestKind("series")
        val Movie = RequestKind("movie")
        val Other = RequestKind("other")
    }
}

/** How much of a series. */
@Serializable
@JvmInline
value class RequestScope(val value: String) {
    companion object {
        val All = RequestScope("all")
        val Future = RequestScope("future")
        val Season = RequestScope("season")
    }
}

@Serializable
@JvmInline
value class RequestState(val value: String) {
    companion object {
        val Pending = RequestState("pending")
        val Approved = RequestState("approved")
        val Available = RequestState("available")
        val Declined = RequestState("declined")
    }
}

@Serializable
data class RequestThread(
    val comments: List<RequestComment> = emptyList(),
    val request: TitleRequest,
)

@Serializable
data class RequestableSeason(
    val episodes: Long,
    val number: Long,
    val title: String? = null,
)

/** A title from the metadata provider, with what this server knows about it. */
@Serializable
data class RequestableTitle(
    /** A movie that can be watched already. */
    val available: Boolean = false,
    /** The title in a library, if it's in one. */
    @SerialName("item_id") val itemId: Long? = null,
    val kind: RequestKind,
    @SerialName("library_id") val libraryId: Long? = null,
    val overview: String? = null,
    @SerialName("provider_id") val providerId: String,
    /** When a movie is released, or a series starts. Null if there's no date yet. */
    @SerialName("released_at") val releasedAt: Long? = null,
    val title: String,
    val year: Long? = null,
)

@Serializable
data class ReviewQueue(
    /** Files with pending candidates. */
    val files: List<FileReview> = emptyList(),
    val folders: List<FolderReview> = emptyList(),
    /** Inbox files the inbox couldn't import alone. */
    val inbox: List<InboxReview> = emptyList(),
    /** Files with nothing to propose: no numbers that fit, or no identified folder. */
    val unmatched: List<FileReview> = emptyList(),
)

/** What a user may do. */
@Serializable
@JvmInline
value class Role(val value: String) {
    companion object {
        val Admin = Role("admin")
        val User = Role("user")
        val Guest = Role("guest")
    }
}

@Serializable
data class Root(
    val files: FileCounts,
    val id: Long,
    /** The part below the item folder comes from the library. */
    @SerialName("inherits_file") val inheritsFile: Boolean = false,
    /** The part up to the item folder comes from the library. */
    @SerialName("inherits_top") val inheritsTop: Boolean = false,
    @SerialName("last_scan") val lastScan: ScanRun? = null,
    /** The layout that applies, whether its own or inherited. */
    @SerialName("layout_template") val layoutTemplate: String,
    @SerialName("library_id") val libraryId: Long,
    /** When a scan last found it unreachable; cleared by a successful scan. */
    @SerialName("offline_since") val offlineSince: Long? = null,
    /** Whether the folder is reachable right now. */
    val online: Boolean = false,
    val path: String,
    /** Media Cabinet never writes here. */
    @SerialName("read_only") val readOnly: Boolean = false,
    /** Set while a scan runs; filled in by whoever runs scans. */
    val scanning: ScanProgress? = null,
    /** The template split for display. */
    @SerialName("template_pieces") val templatePieces: List<TemplatePiece> = emptyList(),
)

@Serializable
data class Run(
    /** Conversions measured so far, of `total`; zero while it waits. */
    val done: Long,
    @SerialName("task_id") val taskId: Long,
    val total: Long,
)

@Serializable
data class RunTasks(
    /**
     * `scan`, `index`, `metadata_refresh`, `artwork`, `thumbnails`, `trickplay`,
     * `inbox` or `transcode_benchmark`.
     */
    val kind: String,
)

@Serializable
data class Sample(
    /** Unix seconds. */
    val at: Long,
    /** The server and its ffmpegs, as a percentage of the whole machine. */
    @SerialName("cpu_server") val cpuServer: Double,
    /** Everything on the machine, as a percentage. */
    @SerialName("cpu_system") val cpuSystem: Double,
    /** Media sent to this network, in bit/s. */
    @SerialName("local_bps") val localBps: Double,
    /** The server and its ffmpegs, in bytes. */
    @SerialName("memory_server") val memoryServer: Long,
    @SerialName("memory_system") val memorySystem: Long,
    /** Media sent beyond it, in bit/s. */
    @SerialName("remote_bps") val remoteBps: Double,
)

@Serializable
data class ScanProgress(
    /**
     * Files found while walking (with no total), files hashed or probed,
     * or folders matched so far.
     */
    val done: Long,
    val phase: Phase,
    /** Another scan is due when this one finishes. */
    @SerialName("queued_again") val queuedAgain: Boolean = false,
    @SerialName("started_at") val startedAt: Long,
    val total: Long,
    val trigger: String,
)

/** A finished or running task: a root's scan or a library's metadata refresh. */
@Serializable
data class ScanRun(
    val error: String? = null,
    @SerialName("finished_at") val finishedAt: Long? = null,
    val id: Long,
    val report: JsonObject? = null,
    @SerialName("started_at") val startedAt: Long,
    /** `running`, `ok` or `failed`. */
    val state: String,
    /** `added`, `manual`, `scheduled` or `watch`. */
    val trigger: String,
)

@Serializable
data class ScanStarted(
    /** False when a scan was already running; one more runs after it. */
    val started: Boolean = false,
)

/** Work that starts on its own. */
@Serializable
data class Schedule(
    /**
     * Seconds between runs, or between checks for something to do. None when it
     * runs after something else, or is off.
     */
    @SerialName("interval_seconds") val intervalSeconds: Long? = null,
    /** As in a task's `kind`. */
    val kind: String,
    /** When it runs, or checks, next. */
    @SerialName("next_at") val nextAt: Long? = null,
    /** Why it can't run, when it can't. */
    val unavailable: String? = null,
    /** Also runs when a folder changes. */
    val watches: Boolean = false,
)

@Serializable
data class SearchResult(
    val id: String,
    @SerialName("original_title") val originalTitle: String? = null,
    val overview: String? = null,
    val provider: String,
    /** When a movie is released, or a series starts. */
    @SerialName("released_at") val releasedAt: Long? = null,
    val title: String,
    val year: Long? = null,
)

@Serializable
data class SearchResults(
    val episodes: List<EpisodeHit> = emptyList(),
    val movies: List<MovieSummary> = emptyList(),
    val series: List<SeriesSummary> = emptyList(),
)

@Serializable
data class SearchSeries(
    /** The episodes to find, by item ID. */
    val episodes: List<Long> = emptyList(),
)

@Serializable
data class SeriesDetail(
    /**
     * When an episode last got its first file, Unix seconds. Other versions of
     * one it had don't count. None without files.
     */
    @SerialName("added_at") val addedAt: Long? = null,
    /** Artwork kinds available from `/api/artwork/{id}/{kind}`: poster, backdrop. */
    val artwork: List<String> = emptyList(),
    val counts: StateCounts,
    val genres: List<String> = emptyList(),
    val id: Long,
    @SerialName("library_id") val libraryId: Long,
    /** Available, unplayed episodes whose first file arrived in the last 7 days. */
    @SerialName("new_episodes") val newEpisodes: Long,
    @SerialName("next_airing") val nextAiring: EpisodeRef? = null,
    /** `continuing`, `ended` or `cancelled`. */
    @SerialName("series_status") val seriesStatus: String? = null,
    val title: String,
    val year: Long? = null,
    @SerialName("external_ids") val externalIds: List<ExternalId> = emptyList(),
    val locations: List<Location> = emptyList(),
    /** Fields metadata refreshes never overwrite. */
    @SerialName("locked_fields") val lockedFields: List<String> = emptyList(),
    /** The view filenames are numbered in, if set; otherwise the default first. */
    @SerialName("match_view") val matchView: String? = null,
    /** Which episodes it monitors; changing it sets every episode again. */
    @SerialName("monitor_mode") val monitorMode: MonitorMode,
    val overview: String? = null,
    @SerialName("primary_provider") val primaryProvider: String? = null,
    @SerialName("quality_profile_id") val qualityProfileId: Long? = null,
    @SerialName("quality_profiles") val qualityProfiles: List<QualityProfile> = emptyList(),
    @SerialName("refresh_error") val refreshError: String? = null,
    @SerialName("refreshed_at") val refreshedAt: Long? = null,
    /** The current user's view, or the default ordering. */
    @SerialName("selected_view") val selectedView: String? = null,
    val views: List<View> = emptyList(),
    /** The playlist wanted follows (`playlist:<id>`), or none for all episodes. */
    @SerialName("wanted_follows") val wantedFollows: String? = null,
)

@Serializable
data class SeriesSummary(
    /**
     * When an episode last got its first file, Unix seconds. Other versions of
     * one it had don't count. None without files.
     */
    @SerialName("added_at") val addedAt: Long? = null,
    /** Artwork kinds available from `/api/artwork/{id}/{kind}`: poster, backdrop. */
    val artwork: List<String> = emptyList(),
    val counts: StateCounts,
    val genres: List<String> = emptyList(),
    val id: Long,
    @SerialName("library_id") val libraryId: Long,
    /** Available, unplayed episodes whose first file arrived in the last 7 days. */
    @SerialName("new_episodes") val newEpisodes: Long,
    @SerialName("next_airing") val nextAiring: EpisodeRef? = null,
    /** `continuing`, `ended` or `cancelled`. */
    @SerialName("series_status") val seriesStatus: String? = null,
    val title: String,
    val year: Long? = null,
)

@Serializable
data class ServerInfo(
    /** Offer "Send feedback" (`POST /me/feedback`); an admin can turn it off. */
    val feedback: Boolean = false,
    /** Apps may offer "Continue as guest" (`POST /auth/device/guest`). */
    @SerialName("guest_access") val guestAccess: Boolean = false,
    /**
     * From before each app had its own version, and always 0.0.0: apps read
     * their own entry in `min_app_versions`.
     */
    @SerialName("min_app_version") val minAppVersion: String,
    /** Apps older than their entry should ask to be updated. */
    @SerialName("min_app_versions") val minAppVersions: MinAppVersions,
    /**
     * What to call this server: `CABINET_SERVER_NAME`, else as set in Manage →
     * General, else "Media Cabinet".
     */
    val name: String,
    /**
     * The address people reach this server at, when an admin has set one. An
     * app connected some other way (an address on the home network) may
     * offer it.
     */
    @SerialName("public_url") val publicUrl: String? = null,
    /** Show the calendar; an admin can hide it for everyone. */
    @SerialName("show_calendar") val showCalendar: Boolean = false,
    val version: String,
)

@Serializable
data class ServerSettings(
    /** People can send feedback to the developers of Media Cabinet. */
    val feedback: Boolean = false,
    /** Shown at the top of the page to everyone signed in. */
    val motd: String? = null,
    @SerialName("motd_changed_at") val motdChangedAt: Long? = null,
    @SerialName("motd_tone") val motdTone: MotdTone,
    /** What apps and browser tabs call this server. */
    val name: String,
    /** `CABINET_SERVER_NAME` is set, so the name is read-only. */
    @SerialName("name_from_env") val nameFromEnv: Boolean = false,
    /**
     * The first-run setup at `/onboard` is finished or skipped. Until then the
     * web app takes admins there.
     */
    val onboarded: Boolean = false,
    /**
     * The address people reach this server at, for links it makes: sign-in
     * redirects, pairing and the URLs to paste into other apps. `None` goes
     * by the address each request came to.
     */
    @SerialName("public_url") val publicUrl: String? = null,
    /** `CABINET_PUBLIC_URL` is set, so the address is read-only. */
    @SerialName("public_url_from_env") val publicUrlFromEnv: Boolean = false,
    /** The address this request came to, to suggest. */
    @SerialName("request_url") val requestUrl: String,
    /** The calendar, and Home's week of airings, are shown. */
    @SerialName("show_calendar") val showCalendar: Boolean = false,
    /** Preview frames for scrubbing are made in the background. */
    val trickplay: Boolean = false,
)

/** What to change; `None` leaves a setting as it is, and blank text clears it. */
@Serializable
data class ServerSettingsChanges(
    /** Install updates on their own; needs the updater. */
    @SerialName("auto_update") val autoUpdate: Boolean? = null,
    /** The hour (0 to 23, server time) the two-hour window for them starts. */
    @SerialName("auto_update_hour") val autoUpdateHour: Long? = null,
    /**
     * Let people send feedback to the developers of Media Cabinet. Off, nothing is
     * sent or fetched.
     */
    val feedback: Boolean? = null,
    /** Blank for no banner. */
    val motd: String? = null,
    @SerialName("motd_tone") val motdTone: MotdTone? = null,
    /** Blank for "Media Cabinet". */
    val name: String? = null,
    /** The setup at `/onboard` is finished or skipped, so admins aren't sent there. */
    val onboarded: Boolean? = null,
    /** Like `https://media.example.com`; blank to go by each request's address. */
    @SerialName("public_url") val publicUrl: String? = null,
    /** Show the calendar, and Home's week of airings, to everyone. */
    @SerialName("show_calendar") val showCalendar: Boolean? = null,
    /** Make preview frames for scrubbing in the background. */
    val trickplay: Boolean? = null,
)

@Serializable
data class SetMonitor(
    val monitored: Boolean = false,
)

@Serializable
data class SetPlayed(
    /** For a series: only these of its episodes. */
    val episodes: List<Long>? = null,
    val played: Boolean = false,
    /** For a series: only this season (an ordering season's ID). */
    @SerialName("season_id") val seasonId: Long? = null,
)

@Serializable
data class SetView(
    /** `ordering:<id>` or `playlist:<id>` of this series. */
    val view: String,
)

@Serializable
data class SettingOption(
    val label: String,
    val value: String,
)

/** Sign-in providers and the password switch, for Manage → Users. */
@Serializable
data class SignInSettings(
    /** A provider's redirect URL is this plus `{key}/callback`. */
    @SerialName("callback_base") val callbackBase: String,
    /** Whether people may continue as a guest. */
    @SerialName("guest_access") val guestAccess: Boolean = false,
    /** `CABINET_GUEST_ACCESS` is set, so the switch is read-only. */
    @SerialName("guest_access_from_env") val guestAccessFromEnv: Boolean = false,
    /** Guests there are now. */
    val guests: Long,
    @SerialName("password_sign_in") val passwordSignIn: Boolean = false,
    /** `CABINET_PASSWORD_SIGN_IN` is set, so the switch is read-only. */
    @SerialName("password_sign_in_from_env") val passwordSignInFromEnv: Boolean = false,
    val providers: List<ProviderView> = emptyList(),
)

/** One series in Sonarr's "Custom List" format. */
@Serializable
data class SonarrListItem(
    val imdbId: String? = null,
    val title: String,
    val tmdbId: Long? = null,
    val tvdbId: Long? = null,
)

/** The file's video and the audio track playing. */
@Serializable
data class Source(
    @SerialName("audio_channels") val audioChannels: Long? = null,
    @SerialName("audio_codec") val audioCodec: String? = null,
    @SerialName("audio_language") val audioLanguage: String? = null,
    val container: String? = null,
    @SerialName("hdr_format") val hdrFormat: String? = null,
    val height: Long? = null,
    @SerialName("video_codec") val videoCodec: String? = null,
    val width: Long? = null,
)

@Serializable
data class StateCounts(
    /** Out, with no file. */
    val absent: Long,
    /** Had a file, now missing. */
    val offline: Long,
    /** Have a present file. */
    val present: Long,
    val total: Long,
    /** No date yet, with no file. */
    val unannounced: Long,
    /** Not out yet, with no file. */
    val upcoming: Long,
    val wanted: Long,
)

@Serializable
data class StatusChange(
    val status: UserStatus,
)

/** What the last probe found in a file, as stored, with the sidecars next to it. */
@Serializable
data class StoredProbe(
    /** ffprobe's format name, e.g. `matroska,webm`. */
    val container: String? = null,
    @SerialName("duration_seconds") val durationSeconds: Double? = null,
    @SerialName("file_id") val fileId: Long,
    @SerialName("probe_error") val probeError: String? = null,
    /** Null until probed; reset when the content changes. */
    @SerialName("probed_at") val probedAt: Long? = null,
    val sidecars: List<StoredSidecar> = emptyList(),
    /** In the file's own order. */
    val streams: List<StoredStream> = emptyList(),
)

@Serializable
data class StoredSidecar(
    val id: Long,
    @SerialName("is_forced") val isForced: Boolean = false,
    @SerialName("is_hearing_impaired") val isHearingImpaired: Boolean = false,
    /** `subtitle`, `nfo` or `artwork`. */
    val kind: String,
    val language: String? = null,
    /** `root` (next to the video) or `cache`. */
    val location: String,
    @SerialName("relative_path") val relativePath: String,
)

@Serializable
data class StoredStream(
    /** Bits per second. */
    val bitrate: Long? = null,
    val channels: Long? = null,
    val codec: String? = null,
    @SerialName("hdr_format") val hdrFormat: String? = null,
    val height: Long? = null,
    val index: Long,
    @SerialName("is_default") val isDefault: Boolean = false,
    @SerialName("is_forced") val isForced: Boolean = false,
    /** `video`, `audio` or `subtitle`. */
    val kind: String,
    val language: String? = null,
    val width: Long? = null,
)

/** How a stream is sent, for admins. */
@Serializable
data class StreamDetail(
    val address: String? = null,
    /** What the server sent over the last half minute, in kbit/s. */
    @SerialName("bitrate_kbps") val bitrateKbps: Double? = null,
    /** From this network (or an address that couldn't be told). */
    val local: Boolean = false,
    val mode: Mode,
    /** What an HLS stream carries. */
    val output: StreamOutput? = null,
    /** Why it isn't played directly. */
    val reasons: List<String> = emptyList(),
    val source: Source,
    /** How ffmpeg is doing, when remuxing or transcoding. */
    val transcode: StreamStats? = null,
)

/** What an HLS stream is made of, for the player to show beside the source. */
@Serializable
data class StreamOutput(
    /** Set when the audio is converted. */
    @SerialName("audio_bitrate_kbps") val audioBitrateKbps: Int? = null,
    @SerialName("audio_channels") val audioChannels: Long? = null,
    /**
     * The audio codec sent: the track's own when copied, otherwise `eac3`,
     * `ac3` or `aac`.
     */
    @SerialName("audio_codec") val audioCodec: String? = null,
    /** A picture subtitle drawn onto the video. */
    @SerialName("burned_subtitle") val burnedSubtitle: Boolean = false,
    /** The video is decoded on the GPU. */
    @SerialName("gpu_decode") val gpuDecode: Boolean = false,
    /** The height the video is encoded at; the file's own when copied. */
    val height: Long? = null,
    /** The length of the first segments, when shorter. */
    @SerialName("initial_segment_seconds") val initialSegmentSeconds: Int? = null,
    /** The encoder's bitrate ceiling, in kbit/s. */
    @SerialName("max_bitrate_kbps") val maxBitrateKbps: Int? = null,
    @SerialName("segment_seconds") val segmentSeconds: Int,
    val tonemap: Boolean = false,
    /** What tone-maps: `libplacebo` (on the GPU), `tonemapx` or `zscale`. */
    val tonemapper: String? = null,
    /** The video codec sent: the file's own when copied, otherwise `h264`. */
    @SerialName("video_codec") val videoCodec: String? = null,
    /** The H.264 encoder (`libx264`, `h264_nvenc`…); none when the video is copied. */
    @SerialName("video_encoder") val videoEncoder: String? = null,
    /** The width the video is encoded at; the file's own when copied. */
    val width: Long? = null,
)

/** How a session's ffmpeg job is doing, for the player's stats. */
@Serializable
data class StreamStats(
    /** The output's average bitrate so far, from the segments written, in kbit/s. */
    @SerialName("bitrate_kbps") val bitrateKbps: Double? = null,
    /** The ffmpeg command line, for admins. */
    val command: String? = null,
    /** How much of the stream is written, in the stream's time. */
    @SerialName("converted_seconds") val convertedSeconds: Double,
    /** ffmpeg reached the end of the file. */
    val finished: Boolean = false,
    /** How long ffmpeg took to write its first segment. */
    @SerialName("first_segment_seconds") val firstSegmentSeconds: Double? = null,
    /** Frames written per second. */
    val fps: Double? = null,
    /** The end of ffmpeg's error log, for admins. */
    val log: String? = null,
    @SerialName("running_seconds") val runningSeconds: Double,
    /** The highest segment the player has asked for. */
    @SerialName("segments_requested") val segmentsRequested: Long,
    @SerialName("segments_written") val segmentsWritten: Long,
    /** ffmpeg's speed as a multiple of real time; above 1 keeps ahead. */
    val speed: Double? = null,
    /** Paused for being far enough ahead of the player. */
    val throttled: Boolean = false,
)

/** A subtitle to import with its video. */
@Serializable
data class SubtitleChoice(
    val forced: Boolean? = null,
    @SerialName("hearing_impaired") val hearingImpaired: Boolean? = null,
    /** ISO 639-2/B (`eng`); none when it isn't known. */
    val language: String? = null,
    /** Absolute path of the subtitle on the server. */
    val path: String,
)

@Serializable
data class SubtitleDelay(
    /**
     * How much later to show them than the file has them, up to ten minutes;
     * earlier when negative. 0 forgets it.
     */
    @SerialName("delay_ms") val delayMs: Long,
    @SerialName("file_id") val fileId: Long,
    /** `stream:<index>` or `sidecar:<id>`. */
    val subtitle: String,
)

/** A language a subtitle can be named with. */
@Serializable
data class SubtitleLanguage(
    /** ISO 639-2/B. */
    val code: String,
    val name: String,
)

@Serializable
data class SubtitleSource(
    /**
     * How much later the user wants them than the file has them, in
     * milliseconds; earlier when negative. Burned ones are drawn that much
     * later already.
     */
    @SerialName("delay_ms") val delayMs: Long,
    val forced: Boolean = false,
    @SerialName("hearing_impaired") val hearingImpaired: Boolean = false,
    /** `stream:<index>` or `sidecar:<id>`. */
    val id: String,
    val language: String? = null,
    /**
     * WebVTT, timed as the file: take off `offset_seconds` for the stream's
     * time, and add `delay_ms`. None when burned into the video.
     */
    val url: String? = null,
)

@Serializable
data class SubtitleTrack(
    val codec: String? = null,
    val external: Boolean = false,
    val forced: Boolean = false,
    @SerialName("hearing_impaired") val hearingImpaired: Boolean = false,
    /** `stream:<index>` or `sidecar:<id>`. */
    val id: String,
    val language: String? = null,
    /** Text subtitles are sent as WebVTT; picture ones (PGS, DVD) are burned in. */
    val text: Boolean = false,
)

@Serializable
data class Tags(
    /** Who sets them, e.g. `animefillerlist`. Replaces that source's tags only. */
    val source: String,
    val tags: List<String> = emptyList(),
)

@Serializable
data class TaskDetail(
    val cancellable: Boolean = false,
    val error: String? = null,
    @SerialName("finished_at") val finishedAt: Long? = null,
    val id: Long,
    /**
     * `scan`, `metadata_refresh`, `thumbnails`, `artwork`, `inbox` or
     * `transcode_benchmark`.
     */
    val kind: String,
    @SerialName("library_id") val libraryId: Long? = null,
    /** The library it works on, or its root's. */
    @SerialName("library_name") val libraryName: String? = null,
    /** While it has a place in the runner, including while it waits for its turn. */
    val progress: TaskProgress? = null,
    @SerialName("requested_at") val requestedAt: Long,
    @SerialName("root_id") val rootId: Long? = null,
    @SerialName("root_path") val rootPath: String? = null,
    @SerialName("started_at") val startedAt: Long? = null,
    /** `queued`, `running`, `ok`, `failed` or `cancelled`. */
    val state: String,
    /** What asked for it: `added`, `manual`, `scheduled` or `watch`. */
    val trigger: String,
    val log: List<TaskLogLine> = emptyList(),
    /** What it did, per kind. `failures` lists what went wrong, when there's a list. */
    val outcome: JsonObject? = null,
)

@Serializable
data class TaskLogLine(
    val at: Long,
    val fields: JsonObject? = null,
    /** `info`, `warn` or `error`. */
    val level: String,
    val message: String,
)

@Serializable
data class TaskPage(
    /** Newest first. */
    val finished: List<TaskSummary> = emptyList(),
    /** There are more finished tasks than `limit`. */
    @SerialName("has_more") val hasMore: Boolean = false,
    /** Queued and running, newest first. */
    val open: List<TaskSummary> = emptyList(),
)

@Serializable
data class TaskProgress(
    /** Asked to stop, and will at the next item. */
    val cancelling: Boolean = false,
    val done: Long,
    /** The kind's own step name; empty before the first update. */
    val phase: String,
    /** Zero while unknown. */
    val total: Long,
)

@Serializable
data class TaskSummary(
    val cancellable: Boolean = false,
    val error: String? = null,
    @SerialName("finished_at") val finishedAt: Long? = null,
    val id: Long,
    /**
     * `scan`, `metadata_refresh`, `thumbnails`, `artwork`, `inbox` or
     * `transcode_benchmark`.
     */
    val kind: String,
    @SerialName("library_id") val libraryId: Long? = null,
    /** The library it works on, or its root's. */
    @SerialName("library_name") val libraryName: String? = null,
    /** While it has a place in the runner, including while it waits for its turn. */
    val progress: TaskProgress? = null,
    @SerialName("requested_at") val requestedAt: Long,
    @SerialName("root_id") val rootId: Long? = null,
    @SerialName("root_path") val rootPath: String? = null,
    @SerialName("started_at") val startedAt: Long? = null,
    /** `queued`, `running`, `ok`, `failed` or `cancelled`. */
    val state: String,
    /** What asked for it: `added`, `manual`, `scheduled` or `watch`. */
    val trigger: String,
)

@Serializable
data class TasksRequested(
    /** How many folders or libraries it was asked of. */
    val requested: Long,
)

@Serializable
data class TemplateCheck(
    /** What's wrong, when it isn't valid. */
    val error: String? = null,
    /**
     * Files placed by the template as a new item, when valid: the library's own when
     * asked for and it has any, samples otherwise.
     */
    val examples: List<LayoutExample> = emptyList(),
    val pieces: List<TemplatePiece> = emptyList(),
    /** The examples are the library's own files. */
    @SerialName("real_files") val realFiles: Boolean = false,
    /** The normalised template, when valid. */
    val template: String? = null,
    val valid: Boolean = false,
)

@Serializable
data class TemplatePiece(
    val role: TemplateRole,
    val text: String,
)

/**
 * How a piece of a template is shown: grouping levels, the item folder, levels
 * below it, or a `/` separator.
 */
@Serializable
@JvmInline
value class TemplateRole(val value: String) {
    companion object {
        val Grouping = TemplateRole("grouping")
        val Item = TemplateRole("item")
        val Below = TemplateRole("below")
        val Separator = TemplateRole("separator")
    }
}

/** What came back from a test sign-in. Nothing was saved. */
@Serializable
data class TestReport(
    /** Every claim's name, from the ID token and userinfo. */
    val claims: List<String> = emptyList(),
    val email: String? = null,
    @SerialName("email_verified") val emailVerified: Boolean = false,
    /** As granted, if the provider said. */
    @SerialName("granted_scopes") val grantedScopes: String? = null,
    /** Missing when the groups claim wasn't there. */
    val groups: List<String>? = null,
    /** The name a new user would get. */
    val name: String? = null,
    val notes: List<Note> = emptyList(),
    /** What a real sign-in would have done with this account. */
    val outcome: String? = null,
    val provider: String,
    /** As asked for. */
    val scopes: String,
    val subject: String? = null,
)

@Serializable
data class TestResult(
    val error: String? = null,
    val ok: Boolean = false,
)

@Serializable
data class TestStarted(
    /** Open this in a new window; it ends by handing over the report's token. */
    val url: String,
)

@Serializable
data class ThumbnailsStarted(
    /** False when it has to wait: another of this library's is running or queued. */
    val started: Boolean = false,
)

/** A series or movie at the metadata provider a file might be. */
@Serializable
data class TitleCandidate(
    /** 0–1. */
    val confidence: Double,
    val overview: String? = null,
    @SerialName("provider_id") val providerId: String,
    val reason: String,
    /** With the year, if the provider has one. */
    val title: String,
    /** Its page at the provider. */
    val url: String? = null,
)

@Serializable
data class TitleRequest(
    /** The library it was asked for from. */
    @SerialName("asked_library_id") val askedLibraryId: Long? = null,
    val comments: Long,
    @SerialName("created_at") val createdAt: Long,
    @SerialName("decided_at") val decidedAt: Long? = null,
    @SerialName("decided_by") val decidedBy: String? = null,
    @SerialName("decline_reason") val declineReason: String? = null,
    val id: Long,
    /** The title in a library, if it's in one. */
    @SerialName("item_id") val itemId: Long? = null,
    val kind: RequestKind,
    @SerialName("library_id") val libraryId: Long? = null,
    /** The viewer is the one who asked. */
    val mine: Boolean = false,
    /** How many of the movie or episodes asked for are here, of `total`. */
    val present: Long,
    @SerialName("provider_id") val providerId: String? = null,
    /** Who asked first, of those who still want it. Only admins and themselves see it. */
    @SerialName("requested_by") val requestedBy: String? = null,
    val scope: RequestScope? = null,
    val season: Long? = null,
    val state: RequestState,
    val title: String,
    val total: Long,
    /** The viewer is one of them. */
    val voted: Boolean = false,
    /** How many people want it, whoever asked included. */
    val votes: Long,
    val year: Long? = null,
)

@Serializable
data class Transcoding(
    /** The H.264 encoder: `libx264`, `h264_nvenc`, `h264_vaapi` or `h264_qsv`. */
    val encoder: String,
    /** Found by trying each, as none is picked. */
    @SerialName("encoder_auto") val encoderAuto: Boolean = false,
    /** The encoder for people: `NVIDIA (NVENC)`, `Software (x264)`. */
    @SerialName("encoder_name") val encoderName: String,
    /** The GPU libplacebo runs on. */
    val gpu: String? = null,
    /** Codecs of HDR video decoded on the GPU: `h264`, `hevc`, `av1`, `vp9`. */
    @SerialName("gpu_decode") val gpuDecode: List<String> = emptyList(),
    /** Speeds measured, best preset first within each kind of file. */
    val measurements: List<Measurement> = emptyList(),
    /** The measuring under way or waiting for its turn, if any. */
    val running: Run? = null,
    /** What's picked, and what can be. */
    val settings: TranscodingSettings,
    /** The multiple of real time a conversion needs to be offered. */
    @SerialName("sustained_speed") val sustainedSpeed: Double,
    /** What tone-maps HDR: `libplacebo` (on the GPU), `tonemapx` or `zscale`. */
    val tonemapper: String,
    /**
     * Kinds of file in the library not measured with this hardware yet:
     * `4K HDR`, `1080p`.
     */
    val unmeasured: List<String> = emptyList(),
)

/** What to change; `None` leaves it as it is. */
@Serializable
data class TranscodingChanges(
    /** `auto`, `none`, `nvenc`, `qsv`, `vaapi` or `vaapi:<device>`. */
    val encoder: String? = null,
    @SerialName("gpu_decode") val gpuDecode: Boolean? = null,
    /** `auto`, `libplacebo`, `tonemapx` or `zscale`. */
    val tonemapper: String? = null,
)

/** What's picked in Manage, or set by the environment. */
@Serializable
data class TranscodingSettings(
    /** `auto`, `none`, `nvenc`, `qsv` or `vaapi:<device>`. */
    val encoder: String,
    /** `CABINET_HWACCEL` is set, so the encoder is read-only. */
    @SerialName("encoder_from_env") val encoderFromEnv: Boolean = false,
    @SerialName("encoder_options") val encoderOptions: List<SettingOption> = emptyList(),
    /**
     * Decode HDR video on the GPU where a test shows it can, when tone
     * mapping there.
     */
    @SerialName("gpu_decode") val gpuDecode: Boolean = false,
    /** `auto`, `libplacebo`, `tonemapx` or `zscale`. */
    val tonemapper: String,
    /** `CABINET_TONEMAP` is set, so the tone mapper is read-only. */
    @SerialName("tonemapper_from_env") val tonemapperFromEnv: Boolean = false,
    @SerialName("tonemapper_options") val tonemapperOptions: List<SettingOption> = emptyList(),
)

@Serializable
@JvmInline
value class TransferMode(val value: String) {
    companion object {
        val Hardlink = TransferMode("hardlink")
        val Copy = TransferMode("copy")
        val Move = TransferMode("move")
    }
}

/** A file's preview frames, for players. */
@Serializable
data class Trickplay(
    /**
     * Frames across and down a sheet. Frame `i` is on sheet `i / (columns × rows)`,
     * in column `i % columns` and row `(i % (columns × rows)) / columns`.
     */
    val columns: Long,
    val frames: Long,
    val height: Long,
    /**
     * A frame every this many seconds. Frame `i` is the keyframe nearest to
     * `i × interval` on the player's timeline, so for time `t` show frame
     * `round(t / interval)`, at most `frames - 1`.
     */
    @SerialName("interval_seconds") val intervalSeconds: Double,
    val rows: Long,
    /** Where sheet `{n}` is, counting from 0. Changes when the frames are made again. */
    val url: String,
    /** One frame's size in pixels. */
    val width: Long,
)

@Serializable
data class UpdateOutcome(
    val error: String? = null,
    @SerialName("finished_at") val finishedAt: Long,
    val from: String? = null,
    /** The last lines the new container logged, when it failed. */
    val logs: List<String> = emptyList(),
    val result: UpdateResult,
    @SerialName("started_at") val startedAt: Long,
    val to: String? = null,
)

@Serializable
@JvmInline
value class UpdateResult(val value: String) {
    companion object {
        val Updated = UpdateResult("updated")
        val UpToDate = UpdateResult("up_to_date")
        val RolledBack = UpdateResult("rolled_back")
        val Failed = UpdateResult("failed")
    }
}

@Serializable
data class UpdateRoot(
    /** The same for the part below that folder. */
    @SerialName("inherit_file") val inheritFile: Boolean? = null,
    /**
     * True takes the part up to the series or movie folder from the library; false keeps
     * the current one as the folder's own. Read-only folders always keep their own.
     */
    @SerialName("inherit_top") val inheritTop: Boolean? = null,
    /** The folder's own layout: a part that differs from the library's becomes an override. */
    @SerialName("layout_template") val layoutTemplate: String? = null,
    /** Media Cabinet never writes here. Turning it off makes the root writable. */
    @SerialName("read_only") val readOnly: Boolean? = null,
)

@Serializable
@JvmInline
value class UpdaterState(val value: String) {
    companion object {
        val Idle = UpdaterState("idle")
        val Pulling = UpdaterState("pulling")
        val Replacing = UpdaterState("replacing")
        val WaitingForHealth = UpdaterState("waiting_for_health")
        val RollingBack = UpdaterState("rolling_back")
    }
}

/** `GET /v1/status`. */
@Serializable
data class UpdaterStatus(
    /** The last update since the updater started. */
    val last: UpdateOutcome? = null,
    /** Why it can't update right now, in words for an admin. */
    val problem: String? = null,
    val state: UpdaterState,
    /** The container it updates, when it found exactly one. */
    val target: UpdaterTarget? = null,
    /** The updater's own version. */
    val version: String,
)

@Serializable
data class UpdaterTarget(
    /** The container's name. */
    val container: String,
    /** Its image without the tag, such as `ghcr.io/mediacabinet/mediacabinet`. */
    val image: String,
    /** The tag is an exact version, so it never gets anything newer. */
    val pinned: Boolean = false,
    /** The tag it runs, which is what updating pulls. */
    val tag: String,
    /** The running image's version, from its label. */
    val version: String? = null,
)

@Serializable
data class UpdaterView(
    /** Why it can't be reached, when it can't. */
    val error: String? = null,
    /**
     * The updater is an older version than this server. It doesn't update
     * itself, so it's updated like any container.
     */
    val outdated: Boolean = false,
    val status: UpdaterStatus? = null,
)

@Serializable
data class UpdatesView(
    /** Updates install on their own in a window. */
    @SerialName("auto_update") val autoUpdate: Boolean = false,
    /** The hour the two-hour window starts, in the server's time. */
    @SerialName("auto_update_hour") val autoUpdateHour: Long,
    /** `CABINET_UPDATE_CHECK=false` turns checking GitHub off. */
    @SerialName("check_enabled") val checkEnabled: Boolean = false,
    /** Why the last check failed. */
    @SerialName("check_error") val checkError: String? = null,
    /** When GitHub was last asked; `None` before the first check. */
    @SerialName("checked_at") val checkedAt: Long? = null,
    /** This server's version. */
    val current: String,
    val install: Install,
    /**
     * The newest release the container's tag gets, which Update now installs.
     * `None` without the updater, or when the tag gets nothing newer.
     */
    val installable: String? = null,
    /** Releases newer than this one, newest first, with what changed. */
    val newer: List<Release> = emptyList(),
    /** The time on the server now, like `14:05`, as the window goes by it. */
    @SerialName("server_time") val serverTime: String,
    /** `None` when no updater is set up. */
    val updater: UpdaterView? = null,
    /** Streams playing now, which an update stops. */
    val watching: Long,
)

@Serializable
data class User(
    @SerialName("created_at") val createdAt: Long,
    val email: String? = null,
    val id: Long,
    /** Hides what the user watches from other users, not from admins. */
    val incognito: Boolean = false,
    val name: String,
    val role: Role,
    val status: UserStatus,
)

@Serializable
data class UserRef(
    val id: Long,
    val name: String,
)

/** Whether a user may use the app. */
@Serializable
@JvmInline
value class UserStatus(val value: String) {
    companion object {
        val Active = UserStatus("active")
        val Pending = UserStatus("pending")
        val Disabled = UserStatus("disabled")
    }
}

@Serializable
data class UserUpdate(
    /** Empty to remove it. */
    val email: String? = null,
    val name: String? = null,
    /** Sets a new password, signing the user out everywhere. */
    val password: String? = null,
    /** `admin` or `user`. */
    val role: Role? = null,
)

/** A file of the item, with what's in it. */
@Serializable
data class Version(
    val audio: List<AudioTrack> = emptyList(),
    /** In order; empty unless the file has two or more. */
    val chapters: List<Chapter> = emptyList(),
    /** `mp4`, `webm`, `mkv`, or ffprobe's own name for anything else. */
    val container: String? = null,
    @SerialName("duration_seconds") val durationSeconds: Double? = null,
    @SerialName("file_id") val fileId: Long,
    @SerialName("file_name") val fileName: String,
    @SerialName("hdr_format") val hdrFormat: String? = null,
    val height: Long? = null,
    val size: Long,
    val subtitles: List<SubtitleTrack> = emptyList(),
    /** Preview frames for scrubbing; none until they're made. */
    val trickplay: Trickplay? = null,
    @SerialName("video_codec") val videoCodec: String? = null,
    @SerialName("video_stream") val videoStream: Long? = null,
    val width: Long? = null,
)

@Serializable
data class View(
    /** `ordering:<id>` or `playlist:<id>`. */
    val id: String,
    @SerialName("is_default") val isDefault: Boolean = false,
    /** Ordering kind (`aired`, `dvd`, `absolute`, `story`, `custom`) or `playlist`. */
    val kind: String,
    val name: String,
    /** Playlists: visible to every user. */
    val shared: Boolean = false,
    /** Where it comes from: a provider (`tmdb`), `user`, or `smart`/`manual` for playlists. */
    val source: String,
)

@Serializable
data class WantedItem(
    /** What external tools report about getting it (stale ones included, flagged). */
    val acquisitions: List<Acquisition> = emptyList(),
    @SerialName("airs_at") val airsAt: Long? = null,
    @SerialName("airs_time_known") val airsTimeKnown: Boolean = false,
    /** Height of the best present file (upgrades), and the cutoff it must reach. */
    @SerialName("best_height") val bestHeight: Long? = null,
    @SerialName("cutoff_height") val cutoffHeight: Long? = null,
    /** Provider IDs, so acquisition tools can look the item up. */
    @SerialName("external_ids") val externalIds: List<List<String>> = emptyList(),
    @SerialName("item_id") val itemId: Long,
    /** `episode` or `movie`. */
    val kind: String,
    /** The library of the movie or the episode's series. */
    @SerialName("library_id") val libraryId: Long,
    /** Number in the series' default ordering. */
    val number: EpisodeNumber? = null,
    val presence: Presence,
    @SerialName("quality_profile") val qualityProfile: String? = null,
    /** `absent`, `offline` or `upgrade`. */
    val reason: String,
    val release: ReleaseState,
    @SerialName("series_id") val seriesId: Long? = null,
    @SerialName("series_title") val seriesTitle: String? = null,
    val title: String,
)

@Serializable
data class WantedPage(
    val items: List<WantedItem> = emptyList(),
    val total: Long,
)

@Serializable
data class WatchState(
    @SerialName("last_played_at") val lastPlayedAt: Long? = null,
    val played: Boolean = false,
    @SerialName("position_seconds") val positionSeconds: Double,
)

/** How much was watched lately, by everyone together. */
@Serializable
data class WatchStats(
    /** The days up to now that this covers. */
    val days: Long,
    /** Series and movies watched; a series once, however many episodes. */
    val titles: Long,
    /** Users who watched something. */
    val users: Long,
    /** Time spent watching, without pauses. */
    @SerialName("watched_seconds") val watchedSeconds: Long,
)

@Serializable
data class Webhook(
    @SerialName("created_at") val createdAt: Long,
    /** The last event delivered. */
    val cursor: Long,
    val enabled: Boolean = false,
    /** Event types delivered; empty means all. */
    @SerialName("event_types") val eventTypes: List<String> = emptyList(),
    val failures: Long,
    val id: Long,
    @SerialName("last_delivered_at") val lastDeliveredAt: Long? = null,
    @SerialName("last_error") val lastError: String? = null,
    val name: String,
    @SerialName("next_attempt_at") val nextAttemptAt: Long,
    /** Events waiting to be delivered. */
    val pending: Long,
    val url: String,
)

@Serializable
data class WebhookInput(
    val enabled: Boolean? = null,
    @SerialName("event_types") val eventTypes: List<String>? = null,
    /** Start from the oldest kept event instead of now (create only). */
    @SerialName("from_start") val fromStart: Boolean? = null,
    val name: String? = null,
    val url: String? = null,
)

@Serializable
data class WebhookReceived(
    /** Roots rescanned because the payload named paths in them. */
    val rescanning: List<Long> = emptyList(),
)
