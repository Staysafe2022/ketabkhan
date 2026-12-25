package org.khana.reader

import android.Manifest
import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.PowerManager
import android.provider.Settings
import android.system.Os
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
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
import android.widget.LinearLayout
import android.widget.TextView
import android.window.OnBackInvokedDispatcher
import java.io.File
import kotlin.math.max
import kotlin.math.roundToInt

/**
 * The window: Android's WebView showing the reader page (web/index.html, app.js, app.css and pdf.js
 * in its sandboxed frame, the same files as the Mac app's), set up as GrapheneOS's PDF Viewer sets
 * up its own: JavaScript only for the app's own page, no file or content access, no network loads
 * (blockNetworkLoads), no cookies or cache, every request answered inside the app (Server) at the
 * app's own address `https://khana.invalid`, every navigation refused. There is no JavaScript
 * interface: the page reaches the app only through its requests (and the body port, Server).
 * Files are opened with the system's picker (ACTION_OPEN_DOCUMENT) and saved with its «save as»
 * screen (ACTION_CREATE_DOCUMENT, Exporter): the app has no storage permission. A file also comes from
 * another app, but only when the reader has switched that on (Opened).
 */
internal class MainActivity : Activity(), Exporter.Asker {
    /** The page (or a startup message), kept clear of system bars. */
    private lateinit var outer: LinearLayout
    private lateinit var root: FrameLayout
    private var web: PrivateWebView? = null
    private var pagePort: WebMessagePort? = null
    private var portThread: HandlerThread? = null
    private var picking: ValueCallback<Array<Uri>>? = null
    private var micRequest: PermissionRequest? = null
    private var saving: Exporter.Saved? = null
    private var screenOffReceiver: BroadcastReceiver? = null
    private var pageBarPainted = false
    private var barGround = BOOT_BLACK
    private var barInk = BOOT_INK

    /** The device is in dark mode (the page follows by itself: prefers-color-scheme). */
    private fun night(): Boolean = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    override fun onConfigurationChanged(c: Configuration) {
        super.onConfigurationChanged(c)
        // (the activity is not recreated for a change of mode: the colours around the page change here. A chosen page theme is
        // kept until the page supplies its updated colours: resetting to green here left the bar green when the page's colour
        // had not changed and was cached)
        val ground = if (pageBarPainted) barGround else BOOT_BLACK
        root.setBackgroundColor(ground)
        web?.setBackgroundColor(if (!pageBarPainted) BOOT_BLACK else if (night()) DARK_PAPER else Color.WHITE)
        applyBarColors(ground, if (pageBarPainted) barInk else BOOT_INK)
        web?.settings?.textZoom = letterSize()
        sendCut()
        applyFullScreen()
    }

    /** The letter size chosen in the phone's own settings, in percent: the page's letters follow it, also when it is
     *  changed while the app is open. */
    private fun letterSize(): Int = (resources.configuration.fontScale * 100).roundToInt().coerceIn(50, 300)

    /** A phone held sideways (a tablet, 600 dp and wider, keeps its bars: sideways is how it is usually held). */
    private fun landscape(): Boolean = resources.configuration.let { it.orientation == Configuration.ORIENTATION_LANDSCAPE && it.smallestScreenWidthDp < 600 }

