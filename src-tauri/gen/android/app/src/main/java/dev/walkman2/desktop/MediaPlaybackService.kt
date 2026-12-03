package dev.walkman2.desktop

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder
import org.json.JSONObject

/**
 * Dernier état envoyé par l'interface (titre, artiste, lecture, position).
 * Il est lu à la fois par la notification et par la MediaSession : l'écran
 * verrouillé affiche donc le bon morceau, même application en veille.
 */
object MediaSnapshot {
    var title: String = "Walkman II"
    var artist: String = ""
    var album: String = ""
    var playing: Boolean = false
    var position: Double = 0.0
    var duration: Double = 0.0

    fun load(json: String) {
        try {
            val data = JSONObject(json)
            title = data.optString("title", "Walkman II")
            artist = data.optString("artist", "")
            album = data.optString("album", "")
            playing = data.optBoolean("playing", false)
            position = data.optDouble("position", 0.0)
            duration = data.optDouble("duration", 0.0)
        } catch (_: Exception) {
        }
    }
}

/**
 * Passerelle vers la WebView : les boutons de l'écran verrouillé appellent
 * `window.walkmanMediaCommand("next")`, traitée par l'interface Rust/Yew.
 */
object MediaBridge {
    @Volatile
    var webView: android.webkit.WebView? = null

    private val pending = java.util.ArrayDeque<String>()

    /** L'interface est prête : on rejoue les commandes reçues avant elle. */
    fun attach(view: android.webkit.WebView) {
        webView = view
        synchronized(pending) {
            while (pending.isNotEmpty()) send(pending.removeFirst())
        }
    }

    fun command(command: String) {
        if (webView == null) {
            synchronized(pending) { pending.addLast(command) }
            return
        }
        send(command)
    }

    private fun send(command: String) {
        val view = webView ?: return
        val quoted = JSONObject.quote(command)
        view.post {
            try {
                view.evaluateJavascript(
                    "window.walkmanMediaCommand && window.walkmanMediaCommand($quoted);",
                    null,
                )
            } catch (_: Exception) {
            }
        }
    }
}

/** Boutons de la notification : ils restent dans l'application, sans l'ouvrir. */
class MediaActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        intent.getStringExtra("command")?.let { MediaBridge.command(it) }
    }
}

/**
 * Service de lecture en avant-plan : c'est lui qui garde la MediaSession
 * active quand l'écran est verrouillé et que l'application passe en veille.
 */
class MediaPlaybackService : Service() {
    companion object {
        private const val CHANNEL_ID = "walkman-playback"
        private const val NOTIFICATION_ID = 42

        var instance: MediaPlaybackService? = null

        fun ensure(context: Context) {
            if (instance != null) return
            val intent = Intent(context, MediaPlaybackService::class.java)
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (_: Exception) {
            }
        }
    }

    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        instance = this
        createChannel()

        val media = MediaSession(this, "WalkmanII")
        media.setFlags(
            MediaSession.FLAG_HANDLES_MEDIA_BUTTONS or
                MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS,
        )
        media.setCallback(object : MediaSession.Callback() {
            override fun onPlay() = MediaBridge.command("play")
            override fun onPause() = MediaBridge.command("pause")
            override fun onSkipToNext() = MediaBridge.command("next")
            override fun onSkipToPrevious() = MediaBridge.command("prev")
            override fun onFastForward() = MediaBridge.command("forward")
            override fun onRewind() = MediaBridge.command("rewind")
            override fun onSeekTo(pos: Long) {
                MediaBridge.command("seek:" + (pos / 1000.0))
            }
        })
        media.isActive = true
        session = media

