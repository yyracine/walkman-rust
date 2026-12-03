package dev.walkman2.desktop

import android.webkit.JavascriptInterface

/**
 * Pont exposé à l'interface sous le nom `window.WalkmanNative`.
 * Il reçoit l'état de lecture et le transmet à la MediaSession Android.
 */
class WalkmanNative(private val activity: MainActivity) {
    @JavascriptInterface
    fun update(json: String) {
        MediaSnapshot.load(json)
        activity.runOnUiThread {
            if (MediaSnapshot.playing) {
                MediaPlaybackService.ensure(activity)
            }
            MediaPlaybackService.instance?.refresh()
        }
    }

    @JavascriptInterface
    fun clear() {
        activity.runOnUiThread {
            MediaPlaybackService.instance?.refresh()
        }
    }
}
