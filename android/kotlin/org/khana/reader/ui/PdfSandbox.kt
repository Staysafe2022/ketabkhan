package org.khana.reader.ui

import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.SystemClock
import android.util.Base64
import android.view.View
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebMessage
import android.webkit.WebMessagePort
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import java.io.ByteArrayInputStream
import java.io.File
import java.util.ArrayDeque
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock
import org.json.JSONArray
import org.json.JSONObject
import org.khana.reader.MainActivity
import org.khana.reader.Native
import org.khana.reader.Server

/**
 * Isolated PDF.js sandbox worker (GrapheneOS PdfViewer architecture):
 * hosts ONLY `https://khana-pdf.invalid/pdfjs/frame.html` inside an invisible 1x1 WebView
 * running in its own Chromium renderer process.
 *  - Zero UI JavaScript, zero @JavascriptInterface, zero network, zero file/content access.
 *  - `GET /view/next` and `GET /view/bytes` stream directly via shouldInterceptRequest.
 *  - Replies return via a private WebMessagePort (bound to the current WebView generation)
 *    with strict size caps and buffer wiping.
 */
internal class PdfSandbox(private val ctx: Context, private val host: FrameLayout) {
    private val ui = Handler(Looper.getMainLooper())
    private val webDir = File(ctx.filesDir, "app/web")
    private val pdfCounter = AtomicInteger(0)
    private val portGen = AtomicLong(0)
    private val portLock = Any()
    @Volatile private var web: SandboxWebView? = null
    @Volatile private var port: WebMessagePort? = null
    private var portThread: HandlerThread? = null
    private var away = false
    private var needed = false
    @Volatile private var destroyed = false
    @Volatile private var lastCrashAt = 0L
    @Volatile private var crashStreak = 0

    // Bridge state (mirrors src/pdfview.rs)
    private val lock = ReentrantLock()
    private val wake = lock.newCondition()
    private val jobs = ArrayDeque<Pair<Long, String>>()
    private var pendingBytes: ByteArray? = null
    private val waiters = HashMap<Long, Waiter>()
    private var nextJobId = 0L
    private var session = ""
    private var asked = ""
    private val gone = HashSet<String>()

    // Chunk reassembly for WebMessagePort replies (accessed on portThread, globally capped at MAX_ANSWER)
    private val replyChunks = HashMap<String, ArrayList<ByteArray>>()
    private val replyTextChunks = HashMap<String, StringBuilder>()
    private val replySizes = HashMap<String, Long>()
    private val droppedKeys = HashSet<String>()
    private var totalReplyBytes = 0L

    class Answer(val kind: String, val again: Boolean, var body: ByteArray) {
        fun wipe() = body.fill(0)
    }

    private class Waiter {
        val latch = CountDownLatch(1)
        @Volatile var answer: Answer? = null
        fun deliver(a: Answer) {
            answer = a
            latch.countDown()
        }
    }

    /** Invisible WebView that stays awake when needed for background scan OCR or export. */
    private class SandboxWebView(ctx: Context) : WebView(ctx) {
        private var windowSeen = View.VISIBLE
        private var away = false
        private var needed = false

        fun setAway(on: Boolean) {
            away = on
            tell()
        }

        fun setNeeded(on: Boolean) {
            if (needed == on) return
            needed = on
            tell()
        }

        private fun tell() {
            if (away && !needed) onPause() else onResume()
            super.onWindowVisibilityChanged(if (needed) View.VISIBLE else windowSeen)
        }

        override fun onWindowVisibilityChanged(visibility: Int) {
            windowSeen = visibility
            super.onWindowVisibilityChanged(if (needed) View.VISIBLE else visibility)
        }
    }

    fun start() {
        ui.post { ensureWebView() }
    }

    fun setAway(on: Boolean) {
        ui.post {
            away = on
            web?.setAway(on)
        }
    }