    /** Sideways: the system bars hidden (they come back for a moment with a swipe from the edge); upright: shown as usual. */
    private fun applyFullScreen() {
        if (Build.VERSION.SDK_INT < 30) return
        val c = window.insetsController ?: return
        if (landscape()) {
            c.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            c.hide(WindowInsets.Type.systemBars())
        } else {
            c.show(WindowInsets.Type.systemBars())
        }
        outer.requestApplyInsets()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            Server.clearExpiredClipboard(this)
            applyFullScreen()
        }
    }

    /** The camera's corner at the side of the screen, in the page's pixels, so the page keeps its text clear of it. */
    private var cutLeft = 0
    private var cutRight = 0
    private fun setCut(left: Int, right: Int) {
        cutLeft = left
        cutRight = right
        sendCut()
    }

    private fun sendCut() {
        val d = resources.displayMetrics.density
        val dark = if (night()) "1" else "0"
        web?.evaluateJavascript("(function(el){el.style.setProperty('--cut-l','${(cutLeft / d).roundToInt()}px');el.style.setProperty('--cut-r','${(cutRight / d).roundToInt()}px');el.dataset.osdark='$dark';})(document.documentElement)", null)
    }

    @Suppress("DEPRECATION")
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        current = this
        // (a window made again by the phone gets its old intent again: that file is not opened a second time)
        if (saved == null) takeFile(intent)
        // Hardware accelerated window for smooth WebView rendering and 60/120Hz scrolling
        window.addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED)
        // (secure from the first moment; applyScreenGuard lifts it only if the reader chose so)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        outer = LinearLayout(this)
        outer.orientation = LinearLayout.VERTICAL
        outer.setBackgroundColor(BOOT_BLACK)
        // The page already has settings, export, font and speed controls. A second, empty native
        // toolbar wasted a full row, especially in landscape. Keep just the system-safe insets.
        root = FrameLayout(this)
        root.setBackgroundColor(BOOT_BLACK)
        outer.addView(root, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        // Held sideways the page fills the whole screen: the status and navigation bars are hidden (a swipe from the edge brings
        // them back for a moment), and the page goes under the camera's corner too, with only its text kept clear of it (--cut-l,
        // --cut-r). Before, a band of the bar's colour ran down the side and along the top.
        if (Build.VERSION.SDK_INT >= 30) window.attributes.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        else if (Build.VERSION.SDK_INT >= 28) window.attributes.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        outer.setOnApplyWindowInsetsListener { v, all ->
            if (Build.VERSION.SDK_INT >= 30) {
                val i = all.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                val c = all.getInsets(WindowInsets.Type.displayCutout())
                if (landscape()) {
                    v.setPadding(i.left, i.top, i.right, i.bottom)
                    setCut(max(0, c.left - i.left), max(0, c.right - i.right))
                } else {
                    v.setPadding(max(i.left, c.left), max(i.top, c.top), max(i.right, c.right), max(i.bottom, c.bottom))
                    setCut(0, 0)
                }
            } else {
                v.setPadding(all.systemWindowInsetLeft, all.systemWindowInsetTop, all.systemWindowInsetRight, all.systemWindowInsetBottom)
            }
            all
        }
        setContentView(outer)
        applyBarColors(BOOT_BLACK, BOOT_INK)
        applyFullScreen()
        if (Build.VERSION.SDK_INT >= 33) {
            // (the back gesture, Android 13 and newer; for an app made for Android 16 and newer the only way)
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT) { goBack() }
        }
        val screenOff = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context, intent: Intent) = lockIfImmediate()
        }
        screenOffReceiver = screenOff
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF), RECEIVER_NOT_EXPORTED)
        else registerReceiver(screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF))
        val old = webViewTooOld()
        if (old != null) {
            message(old)
            return
        }
        if (server != null) {
            applyScreenGuard()
            showPage()
            return
        }
        val wait = message("کتاب‌خوان آماده می‌شود…\nبار اول چند دقیقه طول می‌کشد (صداها و مدل‌ها باز می‌شوند).")
        Thread({
            val fail = try {
                start()
                null
            } catch (e: Exception) {
                e.toString()
            }
            runOnUiThread {
                // (1.29 deep check: a window closed meanwhile builds nothing; and «save as» is ready at once, not only after the
                // window was left and opened again)
                if (isDestroyed) return@runOnUiThread
                if (fail != null) wait.text = "کتاب‌خوان باز نشد:\n$fail"
                else {
                    showPage()
                    if (!isFinishing) Exporter.setAsker(this)
                }
            }
        }, "khana-start").start()
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        takeFile(intent)
    }

    /** A file from another app (Opened) waits there until the page asks for it: when it has started, after the app lock, or told so here. */
    private fun takeFile(intent: Intent?) {
        if (Opened.receive(this, intent)) web?.evaluateJavascript("window.khanaOpened && window.khanaOpened();", null)
    }

    private fun message(text: String): TextView {
        val t = TextView(this)
        t.text = text
        t.setTextColor(BOOT_INK)
        t.setBackgroundColor(BOOT_BLACK)
        t.gravity = Gravity.CENTER
        t.textSize = 18f
        t.setPadding(48, 48, 48, 48)
        fill(t)
        return t
    }

    private fun fill(v: View) {
        root.removeAllViews()
        root.addView(v, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
    }

    private fun webViewTooOld(): String? {
        val version = WebView.getCurrentWebViewPackage()?.versionName ?: return "Android System WebView روی این گوشی نیست."
        val major = version.substringBefore('.').toIntOrNull() ?: return "نسخه‌ی Android System WebView قابل تشخیص نیست. لطفاً آن را به‌روز کنید."
        return if (major < MIN_WEBVIEW_MAJOR) "WebView این گوشی قدیمی است ($version). لطفاً Android System WebView را به‌روز کنید." else null
    }

    /** Unpacks the page and the models (first start and after an update), then starts the core. */
    @Suppress("DEPRECATION")
    private fun start() {
        val pi = packageManager.getPackageInfo(packageName, 0)
        val app = File(filesDir, "app")
        // (1.29 deep check: one unpacking at a time; a second window opened during the first start unpacked into the same folder)
        synchronized(MainActivity::class.java) {
            if (server == null) Assets.unpack(this, app, "${if (Build.VERSION.SDK_INT >= 28) pi.longVersionCode else pi.versionCode.toLong()}-${pi.lastUpdateTime}")
        }
        val data = File(filesDir, "data")
        val out = File(filesDir, "saved")
        data.mkdirs()
        // (the core's temporary files, as std::env::temp_dir: the app's private cache)
        Os.setenv("TMPDIR", cacheDir.path, true)
        val ort = File(applicationInfo.nativeLibraryDir, "libonnxruntime.so")
        synchronized(MainActivity::class.java) {
            if (server == null) {
                Native.init(Native.utf8(data.path), Native.utf8(out.path), Native.utf8(File(app, "web").path),
                    Native.utf8(File(app, "models").path), Native.utf8(ort.path))
                server = Server(this)
                Exporter.unsaved(out)
            }
        }
        current = this
        applyScreenGuard()
        watchHeat()
    }

    /**
     * WebView subclass that forces keyboard incognito mode (no personalized learning / cloud sync), and that can be kept awake with its
     * window out of sight. Android slows a page down that nobody sees, and after a minute lets it stand still.
     */
    private class PrivateWebView(ctx: Context) : WebView(ctx) {
        private var windowSeen = View.VISIBLE
        private var away = false
        private var needed = false

        /** Its window went away (stopped), or is back. */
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

        override fun onCreateInputConnection(outAttrs: EditorInfo?): InputConnection? {
            val ic = super.onCreateInputConnection(outAttrs)
            if (outAttrs != null) outAttrs.imeOptions = outAttrs.imeOptions or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            return ic
        }
    }

    @Suppress("DEPRECATION")
    private fun showPage() {
        if (web != null) return
        CookieManager.getInstance().setAcceptCookie(false)
        // (developer's own build only: lets the computer on the USB cable drive the page for speed tests; DEV_TOOLS is
        //  false in every build that leaves this computer, so the compiler removes this line there)
        if (DEV_TOOLS) WebView.setWebContentsDebuggingEnabled(true)
        val w = PrivateWebView(this)
        web = w
        w.setNeeded(drawing != 0)
        CookieManager.getInstance().setAcceptThirdPartyCookies(w, false)
        w.setBackgroundColor(BOOT_BLACK)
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
            safeBrowsingEnabled = false // (it would ask Google's servers about pages)
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            if (Build.VERSION.SDK_INT >= 33) isAlgorithmicDarkeningAllowed = false
            mediaPlaybackRequiresUserGesture = false // (reading aloud plays page after page)
            textZoom = letterSize()
        }
        // Block Android Autofill and Android System Intelligence (ContentCapture) from reading book text or passwords.
        w.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        if (Build.VERSION.SDK_INT >= 29) w.importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
        w.webViewClient = Client()
        w.webChromeClient = Chrome()
        w.overScrollMode = View.OVER_SCROLL_IF_CONTENT_SCROLLS
        w.isVerticalScrollBarEnabled = false
        w.isHorizontalScrollBarEnabled = false
        w.setDownloadListener { _, _, _, _, _ -> } // (nothing is downloaded)
        fill(w)
        w.loadUrl(START)
    }

    /** Gives the reader page (and only it: the main frame, at the app's address) its body port. */
    private fun givePort(w: WebView) {
        val s = server ?: return
        s.clearBodies()
        pagePort?.close()
        val thread = portThread ?: HandlerThread("khana-port").also { it.start(); portThread = it }
        val (ours, page) = w.createWebMessageChannel()
        pagePort = ours
        ours.setWebMessageCallback(object : WebMessagePort.WebMessageCallback() {
            override fun onMessage(port: WebMessagePort, m: WebMessage) = s.onPortMessage(port, m)
        }, Handler(thread.looper))
        w.postWebMessage(WebMessage("khana-port:" + s.token, arrayOf(page)), Uri.parse(Server.ORIGIN))
    }

    private inner class Client : WebViewClient() {
        override fun shouldInterceptRequest(view: WebView, req: WebResourceRequest): WebResourceResponse = try {
            server!!.handle(req)
        } catch (_: Exception) {
            Server.refuse()
        }

        override fun shouldOverrideUrlLoading(view: WebView, req: WebResourceRequest): Boolean {
            // every navigation refused (links are not followed, the page is not left), except the
            // isolated pdf.js sandbox frame on its own synthetic host
            val u = req.url
            val frame = !req.isForMainFrame &&
                u.scheme == "https" &&
                u.host == Server.PDF_HOST &&
                (u.port == -1 || u.port == 443) &&
                u.userInfo == null &&
                u.path == FRAME_PATH
            return !frame
        }

        override fun onPageFinished(view: WebView, url: String?) {
            if (url == START) givePort(view)
            sendCut()
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            server?.clearBodies()
            // the page's process ended (out of memory, a crash): a new WebView with the page again
            pagePort?.close()
            pagePort = null
            root.removeView(view)
            view.destroy()
            web = null
            showPage()
            return true
        }
    }

    private inner class Chrome : WebChromeClient() {
        // (the page's and pdf.js's console lines are not passed to the system log, which would otherwise keep them, in the public
        // download: true says «handled». A developer's own build lets them through.)
        override fun onConsoleMessage(m: ConsoleMessage?): Boolean = !DEV_TOOLS

        override fun onShowFileChooser(view: WebView, cb: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
            picking?.onReceiveValue(null)
            picking = cb
            val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
            if (params.acceptTypes?.any { it?.contains("audio/") == true } == true) i.setType("audio/*")
            // (several pictures at once are the pages of one document)
            else i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
            try {
                startActivityForResult(i, PICK_FILE)
            } catch (_: Exception) {
                picking = null
                return false
            }
            return true
        }

        override fun onPermissionRequest(req: PermissionRequest) {
            // the microphone only, only for the reader page («صدای من»: recording a sample)
            val onlyMic = req.resources.size == 1 && req.resources[0] == PermissionRequest.RESOURCE_AUDIO_CAPTURE
            if (!onlyMic || req.origin.toString().removeSuffix("/") != Server.ORIGIN) {
                req.deny()
            } else if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                req.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
            } else {
                micRequest?.deny()
                micRequest = req
                requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), ASK_MIC)
            }
        }
    }

    /** Exporter.Asker: the «save as» screen for a file the core made. */
    override fun ask(s: Exporter.Saved) {
        if (Server.isLocked()) {
            Exporter.askAborted()
            return
        }
        saving = s
        val i = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(s.mime)
            .putExtra(Intent.EXTRA_TITLE, s.file.name)
        try {
            startActivityForResult(i, SAVE)
        } catch (_: Exception) {
            saving = null
            Exporter.chosen(this, s, null)
        }
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val u = if (result == RESULT_OK) data?.data else null
        val pick = picking
        val save = saving
        if (request == PICK_FILE && pick != null) {
            picking = null
            val several = if (result == RESULT_OK) data?.clipData else null
            pick.onReceiveValue(if (several != null) Array(several.itemCount) { several.getItemAt(it).uri } else if (u != null) arrayOf(u) else null)
        } else if (request == SAVE && save != null) {
            saving = null
            Exporter.chosen(this, save, u)
        } else {
            super.onActivityResult(request, result, data)
        }
    }

    override fun onRequestPermissionsResult(request: Int, perms: Array<String>, results: IntArray) {
        if (request != ASK_MIC) return
        val mic = micRequest ?: return
        if (results.isNotEmpty() && results[0] == PackageManager.PERMISSION_GRANTED) mic.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
        else mic.deny()
        micRequest = null
    }

    /**
     * The phone's own word on how hot it is (Android 10 and newer) is passed to the core, which slows its heavy work when the
     * phone is hot and waits when it is very hot (tts::cool_down): a phone that overheats shuts apps down, or itself.
     */
    private fun watchHeat() {
        if (Build.VERSION.SDK_INT < 29) return
        try {
            getSystemService(PowerManager::class.java).addThermalStatusListener(mainExecutor) { status ->
                val level = heatLevel(status)
                Thread({
                    try {
                        Native.send("POST", "/api/heat", "level=$level", Native.token(), Native.utf8("{}"))
                    } catch (_: Throwable) {
                        // (the core is not ready yet: the next change tells it)
                    }
                }, "khana-heat").start()
            }
        } catch (_: Throwable) {
            // (no thermal service on this phone: the work goes on as usual)
        }
    }

    private fun applyBarColors(ground: Int, ink: Int) {
        barGround = ground
        barInk = ink
        outer.setBackgroundColor(ground)
        val light = 0.299 * Color.red(ground) + 0.587 * Color.green(ground) + 0.114 * Color.blue(ground) > 150
        if (Build.VERSION.SDK_INT >= 30) {
            val f = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (light) f else 0, f)
        }
    }

    override fun onStart() {
        super.onStart()
        web?.setAway(false)
    }

    override fun onResume() {
        super.onResume()
        web?.setAway(false)
        if (server != null) {
            applyScreenGuard()
            Exporter.setAsker(this)
        }
    }

    override fun onPause() {
        if (saving == null) Exporter.setAsker(null) // (the «save as» screen itself pauses this window)
        super.onPause()
    }

    override fun onStop() {
        web?.setAway(true)
        super.onStop()
        if (picking == null && saving == null && !isChangingConfigurations) lockIfImmediate()
    }

    /** If App Lock is configured for immediate lock (timeout == 0), lock right away on background or screen-off. */
    private fun lockIfImmediate() {
        val s = server ?: return
        try {
            val token = Native.utf8(s.token)
            val state = Native.text(Native.ask("GET", "/api/lock_status", "", token, null).body).replace(" ", "")
            if ("\"enabled\":true" in state && "\"locked\":false" in state && "\"timeout\":0" in state) {
                Native.send("POST", "/api/lock_now", "", token, null)
                ReadService.stop()
                AudioFileService.stop()
                Server.clearClipboard(this)
                applyScreenGuard()
                runOnUiThread { web?.evaluateJavascript("window.khanaLockHit && window.khanaLockHit();", null) }
            }
        } catch (_: Throwable) { }
    }

    /** (Android 12 and older; newer ones: the callback in onCreate) */
    @Suppress("OVERRIDE_DEPRECATION")
    override fun onBackPressed() = goBack()

    /** Back (the gesture from either edge, or the button): the page decides first (close a menu or a window); only when it has
     *  nothing to close does the app go down (the document stays open; a job keeps running). */
    private fun goBack() {
        val w = web
        if (w == null) {
            moveTaskToBack(true)
            return
        }
        w.evaluateJavascript("window.khanaBack ? window.khanaBack() : false") { v -> if (v != "true") moveTaskToBack(true) }
    }

    override fun onDestroy() {
        screenOffReceiver?.let { try { unregisterReceiver(it) } catch (_: Throwable) { } }
        screenOffReceiver = null
        if (current === this) {
            current = null
            // (what another app lent this window ends with it; a newer window's file is left alone)
            if (isFinishing) Opened.clear()
        }
        val s = server
        s?.clearBodies()
        Exporter.setAsker(null)
        if (isFinishing) Server.clearClipboard(this)
        if (isFinishing && s != null && !ReadService.reading()) {
            // (the window is ending: the open book is let go, its text overwritten, not left for the process's remaining life)
            try {
                Native.send("POST", "/api/close", "", Native.utf8(s.token), null)
            } catch (_: RuntimeException) {
                // (nothing more to do)
            }
        }
        picking?.onReceiveValue(null)
        picking = null
        micRequest?.deny()
        micRequest = null
        pagePort?.close()
        portThread?.quitSafely()
        portThread = null
        web?.apply {
            clearCache(true)
            clearHistory()
            clearFormData()
            destroy()
        }
        web = null
        super.onDestroy()
    }

    companion object {
        /** The developer's own build only (the page can be driven over USB with USB debugging switched on): false by default, so every
         *  build that leaves this computer is safe; android/build.sh switches it on only for KHANA_DEV=1, into a separately named APK. */
        const val DEV_TOOLS = false

        private const val START = Server.ORIGIN + "/"
        /** the pdf.js frame, the one page the reader page may load into a frame */
        private const val FRAME_PATH = "/pdfjs/frame.html"
        /** (as GrapheneOS's PDF Viewer: an older WebView is not used) */
        private const val MIN_WEBVIEW_MAJOR = 133
        private const val PICK_FILE = 1
        private const val ASK_MIC = 2
        private const val SAVE = 3

        // Pure black startup background so launching the app never flashes white before the page theme paints.
        private const val BOOT_BLACK = Color.BLACK
        private val BOOT_INK = Color.rgb(235, 238, 244)
        private val DARK_PAPER = Color.rgb(16, 20, 27)

        @Volatile private var server: Server? = null
        @Volatile private var current: MainActivity? = null

        /** Android's thermal status (0 none, 1 light, 2 moderate, 3 severe, 4 critical and more) as the core's four levels. */
        fun heatLevel(status: Int): Int = if (status >= 4) 3 else if (status == 3) 2 else if (status == 2) 1 else 0

        /** The system-bar margins in the page's own colours, so they match «رنگ پس‌زمینه»; the status bar's icons
         *  dark on a light bar and light on a dark one. */
        fun paintBar(ground: Int, ink: Int) {
            val a = current ?: return
            a.runOnUiThread {
                a.pageBarPainted = true
                a.applyBarColors(ground, ink)
            }
        }

        fun openBatterySettings() {
            val a = current ?: return
            a.runOnUiThread {
                try {
                    a.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
                } catch (_: Exception) {
                    try {
                        a.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", a.packageName, null)))
                    } catch (_: Exception) { }
                }
            }
        }

        @Suppress("DEPRECATION")
        fun clearWebData() {
            val a = current ?: return
            a.runOnUiThread {
                try {
                    a.web?.apply {
                        clearCache(true)
                        clearHistory()
                        clearFormData()
                    }
                    WebStorage.getInstance().deleteAllData()
                    CookieManager.getInstance().removeAllCookies(null)
                } catch (_: Throwable) { }
            }
        }

        /**
         * The screen guard: unless the reader allows screenshots in Settings, the window is marked secure. Then no other app can
         * photograph or record this screen (a screen recorder, a «screen sharing» app), and the list of recent apps shows a blank
         * card instead of the page being read. Asked again whenever the settings are saved (Server).
         */
        fun applyScreenGuard() {
            val a = current ?: return
            val allow = !Server.isLocked() && try {
                "\"allowScreenshots\":true" in Native.text(Native.ask("GET", "/api/init", "", Native.token(), null).body).replace(" ", "")
            } catch (_: Throwable) {
                false
            }
            a.runOnUiThread {
                if (allow) a.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                else a.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                // (Android 14 and newer: apps that use the «accessibility» permission without being a real aid, a common way spying
                // apps read the screen, no longer see the book's text; TalkBack and other real aids for the blind still read it)
                if (Build.VERSION.SDK_INT >= 34) {
                    a.outer.setAccessibilityDataSensitive(if (allow) View.ACCESSIBILITY_DATA_SENSITIVE_AUTO else View.ACCESSIBILITY_DATA_SENSITIVE_YES)
                }
            }
        }

        const val READING = 1
        const val MAKING_A_FILE = 2
        /** who needs the page to draw just now */
        @Volatile private var drawing = 0

        /**
         * A scanned page has no text of its own: the reader page draws it (pdf.js), and the core reads the drawing. That is needed with the
         * app away or the screen off too: a scan read aloud fell silent there after a page or two, and a file being made stood still. So for
         * as long as [who] waits for a drawing the page is kept awake; after it, it sleeps again.
         */
        fun drawPages(who: Int, on: Boolean) {
            synchronized(this) {
                val now = if (on) drawing or who else drawing and who.inv()
                if (now == drawing) return
                drawing = now
            }
            val a = current ?: return
            a.runOnUiThread { a.web?.setNeeded(drawing != 0) }
        }

        /** Keeps the screen awake while an MP3/PDF export is running in the foreground so Android does not
         *  demote the process out of top-app onto throttled efficiency cores when the screen times out. */
        fun setKeepScreenOn(on: Boolean) {
            val a = current ?: return
            a.runOnUiThread {
                if (on) a.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                else a.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
        }
    }
}
