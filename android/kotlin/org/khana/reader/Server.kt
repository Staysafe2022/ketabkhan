package org.khana.reader

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.os.PowerManager
import android.os.SystemClock
import android.util.Base64
import android.webkit.WebMessage
import android.webkit.WebMessagePort
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import java.io.ByteArrayInputStream
import java.security.MessageDigest
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.max
import kotlin.math.min
import org.json.JSONObject

/**
 * Answers every request of the WebView inside the app. The page's address, `https://khana.invalid`,
 * is a name that can never be looked up (RFC 6761): nothing reaches a network, and the app has no
 * permission to use one. A request for any other address is refused here.
 *
 * WebView does not pass request bodies on, so the page sends a body first through a message port
 * that only the reader page holds (web/android.js), in base64 pieces, then names it in the request
 * (X-Khana-Body). A body is used once and dropped.
 */
internal class Server(context: Context) {
    private val ctx: Context = context.applicationContext
    val token: String = Native.text(Native.token())
    private val bodies = ConcurrentHashMap<String, Body>()

    /** The names of refused bodies whose last pieces have not come yet. */
    private val refused = HashSet<String>()

    /** A request's body as it arrives in pieces: a buffer that is overwritten when it is let go (a ByteArrayOutputStream's is not). */
    private class Body {
        private var buf = ByteArray(1 shl 16)
        private var n = 0

        /** When the last message about it came. */
        var at = SystemClock.elapsedRealtime()

        @Synchronized
        fun size(): Long = n.toLong()

        @Synchronized
        fun write(p: ByteArray) {
            val need = n.toLong() + p.size
            require(need <= MAX_BODY)
            if (need > buf.size) {
                val bigger = ByteArray(min(MAX_BODY, max(buf.size * 2L, need)).toInt())
                buf.copyInto(bigger, 0, 0, n)
                buf.fill(0)
                buf = bigger
            }
            p.copyInto(buf, n)
            n += p.size
        }

        /** The bytes, once; the buffer itself is overwritten. */
        @Synchronized
        fun take(): ByteArray = buf.copyOf(n).also { wipe() }

        @Synchronized
        fun wipe() {
            buf.fill(0)
            n = 0
        }
    }

    /** A reply's bytes, overwritten when the WebView has read them and closes the stream. */
    private class WipingStream(b: ByteArray) : ByteArrayInputStream(b) {
        override fun close() = buf.fill(0)
    }

    @Synchronized
    fun clearBodies() {
        for (b in bodies.values) b.wipe()
        bodies.clear()
        refused.clear()
    }

    @Synchronized
    private fun takeBody(id: String): ByteArray? = bodies.remove(id)?.take()

    /** Bodies whose request never came (the page gave it up). A request follows its body at once: after a minute none will. */
    private fun dropAbandoned() {
        val now = SystemClock.elapsedRealtime()
        bodies.entries.removeIf { (_, b) -> (now - b.at > 60_000).also { old -> if (old) b.wipe() } }
    }

    private fun roomFor(id: String, more: Int): Boolean =
        (bodies.containsKey(id) || bodies.size < MAX_WAITING) && bodies.values.sumOf { it.size() } + more <= MAX_BODY

    /** A message from the page's port: «B<id>:<base64>» a piece of a body, «E<id>» its end. Answers «A<id>», or «F<id>» when it is refused.
     *  Bound both individual uploads and the aggregate retained by abandoned requests. A body refused takes no other with it: until
     *  1.96 the ninth that waited made all of them go, and a book opened among many quick changes did not open. */
    @Synchronized
    fun onPortMessage(port: WebMessagePort, m: WebMessage) {
        val d = m.data
        if (d.isNullOrEmpty()) return
        val op = d[0]
        val c = if (op == 'B') d.indexOf(':') else d.length
        if ((op != 'B' && op != 'E') || c < 2 || c > 65) return
        val id = d.substring(1, c)
        if (!BODY_ID.matches(id)) return
        var piece: ByteArray? = null
        try {
            if (op == 'B') {
                // The page sends 3 MiB pieces; check before allocating the decoded bytes.
                require(d.length - c - 1 <= 4 * 1024 * 1024)
                piece = Base64.decode(d.substring(c + 1), Base64.DEFAULT)
            }
            // (pieces that were still on their way when the body was refused; its end is the last of them)
            if (id in refused) {
                if (op == 'E') refused.remove(id)
                return
            }
            val more = piece?.size ?: 0
            if (!roomFor(id, more)) dropAbandoned()
            require(roomFor(id, more))
            val b = bodies.getOrPut(id) { Body() }
            b.at = SystemClock.elapsedRealtime()
            if (piece != null) b.write(piece)
            else port.postMessage(WebMessage("A$id"))
        } catch (e: Throwable) {
            if (e !is IllegalArgumentException && e !is OutOfMemoryError) throw e
            // Never acknowledge a truncated body as complete.
            bodies.remove(id)?.wipe()
            if (op == 'B') refused.add(id)
            port.postMessage(WebMessage("F$id"))
        } finally {
            piece?.fill(0)
        }
    }