    fun setNeeded(on: Boolean) {
        ui.post {
            needed = on
            web?.setNeeded(on)
        }
    }

    fun nextPdfId(): Int = pdfCounter.incrementAndGet()

    @Suppress("DEPRECATION")
    private fun ensureWebView() {
        if (destroyed || web != null) return
        CookieManager.getInstance().setAcceptCookie(false)
        if (MainActivity.DEV_TOOLS) WebView.setWebContentsDebuggingEnabled(true)
        val w = SandboxWebView(ctx)
        w.visibility = View.INVISIBLE
        w.alpha = 0f
        w.isFocusable = false
        w.isFocusableInTouchMode = false
        w.isClickable = false
        w.filterTouchesWhenObscured = true
        w.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        w.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        if (Build.VERSION.SDK_INT >= 30) w.importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
        CookieManager.getInstance().setAcceptThirdPartyCookies(w, false)
        w.settings.apply {
            javaScriptEnabled = true
            blockNetworkLoads = true
            allowFileAccess = false
            allowContentAccess = false
            allowFileAccessFromFileURLs = false
            allowUniversalAccessFromFileURLs = false
            setGeolocationEnabled(false)
            databaseEnabled = false
            domStorageEnabled = false
            setSupportMultipleWindows(false)
            javaScriptCanOpenWindowsAutomatically = false
            saveFormData = false
            cacheMode = WebSettings.LOAD_NO_CACHE
            safeBrowsingEnabled = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            disabledActionModeMenuItems = WebSettings.MENU_ITEM_SHARE or WebSettings.MENU_ITEM_WEB_SEARCH or WebSettings.MENU_ITEM_PROCESS_TEXT
            if (Build.VERSION.SDK_INT >= 33) isAlgorithmicDarkeningAllowed = false
        }
        w.webViewClient = Client()
        w.webChromeClient = object : WebChromeClient() {
            override fun onConsoleMessage(m: ConsoleMessage?): Boolean = !MainActivity.DEV_TOOLS
            override fun onPermissionRequest(req: PermissionRequest) = req.deny()
        }
        w.setDownloadListener { _, _, _, _, _ -> }
        w.setAway(away)
        w.setNeeded(needed)
        web = w
        host.addView(w, FrameLayout.LayoutParams(1, 1))
        w.loadUrl(FRAME_URL)
    }

    private fun givePort(w: WebView) {
        val gen = portGen.incrementAndGet()
        synchronized(portLock) {
            try { port?.close() } catch (_: Throwable) { }
            port = null
        }
        clearReplyBuffers()
        val thread = portThread ?: HandlerThread("khana-pdf-port").also { it.start(); portThread = it }
        val (ours, frame) = w.createWebMessageChannel()
        ours.setWebMessageCallback(object : WebMessagePort.WebMessageCallback() {
            override fun onMessage(p: WebMessagePort, m: WebMessage) {
                if (portGen.get() == gen) onPortMessage(m.data)
            }
        }, Handler(thread.looper))
        synchronized(portLock) {
            if (destroyed || portGen.get() != gen) {
                try { ours.close() } catch (_: Throwable) { }
                return
            }
            port = ours
        }
        w.postWebMessage(WebMessage("khana-pdf-port", arrayOf(frame)), Uri.parse(Server.PDF_ORIGIN))
    }

    private fun wipeStringBuilder(sb: StringBuilder) {
        for (i in 0 until sb.length) sb.setCharAt(i, '\u0000')
        sb.setLength(0)
    }

    private fun clearReplyBuffers() {
        synchronized(replyChunks) {
            for (list in replyChunks.values) for (b in list) b.fill(0)
            for (sb in replyTextChunks.values) wipeStringBuilder(sb)
            replyChunks.clear()
            replyTextChunks.clear()
            replySizes.clear()
            droppedKeys.clear()
            totalReplyBytes = 0L
        }
    }

