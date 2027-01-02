package org.khana.reader

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaPlayer
import android.media.audiofx.LoudnessEnhancer
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import java.io.File
import java.io.FileInputStream
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.max
import kotlin.math.min
import org.json.JSONObject

/** Offline native playback of saved MP3/WAV library files with screen-off support and zero metadata/path leaks.
 *  The player is used on the main thread, and a stop or a lock ends it at once from the server's threads: so whatever touches
 *  the player or its state is @Synchronized (a player that is used after its release takes the app down). */
internal class AudioFileService : Service() {
    private val ui = Handler(Looper.getMainLooper())
    private var player: MediaPlayer? = null
    private var loudnessFx: LoudnessEnhancer? = null
    // (the number Android gave the last start received here)
    private var startReceived = 0
    private var wake: PowerManager.WakeLock? = null
    private lateinit var focus: AudioFocusRequest
    private lateinit var media: MediaSession
    private lateinit var manager: AudioManager
    private var noisy: BroadcastReceiver? = null
    private var currentName = ""
    private var paused = false
    private var prepared = false
    private var durationMs = 0
    private var resumeOnFocusGain = false
    private var duckScale = 1f
    private var sleepFade = 1f
    private var lastActivityMs = 0L

    // Only while playing: on a paused player, setPlaybackParams with a speed would start it. A paused file gets
    // the speed when it goes on.
    @Synchronized
    private fun applySpeed() {
        val p = player ?: return
        if (!prepared) return
        try {
            if (paused || !p.isPlaying) return
            p.playbackParams = p.playbackParams.setSpeed(wantedSpeed).setPitch(1f)
        } catch (_: RuntimeException) { }
    }

    override fun onCreate() {
        super.onCreate()
        live = this
        val channel = NotificationChannel(CHANNEL, "پخش فایل صوتی", NotificationManager.IMPORTANCE_LOW)
        channel.lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        channel.setShowBadge(false)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)

