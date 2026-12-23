package org.khana.reader

import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock

/** 1.29: when the owner closes Khana (swipes it away in the app overview) while it reads aloud or makes a file, its process ends:
 *  no reading, no file-making and no work of the core go on in the background, the wake lock is let go, and the open book's
 *  text leaves memory with the process. The services' own clean-up runs first. */
internal object Closed {
    private var ending = false

    @Synchronized
    fun endSoon() {
        if (ending) return
        ending = true
        // (1.29 deep check: a copy being written to a place the reader chose is finished first, up to a minute, so it is not left
        // cut short)
        val h = Handler(Looper.getMainLooper())
        val until = SystemClock.uptimeMillis() + 60_000
        h.postDelayed(object : Runnable {
            override fun run() {
                if (Exporter.WRITING.get() > 0 && SystemClock.uptimeMillis() < until) {
                    h.postDelayed(this, 200)
                    return
                }
                try {
                    Native.send("POST", "/api/close", "", Native.token(), null)
                    Native.shutdown()
                } catch (_: Throwable) { }
                Process.killProcess(Process.myPid())
            }
        }, 400)
    }
}