    private fun isValidChunkTarget(sess: String, id: Long): Boolean = lock.withLock {
        sess.isNotEmpty() && sess == session && waiters.containsKey(id)
    }

    private fun onPortMessage(d: String?) {
        if (d.isNullOrEmpty()) return
        val op = d[0]
        try {
            when (op) {
                'T' -> {
                    val parts = splitHeader(d, 4) ?: return
                    val id = parts[0].toLongOrNull() ?: return
                    val sess = parts[1]
                    val kind = parts[2]
                    val again = parts[3] == "1"
                    val body = Native.utf8(parts[4])
                    if (body.size > MAX_ANSWER) {
                        body.fill(0)
                        deliverReply(sess, id, "error", false, Native.utf8("پاسخ PDF بیش از حد بزرگ است."))
                        return
                    }
                    deliverReply(sess, id, kind, again, body)
                }
                'C' -> {
                    val parts = splitHeader(d, 2) ?: return
                    val id = parts[0].toLongOrNull() ?: return
                    val sess = parts[1]
                    if (!isValidChunkTarget(sess, id)) return
                    val key = "$sess:$id"
                    synchronized(replyChunks) {
                        if (key in droppedKeys) return
                        val delta = parts[2].length * 2L
                        if (totalReplyBytes + delta > MAX_ANSWER) {
                            dropKeyLocked(key)
                            droppedKeys.add(key)
                            return
                        }
                        totalReplyBytes += delta
                        replySizes[key] = (replySizes[key] ?: 0L) + delta
                        replyTextChunks.getOrPut(key) { StringBuilder() }.append(parts[2])
                    }
                }
                'D' -> {
                    val parts = splitHeader(d, 4) ?: return
                    val id = parts[0].toLongOrNull() ?: return
                    val sess = parts[1]
                    val kind = parts[2]
                    val again = parts[3] == "1"
                    val key = "$sess:$id"
                    val (wasDropped, text) = synchronized(replyChunks) {
                        val dropped = droppedKeys.remove(key)
                        totalReplyBytes = (totalReplyBytes - (replySizes.remove(key) ?: 0L)).coerceAtLeast(0L)
                        val sb = replyTextChunks.remove(key)
                        val s = sb?.toString() ?: ""
                        if (sb != null) wipeStringBuilder(sb)
                        dropped to s
                    }
                    if (wasDropped) deliverReply(sess, id, "error", false, Native.utf8("پاسخ PDF بیش از حد بزرگ است."))
                    else deliverReply(sess, id, kind, again, Native.utf8(text))
                }
                'B' -> {
                    val parts = splitHeader(d, 2) ?: return
                    val id = parts[0].toLongOrNull() ?: return
                    val sess = parts[1]
                    if (!isValidChunkTarget(sess, id)) return
                    val key = "$sess:$id"
                    synchronized(replyChunks) { if (key in droppedKeys) return }
                    val dec = Base64.decode(parts[2], Base64.DEFAULT)
                    synchronized(replyChunks) {
                        if (key in droppedKeys || totalReplyBytes + dec.size > MAX_ANSWER) {
                            dec.fill(0)
                            dropKeyLocked(key)
                            droppedKeys.add(key)
                            return
                        }
                        totalReplyBytes += dec.size
                        replySizes[key] = (replySizes[key] ?: 0L) + dec.size
                        replyChunks.getOrPut(key) { ArrayList() }.add(dec)
                    }
                }
                'E' -> {
                    val parts = splitHeader(d, 4) ?: return
                    val id = parts[0].toLongOrNull() ?: return
                    val sess = parts[1]
                    val kind = parts[2]
                    val again = parts[3] == "1"
                    val key = "$sess:$id"
                    val (wasDropped, list) = synchronized(replyChunks) {
                        val dropped = droppedKeys.remove(key)
                        totalReplyBytes = (totalReplyBytes - (replySizes.remove(key) ?: 0L)).coerceAtLeast(0L)
                        dropped to replyChunks.remove(key)
                    }
                    if (wasDropped) {
                        list?.forEach { it.fill(0) }
                        deliverReply(sess, id, "error", false, Native.utf8("پاسخ PDF بیش از حد بزرگ است."))
                        return
                    }
                    val total = list?.sumOf { it.size } ?: 0
                    val out = ByteArray(total)
                    var off = 0
                    if (list != null) {
                        for (c in list) {
                            c.copyInto(out, off)
                            off += c.size
                            c.fill(0)
                        }
                    }
                    deliverReply(sess, id, kind, again, out)
                }
            }
        } catch (_: Throwable) {
            clearReplyBuffers()
        }
    }

