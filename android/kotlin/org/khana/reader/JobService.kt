package org.khana.reader

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import java.util.concurrent.Executors

/**
 * While an MP3 or a translated PDF is being made (hours for a book), the phone stays awake (not the
 * screen) and Android keeps the app running: a foreground service with a partial wake lock, as the
 * Mac app holds an IOKit power assertion. It ends itself when the Rust core has no job running, after
 * taking the finished files into Download.
 */
internal class JobService : Service() {
    private val handler = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor()
    private var lock: PowerManager.WakeLock? = null
    // (the number Android gave the last start received)
    private var startReceived = 0
    @Volatile private var over = false

    override fun onCreate() {
        super.onCreate()
        val ch = NotificationChannel(CHANNEL, "ساختن MP3 و PDF", NotificationManager.IMPORTANCE_LOW)
        ch.lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        ch.setShowBadge(false)
        getSystemService(NotificationManager::class.java).createNotificationChannel(ch)
        goForeground()
        // Bounded wake lock, refreshed while the job remains active, released in onDestroy.
        lock = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "khana:job").also {
            it.setReferenceCounted(false)
            it.acquire(WAKE_MS)
        }
        MainActivity.drawPages(MainActivity.MAKING_A_FILE, true)
        handler.postDelayed(::check, CHECK_MS)
    }

    /** The job's notification: every start that came with startForegroundService must get this call. */
    private fun goForeground() {
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE)
        val n = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle("کتاب‌خوان")
            .setContentText("در حال ساختن فایل صوتی یا PDF…")
            .setContentIntent(open)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setOngoing(true)
            .build()
        // («special use»: a job can take longer than the 6 hours Android 15 and newer allow a data-sync
        // or media-processing service)
        if (Build.VERSION.SDK_INT >= 34) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        else startForeground(1, n)
    }

    /** Ends the service, unless another start is on its way to it (as in ReadService): then the check goes on. */
    private fun end() {
        if (!stopSelfResult(startReceived) && !over) handler.postDelayed(::check, CHECK_MS)
    }

    private fun check() {
        if (over) return
        try {
            worker.execute {
                if (over) return@execute
                tellBattery()
                tellHeat()
                val locked = Server.isLocked()
                if (!locked) Exporter.drain(this)
                if (Native.busy()) {
                    if (!over) {
                        lock?.acquire(WAKE_MS)
                        MainActivity.setKeepScreenOn(!locked)
                        handler.postDelayed(::check, CHECK_MS)
                    }
                } else {
                    if (!Server.isLocked()) Exporter.drain(this)
                    // (1.29 deep check: asked again on the main thread; a job started in between kept its service)
                    handler.post { if (!over && Native.busy()) handler.postDelayed(::check, CHECK_MS) else end() }
                }
            }
        } catch (_: RuntimeException) { }
    }

    /** The battery's state for the core: a long job waits while it is at 20 % or less and not charging (tts::wait_for_power). */
    private fun tellBattery() {
        try {
            val b = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)) ?: return
            val level = b.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
            val scale = b.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
            if (level < 0 || scale <= 0) return
            val charging = b.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0
            val body = Native.utf8("{}")
            try {
                Native.withToken { tok ->
                    Native.send("POST", "/api/power", "percent=${100 * level / scale}&charging=${if (charging) 1 else 0}", tok, body)?.fill(0)
                }
            } finally {
                body.fill(0)
            }
        } catch (_: Throwable) {
            // (no battery state: the job goes on)
        }
    }

    /** Refresh thermal state for an hours-long export even when its Activity is stopped. */
    private fun tellHeat() {
        if (Build.VERSION.SDK_INT < 29) return
        try {
            val status = getSystemService(PowerManager::class.java).currentThermalStatus
            val body = Native.utf8("{}")
            try {
                Native.withToken { tok ->
                    Native.send("POST", "/api/heat", "level=${MainActivity.heatLevel(status)}", tok, body)?.fill(0)
                }
            } finally {
                body.fill(0)
            }
        } catch (_: Throwable) {
            // Keep the last known state if this Android device has no thermal service.
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startReceived = startId
        goForeground()
        return START_NOT_STICKY
    }

    /** 1.29: Khana closed by the owner (swiped away): the file being made is not finished in the background (the owner's wish). */
    override fun onTaskRemoved(root: Intent?) {
        end()
        Closed.endSoon()
    }

    override fun onDestroy() {
        over = true
        handler.removeCallbacksAndMessages(null)
        worker.shutdownNow()
        MainActivity.setKeepScreenOn(false)
        MainActivity.drawPages(MainActivity.MAKING_A_FILE, false)
        lock?.let { if (it.isHeld) it.release() }
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        private const val CHANNEL = "jobs"
        private const val CHECK_MS = 3000L
        private const val WAKE_MS = 60L * 60 * 1000L

        fun start(ctx: Context) {
            ctx.startForegroundService(Intent(ctx, JobService::class.java))
        }
    }
}