        startInForeground()
        refresh()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        refresh()
        return START_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        session?.isActive = false
        session?.release()
        session = null
        instance = null
        super.onDestroy()
    }

    /** Met à jour la MediaSession et la notification depuis MediaSnapshot. */
    fun refresh() {
        val media = session ?: return
        val state = if (MediaSnapshot.playing) {
            PlaybackState.STATE_PLAYING
        } else {
            PlaybackState.STATE_PAUSED
        }
        val playback = PlaybackState.Builder()
            .setActions(
                PlaybackState.ACTION_PLAY or
                    PlaybackState.ACTION_PAUSE or
                    PlaybackState.ACTION_PLAY_PAUSE or
                    PlaybackState.ACTION_SKIP_TO_NEXT or
                    PlaybackState.ACTION_SKIP_TO_PREVIOUS or
                    PlaybackState.ACTION_FAST_FORWARD or
                    PlaybackState.ACTION_REWIND or
                    PlaybackState.ACTION_SEEK_TO,
            )
            .setState(
                state,
                (MediaSnapshot.position * 1000.0).toLong(),
                if (MediaSnapshot.playing) 1f else 0f,
            )
            .build()
        media.setPlaybackState(playback)

        val metadata = MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, MediaSnapshot.title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, MediaSnapshot.artist)
            .putString(MediaMetadata.METADATA_KEY_ALBUM, MediaSnapshot.album)
            .putLong(
                MediaMetadata.METADATA_KEY_DURATION,
                (MediaSnapshot.duration * 1000.0).toLong(),
            )
            .build()
        media.setMetadata(metadata)

        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.notify(NOTIFICATION_ID, buildNotification())
    }

    private fun startInForeground() {
        val notification = buildNotification()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK,
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun buildNotification(): Notification {
        val open = Intent(this, MainActivity::class.java)
            .setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val openFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val content = PendingIntent.getActivity(this, 0, open, openFlags)

        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }

        builder
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(MediaSnapshot.title)
            .setContentText(
                if (MediaSnapshot.artist.isEmpty()) {
                    MediaSnapshot.album
                } else {
                    "${MediaSnapshot.artist} — ${MediaSnapshot.album}"
                },
            )
            .setContentIntent(content)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setShowWhen(false)
            .setOnlyAlertOnce(true)
            .setOngoing(MediaSnapshot.playing)
            .addAction(action(android.R.drawable.ic_media_previous, "Précédent", "prev"))
            .addAction(action(android.R.drawable.ic_media_rew, "Retour 10 s", "rewind"))
            .addAction(
                action(
                    if (MediaSnapshot.playing) {
                        android.R.drawable.ic_media_pause
                    } else {
                        android.R.drawable.ic_media_play
                    },
                    if (MediaSnapshot.playing) "Pause" else "Lecture",
                    "toggle",
                ),
            )
            .addAction(action(android.R.drawable.ic_media_ff, "Avance 10 s", "forward"))
            .addAction(action(android.R.drawable.ic_media_next, "Suivant", "next"))

        if (MediaSnapshot.duration > 0.0) {
            val percent = (MediaSnapshot.position / MediaSnapshot.duration * 1000.0)
                .toInt()
                .coerceIn(0, 1000)
            builder.setProgress(1000, percent, false)
        }

        val style = Notification.MediaStyle().setShowActionsInCompactView(0, 1, 2, 3)
        session?.let { style.setMediaSession(it.sessionToken) }
        builder.setStyle(style)
        return builder.build()
    }

    private fun action(icon: Int, title: String, command: String): Notification.Action {
        val intent = Intent(this, MediaActionReceiver::class.java)
            .setAction(command)
            .putExtra("command", command)
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val pending = PendingIntent.getBroadcast(this, command.hashCode(), intent, flags)
        return Notification.Action.Builder(Icon.createWithResource(this, icon), title, pending)
            .build()
    }

    private fun createChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (manager.getNotificationChannel(CHANNEL_ID) != null) return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Lecture",
            NotificationManager.IMPORTANCE_LOW,
        )
        channel.description = "Commandes de lecture Walkman II"
        channel.setShowBadge(false)
        channel.lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        manager.createNotificationChannel(channel)
    }
}