    private fun dropKeyLocked(key: String) {
        totalReplyBytes = (totalReplyBytes - (replySizes.remove(key) ?: 0L)).coerceAtLeast(0L)
        replyTextChunks.remove(key)?.let { wipeStringBuilder(it) }
        replyChunks.remove(key)?.forEach { it.fill(0) }
    }

    /** Splits `d` starting at index 1 on `:` up to `colons` separators, returning `colons + 1` strings. */
    private fun splitHeader(d: String, colons: Int): Array<String>? {
        val res = Array(colons + 1) { "" }
        var start = 1
        for (i in 0 until colons) {
            val idx = d.indexOf(':', start)
            if (idx < 0) return null
            res[i] = d.substring(start, idx)
            start = idx + 1
        }
        res[colons] = d.substring(start)
        return res
    }

    private fun deliverReply(sess: String, id: Long, kind: String, again: Boolean, body: ByteArray) {
        val validKind = kind in VALID_KINDS
        if (!validKind) {
            body.fill(0)
            return
        }
        val waiter: Waiter? = lock.withLock {
            if (sess.isEmpty() || sess != session) {
                body.fill(0)
                return
            }
            if (kind == "password") asked = session
            waiters.remove(id)
        }
        if (waiter != null) {
            val trimmed = if (kind == "error" && body.size > 400) body.copyOf(400).also { body.fill(0) } else body
            waiter.deliver(Answer(kind, again, trimmed))
        } else {
            body.fill(0)
        }
    }

    private fun markGoneLocked(id: String) {
        if (id.isNotEmpty()) {
            if (gone.size >= 32) gone.clear()
            gone.add(id)
        }
    }

    private fun pageWentLocked() {
        markGoneLocked(session)
        session = ""
        val queuedIds = jobs.map { it.first }.toHashSet()
        val it = waiters.entries.iterator()
        while (it.hasNext()) {
            val (id, w) = it.next()
            if (id !in queuedIds) {
                it.remove()
                w.deliver(Answer("again", false, ByteArray(0)))
            }
        }
    }

    private fun pollNext(sess: String): ByteArray {
        if (sess.isEmpty() || sess.length > 64) return Native.utf8("{}")
        val deadline = SystemClock.elapsedRealtime() + POLL_MS
        lock.withLock {
            if (session != sess && sess !in gone) {
                if (session.isNotEmpty()) pageWentLocked()
                session = sess
                wake.signalAll()
            }
            while (true) {
                if (session != sess) {
                    if (sess !in gone || session.isNotEmpty()) return Native.utf8("{}")
                } else if (jobs.isNotEmpty()) {
                    val (_, job) = jobs.removeFirst()
                    return Native.utf8(job)
                }
                val left = deadline - SystemClock.elapsedRealtime()
                if (left <= 0) return Native.utf8("{}")
                try { wake.await(left, TimeUnit.MILLISECONDS) } catch (_: InterruptedException) { return Native.utf8("{}") }
            }
        }
    }

    private fun takeBytes(sess: String): ByteArray? = lock.withLock {
        if (sess.isNotEmpty() && sess == session) pendingBytes.also { pendingBytes = null } else null
    }