        manager = getSystemService(AudioManager::class.java)
        focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(attributes())
            .setWillPauseWhenDucked(false)
            .setOnAudioFocusChangeListener({ change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                        duckScale = 0.25f
                        applyVolume()
                    }
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> if (player != null && !paused) {
                        resumeOnFocusGain = true
                        setPaused(true, false)
                    }
                    AudioManager.AUDIOFOCUS_GAIN -> {
                        duckScale = 1f
                        applyVolume()
                        if (resumeOnFocusGain) {
                            resumeOnFocusGain = false
                            setPaused(false)
                        }
                    }
                    AudioManager.AUDIOFOCUS_LOSS -> {
                        resumeOnFocusGain = false
                        duckScale = 1f
                        applyVolume()
                        setPaused(true)
                    }
                }
            }, ui).build()

        media = MediaSession(this, "khana-audio")
        media.setCallback(object : MediaSession.Callback() {
            override fun onPause() = setPaused(true)
            override fun onPlay() = setPaused(false)
            override fun onStop() = stop()
            override fun onSeekTo(pos: Long) = seekTo(pos.coerceIn(0L, Int.MAX_VALUE.toLong()).toInt())
        })
        media.isActive = true

        goForeground()

        wake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "khana:audio").also { it.setReferenceCounted(false) }
        val unplugged = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) = setPaused(true)
        }
        noisy = unplugged
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY), RECEIVER_NOT_EXPORTED)
        else registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
        ui.postDelayed(guardTick, 1000L)
    }

    private fun attributes(): AudioAttributes {
        val b = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        if (Build.VERSION.SDK_INT >= 29) b.setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_NONE)
        return b.build()
    }

    private val guardTick = object : Runnable {
        override fun run() {
            if (live !== this@AudioFileService) return
            tickGuard()
            ui.postDelayed(this, 1000L)
        }
    }

    @Synchronized
    private fun tickGuard() {
        if (Server.isLocked()) {
            end()
        } else if (player != null && !paused && prepared) {
            if (sleepAt > 0L) {
                val left = sleepAt - SystemClock.elapsedRealtime()
                if (left <= 0L) {
                    sleepAt = 0L
                    sleepFade = 1f
                    setPaused(true)
                    return
                } else if (left < 15_000L) {
                    sleepFade = max(0.05f, left / 15_000f)
                    applyVolume()
                }
            }
            holdWake()
            updatePlaybackState()
            val now = SystemClock.elapsedRealtime()
            if (now - lastActivityMs >= 25_000L) {
                lastActivityMs = now
                activityWorker.execute {
                    try { Native.withToken { tok -> Native.send("POST", "/api/activity", "", tok, null)?.fill(0) } } catch (_: Throwable) { }
                }
            }
        }
    }

    private fun holdWake() {
        wake?.let { if (!it.isHeld) it.acquire(60L * 60 * 1000) }
    }

    private fun letWake() {
        wake?.let { if (it.isHeld) it.release() }
    }

    private fun notification(isPaused: Boolean): Notification {
        val open = PendingIntent.getActivity(this, 0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE)
        val toggle = PendingIntent.getService(this, 20,
            Intent(this, AudioFileService::class.java).setAction(if (isPaused) "resume" else "pause"),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val stop = PendingIntent.getService(this, 21,
            Intent(this, AudioFileService::class.java).setAction("stop"), PendingIntent.FLAG_IMMUTABLE)
        val stateText = if (isPaused) "پخش مکث شده" else "در حال پخش فایل صوتی"
        // Privacy: never put filename or book title in lockscreen or notification shade
        val publicVersion = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle("کتاب‌خوان")
            .setContentText(stateText)
            .build()
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle("کتاب‌خوان")
            .setContentText(stateText)
            .setContentIntent(open)
            .setOngoing(!isPaused)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(publicVersion)
            .addAction(Notification.Action.Builder(
                Icon.createWithResource(this, if (isPaused) android.R.drawable.ic_media_play else android.R.drawable.ic_media_pause),
                if (isPaused) "ادامه" else "مکث", toggle).build())
            .addAction(Notification.Action.Builder(
                Icon.createWithResource(this, android.R.drawable.ic_menu_close_clear_cancel), "توقف", stop).build())
            .setStyle(Notification.MediaStyle().setMediaSession(media.sessionToken).setShowActionsInCompactView(0, 1))
            .build()
    }

    @Synchronized
    private fun updatePlaybackState() {
        var pos = 0
        try {
            if (prepared) pos = max(0, player?.currentPosition ?: 0)
        } catch (_: IllegalStateException) { }
        media.setPlaybackState(PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_STOP or PlaybackState.ACTION_SEEK_TO)
            .setState(if (paused) PlaybackState.STATE_PAUSED else PlaybackState.STATE_PLAYING, pos.toLong(), if (paused) 0f else wantedSpeed)
            .build())
    }

    /** The sound file's notification: every start that came with startForegroundService must get this call. */
    private fun goForeground() {
        val n = notification(false)
        if (Build.VERSION.SDK_INT >= 29) startForeground(3, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        else startForeground(3, n)
    }

    /** Ends the playing, and the service with it, unless another start is on its way to it (as in ReadService). */
    private fun end() {
        releasePlayer()
        stopSelf(startReceived)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startReceived = startId
        if (intent?.action == "start") goForeground()
        // (a file asked for, and stopped again before it got here, is not played)
        if (intent != null && intent.getIntExtra("turn", turn.get()) != turn.get()) {
            end()
            return START_NOT_STICKY
        }
        when (intent?.action) {
            "stop" -> end()
            "pause" -> setPaused(true)
            "resume" -> setPaused(false)
            "start" -> {
                val expectedTurn = intent.getIntExtra("turn", -1)
                val name = takePendingName(expectedTurn)
                if (Server.isLocked()) end() else startFile(name)
            }
        }
        // (a button of the notification, pressed just as the file ended)
        if (player == null) end()
        return START_NOT_STICKY
    }

    @Synchronized
    private fun applyVolume() {
        val v = duckScale * sleepFade
        try { player?.setVolume(v, v) } catch (_: IllegalStateException) { }
    }

    @Synchronized
    private fun applyLoudness() {
        val p = player ?: return
        if (!prepared) return
        try {
            if (loudnessEnabled) {
                val fx = loudnessFx ?: LoudnessEnhancer(p.audioSessionId).also { loudnessFx = it }
                fx.setTargetGain(450)
                fx.enabled = true
            } else {
                loudnessFx?.enabled = false
            }
        } catch (_: Throwable) {
        }
    }

    private fun giveUp(error: String) {
        lastError = error
        end()
    }

    @Synchronized
    private fun startFile(name: String?) {
        releasePlayer()
        try {
            val target = resolveLibraryFile(this, name) ?: return giveUp("فایل پیدا نشد.")
            if (manager.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return giveUp("دسترسی به خروجی صدا ممکن نشد.")
            currentName = name.orEmpty()
            val mp = MediaPlayer()
            player = mp
            mp.setAudioAttributes(attributes())
            FileInputStream(target).use { mp.setDataSource(it.fd) }
            mp.setOnPreparedListener { p -> isReady(p) }
            mp.setOnCompletionListener { p -> if (p === player) end() }
            mp.setOnErrorListener { p, _, _ ->
                if (p === player) giveUp("پخش این فایل صوتی ممکن نشد.")
                true
            }
            mp.prepareAsync()
        } catch (_: Exception) {
            giveUp("پخش این فایل صوتی ممکن نشد.")
        }
    }

    /** The file is ready: it plays, unless it was stopped, paused or locked away meanwhile. */
    @Synchronized
    private fun isReady(p: MediaPlayer) {
        if (p !== player) return
        prepared = true
        durationMs = max(0, p.duration)
        if (Server.isLocked()) {
            end()
            return
        }
        if (paused) return
        holdWake()
        p.start()
        applySpeed()
        applyVolume()
        applyLoudness()
        getSystemService(NotificationManager::class.java).notify(3, notification(false))
        updatePlaybackState()
    }

    @Synchronized
    private fun setPaused(pauseNow: Boolean, abandonFocus: Boolean = true) {
        val p = player ?: return
        if (abandonFocus) resumeOnFocusGain = false
        if (!pauseNow && Server.isLocked()) {
            end()
            return
        }
        if (!pauseNow && manager.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return
        paused = pauseNow
        try {
            if (prepared) {
                if (paused && p.isPlaying) p.pause()
                else if (!paused && !p.isPlaying) {
                    p.start()
                    applySpeed()
                    applyVolume()
                }
            }
        } catch (_: IllegalStateException) { }
        if (paused) {
            letWake()
            if (abandonFocus) manager.abandonAudioFocusRequest(focus)
        } else holdWake()
        getSystemService(NotificationManager::class.java).notify(3, notification(paused))
        updatePlaybackState()
    }

    @Synchronized
    private fun seekTo(ms: Int) {
        val p = player ?: return
        if (!prepared || Server.isLocked()) return
        try {
            p.seekTo(max(0, if (durationMs > 0) min(ms, durationMs) else ms))
            updatePlaybackState()
        } catch (_: IllegalStateException) { }
    }

    @Synchronized
    private fun releasePlayer() {
        val mp = player
        player = null
        try { loudnessFx?.release() } catch (_: Throwable) { }
        loudnessFx = null
        prepared = false
        paused = false
        resumeOnFocusGain = false
        duckScale = 1f
        sleepFade = 1f
        sleepAt = 0L
        currentName = ""
        durationMs = 0
        if (mp != null) {
            try { if (mp.isPlaying) mp.stop() } catch (_: IllegalStateException) { }
            try { mp.release() } catch (_: RuntimeException) { }
        }
        letWake()
        if (::focus.isInitialized) manager.abandonAudioFocusRequest(focus)
    }

    /** What plays now, for the page (nothing is added when nothing does). */
    @Synchronized
    private fun describe(out: JSONObject) {
        val p = player ?: return
        var pos = 0
        var dur = durationMs
        try {
            if (prepared) {
                pos = max(0, p.currentPosition)
                dur = max(dur, p.duration)
            }
        } catch (_: IllegalStateException) { }
        val sleepLeftMs = if (sleepAt > 0L) max(0L, sleepAt - SystemClock.elapsedRealtime()) else 0L
        out.put("active", true).put("name", currentName).put("paused", paused).put("positionMs", pos)
            .put("durationMs", max(0, dur)).put("speed", wantedSpeed.toDouble())
            .put("loudness", loudnessEnabled).put("sleepLeftMs", sleepLeftMs)
    }

    override fun onDestroy() {
        ui.removeCallbacksAndMessages(null)
        releasePlayer()
        noisy?.let { try { unregisterReceiver(it) } catch (_: IllegalArgumentException) { } }
        noisy = null
        try {
            media.isActive = false
            media.release()
        } catch (_: RuntimeException) { }
        if (live === this) live = null
        super.onDestroy()
    }

    override fun onTaskRemoved(root: Intent?) {
        end()
        Closed.endSoon()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        private const val CHANNEL = "audio_library"
        @Volatile private var live: AudioFileService? = null
        // (goes up with each stop: a start asked for before it is void)
        private val turn = AtomicInteger()
        @Volatile private var lastError = ""
        // listening speed, 0.5-2.5; MediaPlayer keeps the pitch while it changes the speed
        @Volatile private var wantedSpeed = 1f
        @Volatile private var loudnessEnabled = false
        @Volatile private var sleepAt = 0L
        // In-process handoff so library filenames never cross Binder IPC to system_server.
        private val pendingLock = Any()
        private var pendingTurn = -1
        private var pendingName: String? = null
        private val activityWorker = Executors.newSingleThreadExecutor()

        private fun takePendingName(expectedTurn: Int): String? = synchronized(pendingLock) {
            if (pendingTurn != expectedTurn) null
            else pendingName.also { pendingName = null; pendingTurn = -1 }
        }

        fun start(context: Context, name: String, speed: Float) {
            wantedSpeed = clampSpeed(speed)
            lastError = ""
            ReadService.stop()
            val t = turn.incrementAndGet()
            synchronized(pendingLock) {
                pendingTurn = t
                pendingName = name
            }
            context.startForegroundService(Intent(context, AudioFileService::class.java).setAction("start").putExtra("turn", t))
        }

        /** Stops the playing, at once; its service then ends itself on the main thread. */
        fun stop() {
            val stoppedTurn = turn.incrementAndGet()
            synchronized(pendingLock) {
                pendingName = null
                pendingTurn = -1
            }
            val s = live ?: return
            s.releasePlayer()
            s.ui.post { if (turn.get() == stoppedTurn) s.end() }
        }

        fun stopIfPlaying(name: String?) {
            val s = live ?: return
            if (name != null && synchronized(s) { s.currentName } == name) stop()
        }

        fun pause(value: Boolean) {
            live?.let { s -> s.ui.post { s.setPaused(value) } }
        }

        fun speed(value: Float) {
            wantedSpeed = clampSpeed(value)
            live?.let { s -> s.ui.post { s.applySpeed(); s.updatePlaybackState() } }
        }

        private fun clampSpeed(v: Float): Float = if (v.isNaN()) 1f else v.coerceIn(0.5f, 2.5f)

        fun seek(ms: Int) {
            live?.let { s -> s.ui.post { s.seekTo(ms) } }
        }

        fun skipBy(deltaMs: Int) {
            live?.let { s ->
                s.ui.post {
                    synchronized(s) {
                        val p = s.player ?: return@post
                        if (!s.prepared) return@post
                        val cur = try { p.currentPosition } catch (_: IllegalStateException) { 0 }
                        s.seekTo(cur + deltaMs)
                    }
                }
            }
        }

        fun setLoudness(enabled: Boolean) {
            loudnessEnabled = enabled
            live?.let { s -> s.ui.post { s.applyLoudness() } }
        }

        fun isLoudness(): Boolean = loudnessEnabled

        fun setSleep(seconds: Long) {
            sleepAt = if (seconds > 0L) SystemClock.elapsedRealtime() + min(seconds, 24L * 3600L) * 1000L else 0L
            live?.let { s -> s.ui.post { synchronized(s) { s.sleepFade = 1f; s.applyVolume() } } }
        }

        fun status(): String {
            val out = JSONObject().put("active", false).put("error", lastError)
            live?.describe(out)
            return out.toString()
        }

        private fun resolveLibraryFile(ctx: Context, name: String?): File? {
            if (name.isNullOrEmpty() || name.length > 200 || name.contains("/") || name.contains("\\") || name.startsWith(".")) return null
            if (!name.endsWith(".mp3") && !name.endsWith(".wav")) return null
            val dir = File(ctx.filesDir, "saved").canonicalFile
            val target = File(dir, name).canonicalFile
            return target.takeIf { it.path.startsWith(dir.path + File.separator) && it.isFile }
        }
    }
}
