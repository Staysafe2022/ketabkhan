package org.khana.reader

import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock

/** 1.29: when the owner closes Khana (swipes it away in the app overview) while it reads aloud or makes a file, its process ends:
 *  no reading, no file-making and no work of the core go on in the background, the wake lock is let go, and the open book's
 *  text leaves memory with the process. The services' own clean-up runs first. */
internal object Closed {
    private val main = Handler(Looper.getMainLooper())
    private var ending = false
    private var generation = 0
    private var pending: Runnable? = null

    /** Cancels a scheduled process kill if the user reopened the app before the grace window elapsed. */
    @Synchronized
    fun cancel() {
        generation++
        ending = false
        pending?.let { main.removeCallbacks(it) }
        pending = null
    }

    @Synchronized
    fun endSoon() {
        if (ending) return
        ending = true
        val gen = ++generation
        // (1.29 deep check: a copy being written to a place the reader chose is finished first, up to a minute, so it is not left
        // cut short)
        val until = SystemClock.uptimeMillis() + 60_000
        val task = object : Runnable {
            override fun run() {
                synchronized(this@Closed) {
                    if (!ending || generation != gen) return
                }
                if (Exporter.WRITING.get() > 0 && SystemClock.uptimeMillis() < until) {
                    main.postDelayed(this, 200)
                    return
                }
                AudioFileService.stop()
                Thread({
                    synchronized(this@Closed) {
                        if (!ending || generation != gen) return@Thread
                    }
                    try {
                        Native.withToken { tok ->
                            Native.send("POST", "/api/close", "", tok, null)?.fill(0)
                        }
                        Native.shutdown()
                    } catch (_: Throwable) { }
                    synchronized(this@Closed) {
                        if (!ending || generation != gen) return@Thread
                    }
                    Process.killProcess(Process.myPid())
                }, "khana-close").start()
            }
        }
        pending = task
        main.postDelayed(task, 400)
    }
}