    /** Executes one bridge call synchronously; retries automatically up to 3 times if WebView reloaded. */
    private fun call(op: String, pdf: Int, extra: JSONObject = JSONObject(), bytes: ByteArray? = null, onPassword: ((Boolean) -> String?)? = null): Answer {
        if (destroyed) return Answer("error", false, Native.utf8("موتور PDF بسته شده است."))
        if (op == "open") {
            crashStreak = 0
        }
        ui.post { ensureWebView() }
        repeat(3) {
            if (destroyed || (web == null && crashStreak >= 3)) {
                return Answer("error", false, Native.utf8("موتور نمایش PDF دچار خطای مکرر شد."))
            }
            val w = Waiter()
            val id: Long
            lock.withLock {
                if (bytes != null) {
                    pendingBytes?.fill(0)
                    pendingBytes = bytes.copyOf()
                }
                id = ++nextJobId
                val job = JSONObject(extra.toString()).put("op", op).put("id", id).put("pdf", pdf)
                waiters[id] = w
                jobs.addLast(id to job.toString())
                wake.signalAll()
            }
            var ans = await(id, w)
            while (ans.kind == "password") {
                ans.wipe()
                val pw = onPassword?.invoke(ans.again)
                val pwWaiter = Waiter()
                val canReply = lock.withLock {
                    if (session.isEmpty() || asked != session) {
                        false
                    } else {
                        waiters[id] = pwWaiter
                        val msg = if (pw == null) JSONObject().put("op", "password").put("cancel", true)
                        else JSONObject().put("op", "password").put("value", pw)
                        jobs.addLast(id to msg.toString())
                        wake.signalAll()
                        true
                    }
                }
                if (!canReply) {
                    ans = Answer("again", false, ByteArray(0))
                    break
                }
                ans = await(id, pwWaiter)
            }
            if (ans.kind != "again") return ans
            ans.wipe()
        }
        return Answer("error", false, Native.utf8("موتور PDF پاسخ نداد."))
    }

    private fun await(id: Long, w: Waiter): Answer {
        val ok = try { w.latch.await(PATIENCE_MS, TimeUnit.MILLISECONDS) } catch (_: InterruptedException) { false }
        if (ok) return w.answer ?: Answer("error", false, Native.utf8("پاسخی دریافت نشد."))
        lock.withLock {
            waiters.remove(id)
            jobs.removeIf { it.first == id }
        }
        return Answer("error", false, Native.utf8("زمان انتظار برای خواندن PDF تمام شد."))
    }

    fun open(pdfBytes: ByteArray, pdfId: Int, keepId: Int, onPassword: (again: Boolean) -> String?): Pair<Int?, String?> {
        val extra = JSONObject()
        if (keepId > 0) extra.put("keep", keepId)
        val ans = call("open", pdfId, extra, pdfBytes, onPassword)
        return try {
            if (ans.kind == "json") {
                val pages = JSONObject(Native.text(ans.body)).optInt("pages", 0)
                if (pages > 0) pages to null else null to "این فایل PDF صفحه‌ای ندارد."
            } else {
                null to Native.text(ans.body).ifEmpty { "این فایل PDF باز نشد." }
            }
        } catch (_: Exception) {
            null to "ساختار PDF خوانده نشد."
        } finally {
            ans.wipe()
        }
    }

    fun text(pdfId: Int, page: Int): JSONObject? {
        val ans = call("text", pdfId, JSONObject().put("n", page))
        return try {
            if (ans.kind == "json") JSONObject(Native.text(ans.body)) else null
        } catch (_: Exception) {
            null
        } finally {
            ans.wipe()
        }
    }

    fun render(pdfId: Int, page: Int, width: Int): ByteArray? {
        val ans = call("render", pdfId, JSONObject().put("n", page).put("width", width.coerceIn(120, 4096)))
        return if (ans.kind == "jpeg" || ans.kind == "png") ans.body else {
            ans.wipe()
            null
        }
    }