    fun handle(req: WebResourceRequest): WebResourceResponse {
        val u = req.url
        if (u.scheme != "https" || (u.port != -1 && u.port != 443) || u.userInfo != null) return refuse()
        val isApp = u.host == HOST
        val isPdf = u.host == PDF_HOST
        if (!isApp && !isPdf) return refuse()
        val method = req.method?.uppercase(Locale.ROOT) ?: "GET"
        val get = method == "GET"
        val post = method == "POST"
        // (as the Mac window passes them: the path and query still percent-encoded)
        val path = u.encodedPath.let { if (it.isNullOrEmpty()) "/" else it }
        // Site isolation: khana-pdf.invalid only serves GET /pdfjs/*; khana.invalid never serves /pdfjs/*.
        if (isPdf && (!get || !path.startsWith("/pdfjs/"))) return refuse()
        if (isApp && path.startsWith("/pdfjs/")) return refuse()
        var query = u.encodedQuery ?: ""
        val tok = header(req, "X-Khana-Token")
        val ours = tokenOk(tok)
        var body: ByteArray? = null
        val bodyId = header(req, "X-Khana-Body")
        if (bodyId != null) {
            if (!ours) return json(403, "{}")
            body = takeBody(bodyId) ?: return text(400, "the request's body did not arrive")
        }
        try {
            if (path.startsWith("/api/read_")) return if (ours) reading(get, post, path, body) else json(403, "{}")
            if (path.startsWith("/api/lib_play_")) return if (ours) soundFile(get, post, path, body) else json(403, "{}")
            // a voice sample other than WAV is decoded by Android first (the Mac uses afconvert); only for the page itself
            if (post && path == "/api/myvoice" && body != null) {
                if (!ours) return json(403, "{}")
                if (body.size > 50 * 1024 * 1024) return json(400, "{\"error\":\"فایل صوتی خیلی بزرگ است. یک ضبط کوتاه (۱۰ تا ۳۰ ثانیه) کافی است.\"}")
                val name = u.getQueryParameter("name")
                if (name != null && !name.lowercase(Locale.ROOT).endsWith(".wav")) {
                    if (isLocked()) return locked()
                    val wav = AudioDecode.toWav(ctx, body)
                    body.fill(0)
                    body = wav ?: return json(400, "{\"error\":\"این فایل صوتی باز نشد. یک فایل WAV، M4A یا MP3 انتخاب کنید.\"}")
                    query = query.replace(NAME_IN_QUERY, "$1name=voice.wav")
                }
            }
            // The page's colours for the shell's system-bar margins («رنگ پس‌زمینه»): the margins are not part of the page, so the page says
            // what it looks like now, «#rrggbb #rrggbb» (ground, writing). Only two colours are read, nothing else.
            if (post && path == "/api/shellbar") {
                if (!ours) return json(403, "{}")
                if (body != null && body.size > 64) return json(400, "{}")
                val (ground, ink) = TWO_COLOURS.matchEntire(Native.text(body).trim { it <= ' ' })?.destructured ?: return json(400, "{}")
                MainActivity.paintBar(0xFF000000.toInt() or ground.toInt(16), 0xFF000000.toInt() or ink.toInt(16))
                return json(200, OK)
            }
            if (get && path == "/api/battery_opt") {
                if (!ours) return json(403, "{}")
                if (isLocked()) return locked()
                val ignoring = ctx.getSystemService(PowerManager::class.java)?.isIgnoringBatteryOptimizations(ctx.packageName) ?: true
                return json(200, "{\"ignoring\":$ignoring}")
            }
            if (post && path == "/api/battery_opt_open") {
                if (!ours) return json(403, "{}")
                if (isLocked()) return locked()
                MainActivity.openBatterySettings()
                return json(200, OK)
            }
            // «باز کردن فایل از برنامه‌های دیگر» (Opened): the switch in Settings, and the file that waits, once. The page names no address.
            if (path == "/api/open_with" || path == "/api/opened") {
                if (!ours) return json(403, "{}")
                if (isLocked()) return locked()
                if (path == "/api/opened") {
                    val file = (if (post) Opened.take(ctx) else null) ?: return json(200, "{\"files\":[]}\n")
                    return WebResourceResponse("application/octet-stream", null, 200, "OK", noStore(), file)
                }
                if (post && body != null) Opened.set(ctx, Native.text(body).replace(" ", "").contains("\"on\":true"))
                return json(200, "{\"on\":${Opened.on(ctx)}}")
            }
            // The page's «copy page text»: put on the clipboard here, not by the web view, so that it can be marked as sensitive
            // (Android 13 and newer then keep it out of the clipboard preview) and taken off again after a minute and a half
            // (on Android 9 and older any app can read the clipboard for as long as the text lies there).
            if (post && path == "/api/clip") {
                if (!ours) return json(403, "{}")
                if (isLocked()) return locked() // (the app lock: this request does not go through the core, so it asks)
                if (body != null && body.size > 512 * 1024) return json(413, "{\"error\":\"متن برای کپی خیلی بزرگ است.\"}")
                copySensitive(ctx, Native.text(body))
                return json(200, OK)
            }
            val shuts = path == "/api/lock_now" || path == "/api/forget" || path == "/api/lock_erase"
            if (post && ours) {
                if (shuts || path == "/api/open" || path == "/api/open_layout" || path == "/api/open_pages" || path == "/api/close") {
                    ReadService.stop(ctx)
                    ReadService.forget(ctx)
                }
                if (shuts) AudioFileService.stop(ctx)
                if (path == "/api/library_delete") AudioFileService.stopIfPlaying(ctx, u.getQueryParameter("name"))
                if (shuts || path == "/api/close") clearClipboard(ctx)
            }
            val r = Native.ask(method, path, query, tok?.let(Native::utf8), body)
            body?.fill(0) // (the document's bytes: the core has its own copy now)
            val done = r.status == 200 && post
            if (done && (path == "/api/forget" || path == "/api/lock_erase")) {
                Exporter.clearAll(ctx)
                MainActivity.clearWebData()
                Opened.set(ctx, false)
            }
            if (r.status == 423 || (done && (path == "/api/settings" || path == "/api/forget" || path == "/api/unlock" || path == "/api/lock_now"))) MainActivity.applyScreenGuard()
            if (done && path == "/api/unlock") Exporter.onUnlocked()
            if (done && (path == "/api/mp3" || path == "/api/pdf")) JobService.start(ctx)
            if (path.startsWith("/api/") && r.status != 423) {
                val runningJobPoll = path == "/api/job" && Native.text(r.body).contains("\"status\":\"running\"")
                if (!runningJobPoll) Exporter.drain(ctx)
            }
            return response(r, isApp)
        } finally {
            body?.fill(0)
        }
    }

