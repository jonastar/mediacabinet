package tv.mediacabinet.core.playback

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.ForwardingSimpleBasePlayer
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

/**
 * The player as the system sees it, for a media session: headset, Bluetooth and
 * Assistant controls, and the buttons of the picture-in-picture window.
 *
 * Seeks go through the playback session, which knows where the stream starts in
 * the file and starts a new stream past what's converted. Only playing, pausing
 * and seeking are offered: there's one item, so nothing is next or previous, and
 * other apps can't change what plays.
 */
@OptIn(UnstableApi::class)
class SystemPlayer(private val session: PlaybackSession) : ForwardingSimpleBasePlayer(session.player) {
    override fun getState(): State {
        val state = super.getState()
        val commands = state.availableCommands.buildUpon().removeAll(*HIDDEN).build()
        return state.buildUpon().setAvailableCommands(commands).build()
    }

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        val inStream = if (positionMs == C.TIME_UNSET) {
            0.0
        } else {
            positionMs / 1000.0
        }
        session.seekInStream(inStream)
        return Futures.immediateVoidFuture()
    }

    private companion object {
        val HIDDEN = intArrayOf(
            Player.COMMAND_SEEK_TO_NEXT,
            Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_MEDIA_ITEM,
            Player.COMMAND_SET_MEDIA_ITEM,
            Player.COMMAND_CHANGE_MEDIA_ITEMS,
            Player.COMMAND_SET_SHUFFLE_MODE,
            Player.COMMAND_SET_REPEAT_MODE,
            Player.COMMAND_SET_SPEED_AND_PITCH,
            Player.COMMAND_SET_TRACK_SELECTION_PARAMETERS,
            Player.COMMAND_SET_PLAYLIST_METADATA,
            Player.COMMAND_STOP,
        )
    }
}

/** A picture-in-picture window's shape, as width to height. */
data class Aspect(val width: Int, val height: Int)

/**
 * The shape of the picture-in-picture window for a video this size, in display
 * pixels. Android refuses shapes wider than 2.39:1 or taller than 1:2.39, so
 * wider films get the widest it allows. None until the size is known.
 */
fun pictureInPictureAspect(width: Int, height: Int): Aspect? {
    if (width <= 0 || height <= 0) {
        return null
    }
    val ratio = width.toDouble() / height
    return when {
        ratio > MAX_ASPECT -> Aspect(239, 100)
        ratio < 1 / MAX_ASPECT -> Aspect(100, 239)
        else -> Aspect(width, height)
    }
}

private const val MAX_ASPECT = 2.39