    fun gray(pdfId: Int, page: Int, dpi: Int = 200): ByteArray? {
        val ans = call("gray", pdfId, JSONObject().put("n", page).put("dpi", dpi.coerceIn(72, 300)))
        return if (ans.kind == "gray") ans.body else {
            ans.wipe()
            null
        }
    }

    fun outline(pdfId: Int): JSONArray {
        val ans = call("outline", pdfId)
        return try {
            if (ans.kind == "json") JSONObject(Native.text(ans.body)).optJSONArray("bookmarks") ?: JSONArray()
            else JSONArray()
        } catch (_: Exception) {
            JSONArray()
        } finally {
            ans.wipe()
        }
    }

    fun closeDoc(pdfId: Int) {
        if (pdfId <= 0) return
        val ans = call("close", pdfId)
        ans.wipe()
    }

    fun cancelPassword() {
        lock.withLock {
            if (asked.isNotEmpty() && asked == session) {
                asked = ""
                jobs.addLast(0L to "{\"op\":\"password\",\"cancel\":true}")
                wake.signalAll()
            }
        }
    }

    private fun closePort() {
        val old = synchronized(portLock) { port.also { port = null } }
        try { old?.close() } catch (_: Throwable) { }
    }

    fun reset() {
        portGen.incrementAndGet()
        closePort()
        lock.withLock {
            if (session.isNotEmpty()) {
                markGoneLocked(session)
                session = ""
            }
            asked = ""
            for (w in waiters.values) w.deliver(Answer("error", false, Native.utf8("pdf.js stopped")))
            waiters.clear()
            jobs.clear()
            pendingBytes?.fill(0)
            pendingBytes = null
            wake.signalAll()
        }
        clearReplyBuffers()
        ui.post {
            val w = web ?: return@post
            w.stopLoading()
            purgeWebView(w)
            web = null
            if (!destroyed) ensureWebView()
        }
    }

    fun renew() {
        lock.withLock {
            if (session.isNotEmpty()) pageWentLocked()
            wake.signalAll()
        }
    }

    @Suppress("DEPRECATION")
    fun clearWebData() {
        ui.post {
            try {
                web?.apply {
                    clearCache(true)
                    clearHistory()
                    clearFormData()
                }
                WebStorage.getInstance().deleteAllData()
                CookieManager.getInstance().removeAllCookies(null)
            } catch (_: Throwable) { }
        }
    }

    @Suppress("DEPRECATION")
    private fun purgeWebView(w: WebView) {
        (w.parent as? ViewGroup)?.removeView(w)
        w.clearCache(true)
        w.clearHistory()
        w.clearFormData()
        w.destroy()
    }