    /** /api/read_…: reading aloud (ReadService). */
    private fun reading(get: Boolean, post: Boolean, path: String, body: ByteArray?): WebResourceResponse {
        if (post && path == "/api/read_stop") {
            ReadService.stop(ctx)
            return json(200, OK)
        }
        if (isLocked()) return stopAndLocked()
        if (get && path == "/api/read_status") return json(200, ReadService.status())
        if (!post || body == null || body.size > 4096) return json(400, "{}")
        try {
            val j = JSONObject(Native.text(body))
            when (path) {
                "/api/read_start" -> { AudioFileService.stop(ctx); ReadService.start(ctx, j) }
                "/api/read_pause" -> ReadService.pause(j.optBoolean("paused", true))
                "/api/read_skip" -> ReadService.skip(j.optInt("dir", 1), j.optString("by", "sentence"))
                "/api/read_volume" -> ReadService.setVolume(j.optDouble("volume", 1.0).toFloat())
                "/api/read_sleep" -> ReadService.setSleep(max(0L, j.optLong("seconds", 0)), j.optInt("untilPage", 0))
                else -> return json(404, "{}")
            }
            return json(200, OK)
        } catch (_: Exception) {
            return json(400, "{\"error\":\"خواندن شروع نشد. دوباره تلاش کنید.\"}")
        }
    }

