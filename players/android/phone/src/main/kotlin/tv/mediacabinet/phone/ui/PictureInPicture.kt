package tv.mediacabinet.phone.ui

import android.app.PictureInPictureParams
import android.content.pm.PackageManager
import android.graphics.Rect
import android.os.Build
import android.util.Rational
import androidx.activity.ComponentActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.activity.compose.LocalActivity
import androidx.core.app.PictureInPictureModeChangedInfo
import androidx.core.util.Consumer
import tv.mediacabinet.core.playback.Aspect

/** Whether the activity shows in a picture-in-picture window now. */
@Composable
fun inPictureInPicture(): Boolean {
    val activity = LocalActivity.current as ComponentActivity
    var inWindow by remember { mutableStateOf(activity.isInPictureInPictureMode) }
    DisposableEffect(activity) {
        val listener = Consumer<PictureInPictureModeChangedInfo> {
            inWindow = it.isInPictureInPictureMode
        }
        activity.addOnPictureInPictureModeChangedListener(listener)
        onDispose {
            activity.removeOnPictureInPictureModeChangedListener(listener)
        }
    }
    return inWindow
}

/**
 * Leaving the app while a video plays keeps it playing in a small window. On
 * Android 12 and later the system moves it there itself; before that the
 * activity asks when the person leaves. Not while paused, and not once the
 * player closes. The media session gives the window its play and pause button.
 */
@Composable
fun PictureInPicture(playing: Boolean, aspect: Aspect?, video: Rect?) {
    val activity = LocalActivity.current as ComponentActivity
    val supported = remember(activity) {
        activity.packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)
    }
    if (!supported) {
        return
    }
    val params = remember(playing, aspect, video) {
        pictureInPictureParams(playing, aspect, video)
    }
    val current by rememberUpdatedState(params)
    val canEnter by rememberUpdatedState(playing)
    DisposableEffect(playing, aspect, video) {
        activity.setPictureInPictureParams(params)
        onDispose {}
    }
    DisposableEffect(activity) {
        // Android 11 and earlier: there's no automatic entry, so ask on the way out.
        val leaving = Runnable {
            if (canEnter && Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
                runCatching { activity.enterPictureInPictureMode(current) }
            }
        }
        activity.addOnUserLeaveHintListener(leaving)
        onDispose {
            activity.removeOnUserLeaveHintListener(leaving)
            activity.setPictureInPictureParams(pictureInPictureParams(false, null, null))
        }
    }
}

private fun pictureInPictureParams(playing: Boolean, aspect: Aspect?, video: Rect?): PictureInPictureParams {
    val builder = PictureInPictureParams.Builder()
    if (aspect != null) {
        builder.setAspectRatio(Rational(aspect.width, aspect.height))
    }
    if (video != null && !video.isEmpty) {
        // Where the picture is, so the window grows out of it smoothly.
        builder.setSourceRectHint(video)
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        builder.setAutoEnterEnabled(playing)
        // Video looks better cut than stretched while the window is resized.
        builder.setSeamlessResizeEnabled(false)
    }
    return builder.build()
}
