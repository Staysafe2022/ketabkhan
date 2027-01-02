package org.khana.reader.ui

import android.content.Context
import android.os.Handler
import android.os.Looper
import java.net.URLEncoder
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import org.json.JSONObject
import org.khana.reader.AudioFileService
import org.khana.reader.Exporter
import org.khana.reader.JobService
import org.khana.reader.MainActivity
import org.khana.reader.Native
import org.khana.reader.Opened
import org.khana.reader.ReadService
import org.khana.reader.Server

/**
 * Direct in-process Kotlin <-> Rust JNI client for the native Android UI.
 * Every request runs off the UI thread, wipes its token/request/reply buffers in `finally`,
 * enforces App Lock (423) globally, and triggers JobService / Exporter / screen-guard updates.
 */
internal class CoreClient(context: Context, private val onLocked: () -> Unit) {
    private val ctx: Context = context.applicationContext
    private val ui = Handler(Looper.getMainLooper())
    private val pool = Executors.newFixedThreadPool(6)
    @Volatile private var lastLocked = false
    @Volatile private var lastActivityMs = 0L

    class ApiResult(val status: Int, val json: JSONObject?, val bytes: ByteArray?, val error: String?) {
        val ok: Boolean get() = status == 200
        val locked: Boolean get() = status == 423
    }

    fun enc(s: String): String = URLEncoder.encode(s, "UTF-8")

    private fun submitBg(task: () -> Unit) {
        if (pool.isShutdown) return
        try {
            pool.execute(task)
        } catch (_: RejectedExecutionException) {
        }
    }

    fun runBg(task: () -> Unit) {
        submitBg(task)
    }

    /** Resets the Rust App Lock idle timer on active user interaction (throttled to every 25 s). */
    fun touchActivity() {
        if (lastLocked) return
        val now = android.os.SystemClock.elapsedRealtime()
        if (now - lastActivityMs < 25_000L) return
        lastActivityMs = now
        submitBg { postJsonSync("/api/activity", JSONObject()) }
    }

    fun getJsonSync(path: String, query: String = ""): ApiResult = callSync("GET", path, query, null, wantBytes = false)

    fun postJsonSync(path: String, body: JSONObject? = null, query: String = ""): ApiResult {
        val raw = body?.toString()?.let(Native::utf8)
        return try {
            callSync("POST", path, query, raw, wantBytes = false)
        } finally {
            raw?.fill(0)
        }
    }

    fun postBytesSync(path: String, bytes: ByteArray, query: String = "", wipeInput: Boolean = false): ApiResult {
        return try {
            callSync("POST", path, query, bytes, wantBytes = false)
        } finally {
            if (wipeInput) bytes.fill(0)
        }
    }

    fun getBytesSync(path: String, query: String = ""): ApiResult = callSync("GET", path, query, null, wantBytes = true)

    fun postBytesForBytesSync(path: String, body: JSONObject, query: String = ""): ApiResult {
        val raw = Native.utf8(body.toString())
        return try {
            callSync("POST", path, query, raw, wantBytes = true)
        } finally {
            raw.fill(0)
        }
    }

    fun getJson(path: String, query: String = "", cb: (ApiResult) -> Unit) {
        submitBg {
            val res = getJsonSync(path, query)
            ui.post { cb(res) }
        }
    }

    fun postJson(path: String, body: JSONObject? = null, query: String = "", cb: (ApiResult) -> Unit) {
        submitBg {
            val res = postJsonSync(path, body, query)
            ui.post { cb(res) }
        }
    }

    private fun callSync(method: String, path: String, query: String, body: ByteArray?, wantBytes: Boolean): ApiResult {
        val post = method == "POST"
        val shuts = path == "/api/lock_now" || path == "/api/forget"
        if (post) {
            val opens = path == "/api/open" || path == "/api/open_layout" || path == "/api/open_pages"
            if (shuts || path == "/api/close" || (opens && !ReadService.awaitsNext())) {
                ReadService.stop()
                ReadService.forget(ctx)
            }
            if (shuts) AudioFileService.stop()
            if (shuts || path == "/api/close") Server.clearClipboard(ctx)
        }
        val reply = Native.withToken { tok -> Native.ask(method, path, query, tok, body) }
        var outBytes: ByteArray? = null
        var outJson: JSONObject? = null
        var errMsg: String? = null
        try {
            val done = reply.status == 200 && post
            if (done && path == "/api/forget") {
                Exporter.clearAll(ctx)
                MainActivity.clearWebData()
                Opened.set(ctx, false)
            }
            if (!wantBytes || reply.status != 200) {
                val txt = Native.text(reply.body)
                if (txt.isNotEmpty()) {
                    outJson = try { JSONObject(txt) } catch (_: Exception) { null }
                }
                if (reply.status != 200) {
                    errMsg = outJson?.optString("error")?.takeIf { it.isNotEmpty() }
                        ?: if (reply.status == 423) "برنامه قفل است." else "خطا در انجام درخواست (${reply.status})"
                }
            } else {
                outBytes = reply.body.copyOf()
            }
            val unlockSuccess = done && (path == "/api/unlock" || path == "/api/lock_upgrade") && outJson?.optBoolean("locked", true) == false
            val nowLocked = reply.status == 423 ||
                (path == "/api/lock_status" && reply.status == 200 && outJson?.optBoolean("locked", true) == true)
            val becameLocked = nowLocked && !lastLocked
            if (nowLocked) lastLocked = true
            else if ((path == "/api/lock_status" && reply.status == 200) || unlockSuccess) lastLocked = false

            if (reply.status == 423 || becameLocked) {
                handleLocked()
            } else if (done && (path == "/api/settings" || path == "/api/forget" || unlockSuccess || path == "/api/lock_now")) {
                MainActivity.applyScreenGuard()
            }
            if (unlockSuccess) Exporter.onUnlocked()
            if (done && (path == "/api/mp3" || path == "/api/pdf" || path == "/api/epub")) JobService.start(ctx)
            if (path.startsWith("/api/") && reply.status != 423) {
                val runningJob = path == "/api/job" && outJson?.optString("status") == "running"
                if (!runningJob) Exporter.drain(ctx)
            }
            return ApiResult(reply.status, outJson, outBytes, errMsg)
        } finally {
            reply.body.fill(0)
        }
    }

    fun handleLocked() {
        lastLocked = true
        Server.clearClipboard(ctx)
        Exporter.wipeOneShotExports(ctx)
        ReadService.stop()
        ReadService.forget(ctx)
        AudioFileService.stop()
        MainActivity.applyScreenGuard()
        ui.post { onLocked() }
    }

    fun shutdown() {
        pool.shutdownNow()
    }
}