    /** /api/lib_play_…: a sound file of «فایل‌های من» (AudioFileService). */
    private fun soundFile(get: Boolean, post: Boolean, path: String, body: ByteArray?): WebResourceResponse {
        if (post && path == "/api/lib_play_stop") {
            AudioFileService.stop(ctx)
            return json(200, OK)
        }
        if (isLocked()) return stopAndLocked()
        if (get && path == "/api/lib_play_status") return json(200, AudioFileService.status())
        if (!post || body == null || body.size > 2048) return json(400, "{}")
        try {
            val j = JSONObject(Native.text(body))
            when (path) {
                "/api/lib_play_start" -> AudioFileService.start(ctx, j.optString("name", ""), j.optDouble("speed", 1.0).toFloat())
                "/api/lib_play_speed" -> AudioFileService.speed(j.optDouble("speed", 1.0).toFloat())
                "/api/lib_play_pause" -> AudioFileService.pause(j.optBoolean("paused", true))
                "/api/lib_play_seek" -> AudioFileService.seek(j.optInt("positionMs", 0))
                else -> return json(404, "{}")
            }
            return json(200, OK)
        } catch (_: Exception) {
            return json(400, "{\"error\":\"پخش فایل شروع نشد.\"}")
        }
    }

    private fun stopAndLocked(): WebResourceResponse {
        ReadService.stop(ctx)
        AudioFileService.stop(ctx)
        return locked()
    }

    /** The page's token, compared in constant time (MessageDigest.isEqual). */
    private fun tokenOk(tok: String?): Boolean =
        tok != null && token.isNotEmpty() && MessageDigest.isEqual(Native.utf8(tok), Native.utf8(token))