    fun destroy() {
        destroyed = true
        portGen.incrementAndGet()
        lock.withLock {
            for (w in waiters.values) w.deliver(Answer("error", false, Native.utf8("closed")))
            waiters.clear()
            jobs.clear()
            pendingBytes?.fill(0)
            pendingBytes = null
            wake.signalAll()
        }
        clearReplyBuffers()
        closePort()
        portThread?.quitSafely()
        portThread = null
        ui.post {
            web?.let { purgeWebView(it) }
            web = null
        }
    }

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, req: WebResourceRequest): Boolean = true

        override fun onPageFinished(view: WebView, url: String?) {
            if (url == FRAME_URL) givePort(view)
        }

        override fun shouldInterceptRequest(view: WebView, req: WebResourceRequest): WebResourceResponse {
            return try {
                intercept(req)
            } catch (_: Exception) {
                Server.refuse()
            }
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            portGen.incrementAndGet()
            closePort()
            clearReplyBuffers()
            view.stopLoading()
            purgeWebView(view)
            web = null
            renew()
            if (destroyed) return true
            val now = SystemClock.elapsedRealtime()
            crashStreak = if (now - lastCrashAt < 15_000L) crashStreak + 1 else 1
            lastCrashAt = now
            if (crashStreak < 3) ensureWebView()
            return true
        }
    }

    private fun intercept(req: WebResourceRequest): WebResourceResponse {
        val u = req.url
        if (u.scheme != "https" || u.host != Server.PDF_HOST || (u.port != -1 && u.port != 443) || u.userInfo != null) {
            return Server.refuse()
        }
        val method = req.method?.uppercase(Locale.ROOT) ?: "GET"
        if (method != "GET") return Server.refuse()
        val path = u.encodedPath ?: return Server.refuse()
        if (path == "/view/next") {
            val s = u.getQueryParameter("s") ?: ""
            val data = pollNext(s)
            return WebResourceResponse("application/json", "utf-8", 200, "OK", Server.noStore(), Server.WipingStream(data))
        }
        if (path == "/view/bytes") {
            val s = u.getQueryParameter("s") ?: ""
            val data = takeBytes(s) ?: return WebResourceResponse("text/plain", "utf-8", 404, "Not Found", Server.noStore(), ByteArrayInputStream(ByteArray(0)))
            return WebResourceResponse("application/octet-stream", null, 200, "OK", Server.noStore(), Server.WipingStream(data))
        }
        if (path.startsWith("/pdfjs/")) {
            val rel = path.substring(1)
            if (!PDFJS_ASSET.matches(rel) || rel.contains("..")) return Server.refuse()
            val f = File(webDir, rel)
            if (!f.isFile) return Server.refuse()
            val bytes = f.readBytes()
            val ext = rel.substringAfterLast('.', "")
            val (mime, charset) = when (ext) {
                "mjs", "js" -> "text/javascript" to "utf-8"
                "html" -> "text/html" to "utf-8"
                else -> "application/octet-stream" to null
            }
            val headers = Server.noStore()
            if (mime == "text/html") {
                headers["Content-Security-Policy"] =
                    "default-src 'none'; script-src 'self'; worker-src 'self'; connect-src 'self'; img-src 'self' blob:; style-src 'self'; base-uri 'none'; form-action 'none'; object-src 'none'; frame-ancestors 'none'"
                headers["Permissions-Policy"] = PERMISSIONS_POLICY
            } else if (mime == "text/javascript") {
                headers["Content-Security-Policy"] =
                    "default-src 'none'; script-src 'self'; connect-src 'self'"
            }
            return WebResourceResponse(mime, charset, 200, "OK", headers, Server.WipingStream(bytes))
        }
        return Server.refuse()
    }

    companion object {
        private const val FRAME_URL = Server.PDF_ORIGIN + "/pdfjs/frame.html"
        private const val MAX_ANSWER = 64L * 1024 * 1024
        private const val POLL_MS = 15_000L
        private const val PATIENCE_MS = 180_000L
        private val VALID_KINDS = setOf("json", "png", "jpeg", "gray", "password", "error")
        private val PDFJS_ASSET = Regex("pdfjs/(?:[A-Za-z0-9_\\-]+/)?[A-Za-z0-9_\\-][A-Za-z0-9_.\\-]*\\.(?:mjs|js|html|bcmap|pfb|ttf)")
        private const val PERMISSIONS_POLICY =
            "accelerometer=(), ambient-light-sensor=(), autoplay=(), battery=(), camera=(), " +
                "clipboard-read=(), clipboard-write=(), display-capture=(), document-domain=(), " +
                "encrypted-media=(), fullscreen=(), gamepad=(), geolocation=(), gyroscope=(), " +
                "hid=(), idle-detection=(), interest-cohort=(), magnetometer=(), microphone=(), " +
                "midi=(), payment=(), picture-in-picture=(), publickey-credentials-get=(), " +
                "screen-wake-lock=(), serial=(), speaker-selection=(), sync-xhr=(), usb=(), " +
                "xr-spatial-tracking=()"
    }
}
