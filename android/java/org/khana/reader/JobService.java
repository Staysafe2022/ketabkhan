package org.khana.reader;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;

/**
 * While an MP3 or a translated PDF is being made (hours for a book), the phone stays awake (not the
 * screen) and Android keeps the app running: a foreground service with a partial wake lock, as the
 * Mac app holds an IOKit power assertion. It ends itself when the Rust core has no job running, after
 * taking the finished files into Download.
 */
public final class JobService extends Service {
    private static final String CHANNEL = "jobs";
    private static final long CHECK_MS = 3000;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private PowerManager.WakeLock lock;

    static void start(Context ctx) {
        ctx.startForegroundService(new Intent(ctx, JobService.class));
    }

    @Override
    public void onCreate() {
        super.onCreate();
        NotificationManager nm = getSystemService(NotificationManager.class);
        NotificationChannel ch = new NotificationChannel(CHANNEL, "ساختن MP3 و PDF", NotificationManager.IMPORTANCE_LOW);
        ch.setLockscreenVisibility(Notification.VISIBILITY_PRIVATE);
        ch.setShowBadge(false);
        nm.createNotificationChannel(ch);
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE);
        Notification n = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setContentTitle("کتاب‌خوان")
                .setContentText("در حال ساختن فایل صوتی یا PDF…")
                .setContentIntent(open)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setOngoing(true)
                .build();
        // («special use»: a job can take longer than the 6 hours Android 15 and newer allow a data-sync
        // or media-processing service)
        if (Build.VERSION.SDK_INT >= 34) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        else startForeground(1, n);
        lock = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "khana:job");
        // The foreground job owns this lock until onDestroy, including after the screen turns off.
        lock.acquire();
        MainActivity.setKeepScreenOn(true);
        handler.postDelayed(this::check, CHECK_MS);
    }

    private void check() {
        new Thread(() -> {
            tellBattery();
            tellHeat();
            if (!Server.isLocked()) Exporter.drain(this);
            if (Native.busy()) {
                MainActivity.setKeepScreenOn(true);
                handler.postDelayed(this::check, CHECK_MS);
            } else {
                if (!Server.isLocked()) Exporter.drain(this);
                // (1.29 deep check: asked again on the main thread; a job started in between kept its service)
                handler.post(() -> { if (Native.busy()) handler.postDelayed(this::check, CHECK_MS); else stopSelf(); });
            }
        }, "khana-job-check").start();
    }

    /** The battery's state for the core: a long job waits while it is at 20 % or less and not charging (tts::wait_for_power). */
    private void tellBattery() {
        try {
            Intent b = registerReceiver(null, new android.content.IntentFilter(Intent.ACTION_BATTERY_CHANGED));
            if (b == null) return;
            int level = b.getIntExtra(android.os.BatteryManager.EXTRA_LEVEL, -1), scale = b.getIntExtra(android.os.BatteryManager.EXTRA_SCALE, 100);
            if (level < 0 || scale <= 0) return;
            boolean charging = b.getIntExtra(android.os.BatteryManager.EXTRA_PLUGGED, 0) != 0;
            Native.handle(Native.utf8("POST"), Native.utf8("/api/power"), Native.utf8("percent=" + (100 * level / scale) + "&charging=" + (charging ? 1 : 0)),
                    Native.token(), Native.utf8("{}"));
        } catch (Throwable e) {
            // (no battery state: the job goes on)
        }
    }

    /** Refresh thermal state for an hours-long export even when its Activity is stopped. */
    private void tellHeat() {
        if (Build.VERSION.SDK_INT < 29) return;
        try {
            PowerManager pm = getSystemService(PowerManager.class);
            int status = pm.getCurrentThermalStatus();
            int level = status >= 4 ? 3 : status == 3 ? 2 : status == 2 ? 1 : 0;
            Native.handle(Native.utf8("POST"), Native.utf8("/api/heat"),
                    Native.utf8("level=" + level), Native.token(), Native.utf8("{}"));
        } catch (Throwable ignored) {
            // Keep the last known state if this Android device has no thermal service.
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        return START_NOT_STICKY;
    }

    /** 1.29: Khana closed by the owner (swiped away): the file being made is not finished in the background (the owner's wish). */
    @Override
    public void onTaskRemoved(Intent root) {
        stopSelf();
        Closed.endSoon();
    }

    @Override
    public void onDestroy() {
        handler.removeCallbacksAndMessages(null);
        MainActivity.setKeepScreenOn(false);
        if (lock != null && lock.isHeld()) lock.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