    companion object {
        const val HOST = "khana.invalid"
        const val ORIGIN = "https://$HOST"
        const val PDF_HOST = "khana-pdf.invalid"
        /** bodies larger than this are refused (the app's own limit for a document is 300 MB) */
        private const val MAX_BODY = 420L * 1024 * 1024

        /** so many bodies may wait for their requests at the same time (a slow phone takes them one by one) */
        private const val MAX_WAITING = 64
        private const val OK = "{\"ok\":true}"
        private val BODY_ID = Regex("[A-Za-z0-9-]{1,64}")
        private val NAME_IN_QUERY = Regex("(^|&)name=[^&]*")
        private val TWO_COLOURS = Regex("#([0-9a-fA-F]{6}) #([0-9a-fA-F]{6})")

        /** Whether the app lock is on and the app locked now (the core says so; it refuses the request itself otherwise). */
        fun isLocked(): Boolean = try {
            Native.text(Native.ask("GET", "/api/lock_status", "", Native.token(), null).body).replace(" ", "").contains("\"locked\":true")
        } catch (_: RuntimeException) {
            true // (cannot tell: shut)
        }

        private fun header(req: WebResourceRequest, name: String): String? =
            req.requestHeaders.entries.firstOrNull { it.key.equals(name, ignoreCase = true) }?.value

        private fun response(r: Native.Reply, isApp: Boolean): WebResourceResponse {
            val ctype = r.headers["Content-Type"] ?: "application/octet-stream"
            var mime = ctype
            var charset: String? = null
            val semi = ctype.indexOf(';')
            if (semi >= 0) {
                mime = ctype.substring(0, semi).trim()
                val cs = ctype.lowercase(Locale.ROOT).indexOf("charset=")
                if (cs >= 0) charset = ctype.substring(cs + 8).trim()
            }
            val headers = noStore()
            headers["Referrer-Policy"] = "no-referrer"
            if (isApp) {
                headers["Cross-Origin-Opener-Policy"] = "same-origin"
                headers["Cross-Origin-Resource-Policy"] = "same-origin"
            }
            headers.putAll(r.headers)
            headers.remove("Content-Type")
            val status = if (r.status in 300..399 || r.status < 100 || r.status > 599) 500 else r.status
            return WebResourceResponse(mime, charset, status, reason(status), headers, WipingStream(r.body))
        }

        private fun reason(s: Int): String = when (s) {
            400 -> "Bad Request"
            403 -> "Forbidden"
            404 -> "Not Found"
            else -> if (s < 400) "OK" else "Error"
        }

        private fun text(status: Int, msg: String) =
            WebResourceResponse("text/plain", "utf-8", status, reason(status), noStore(), ByteArrayInputStream(Native.utf8(msg)))

        private fun json(status: Int, body: String) =
            WebResourceResponse("application/json", "utf-8", status, reason(status), noStore(), ByteArrayInputStream(Native.utf8(body)))

        private fun locked() = json(423, "{\"locked\":true}")

        /** Any other address: refused, never fetched. */
        fun refuse() = text(403, "")

        private fun noStore(): MutableMap<String, String> = hashMapOf(
            "Cache-Control" to "no-store",
            "X-Content-Type-Options" to "nosniff",
            "Origin-Agent-Cluster" to "?1",
            // (the fallback policy of every reply that brings none of its own: nothing at all may run or load in it. The page, pdf.js's
            // frame and its scripts send their own policies from the core, which replace this one)
            "Content-Security-Policy" to "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            // (1.29: and no power either, as GrapheneOS's PDF Viewer sends with every reply: no motion, orientation or light sensors,
            // microphone, camera, location … The page and pdf.js's frame send their own lists from the core, which replace this one)
            "Permissions-Policy" to "accelerometer=(), ambient-light-sensor=(), autoplay=(), battery=(), bluetooth=(), camera=(), " +
                "clipboard-read=(), clipboard-write=(), display-capture=(), document-domain=(), encrypted-media=(), fullscreen=(), gamepad=(), " +
                "geolocation=(), gyroscope=(), hid=(), idle-detection=(), interest-cohort=(), local-fonts=(), magnetometer=(), microphone=(), " +
                "midi=(), payment=(), picture-in-picture=(), publickey-credentials-get=(), screen-wake-lock=(), serial=(), speaker-selection=(), " +
                "storage-access=(), sync-xhr=(), usb=(), web-share=(), window-management=(), xr-spatial-tracking=()",
        )

        private const val CLIP_LABEL = "Ketab Khan"
        private const val CLIP_LIFETIME_MS = 90_000L
        // Used only on the main thread. An old timer must never clear a newer copy.
        private var clipboardExpiresAt = 0L
        private var clipboardGeneration = 0L

        fun clearClipboard(ctx: Context) {
            Handler(Looper.getMainLooper()).post { tryClearClipboard(ctx) }
        }

        fun clearExpiredClipboard(ctx: Context) {
            if (clipboardExpiresAt != 0L && SystemClock.elapsedRealtime() >= clipboardExpiresAt) tryClearClipboard(ctx)
        }

        private fun tryClearClipboard(ctx: Context) {
            val cm = ctx.getSystemService(ClipboardManager::class.java) ?: return
            try {
                // Android may hide the clipboard while the app is in the background.
                val d = cm.primaryClipDescription ?: return
                if (d.label?.toString() == CLIP_LABEL) {
                    if (Build.VERSION.SDK_INT >= 28) cm.clearPrimaryClip()
                    else cm.setPrimaryClip(ClipData.newPlainText("", ""))
                }
                clipboardExpiresAt = 0
            } catch (_: Exception) {
                // The next window focus retries an expired copy.
            }
        }

        private fun copySensitive(ctx: Context, text: String) {
            val cm = ctx.getSystemService(ClipboardManager::class.java) ?: return
            val clip = ClipData.newPlainText(CLIP_LABEL, text)
            clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
            val main = Handler(Looper.getMainLooper())
            main.post {
                try {
                    if (isLocked()) return@post
                    cm.setPrimaryClip(clip)
                } catch (_: Exception) {
                    return@post
                }
                val generation = ++clipboardGeneration
                clipboardExpiresAt = SystemClock.elapsedRealtime() + CLIP_LIFETIME_MS
                main.postDelayed({ if (generation == clipboardGeneration) clearExpiredClipboard(ctx) }, CLIP_LIFETIME_MS)
            }
        }
    }
}
