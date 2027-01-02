package org.khana.reader

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.OpenableColumns
import android.provider.Settings
import android.system.Os
import android.util.Base64
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.webkit.WebView
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedDispatcher
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import kotlin.math.max
import org.json.JSONArray
import org.json.JSONObject
import org.khana.reader.ui.CoreClient
import org.khana.reader.ui.DialogGuard
import org.khana.reader.ui.GuideAndAboutDialogs
import org.khana.reader.ui.HomeScreen
import org.khana.reader.ui.LockScreen
import org.khana.reader.ui.PdfSandbox
import org.khana.reader.ui.ReaderScreen
import org.khana.reader.ui.ShelfCatalog
import org.khana.reader.ui.SpeechPracticeDialogs
import org.khana.reader.ui.Theme
import org.khana.reader.ui.ToolsAndSettingsDialogs
import org.khana.reader.ui.VoiceAndPronunciationDialogs

/**
 * Native Kotlin Android shell for Ketab Khan (GrapheneOS hardening architecture):
 *  - 100% Native Android SDK Views for all UI (Home, Shelf, Reader, Voice, Pronunciation, Settings, Lock).
 *  - ZERO main-UI WebView, ZERO web/app.js, ZERO android.js, ZERO @JavascriptInterface.
 *  - Untrusted PDF parsing runs inside a tiny invisible isolated `PdfSandbox` WebView
 *    (`https://khana-pdf.invalid/pdfjs/frame.html`) with strict GrapheneOS CSP & process isolation.
 *  - Files are opened/saved exclusively via Android SAF (no storage permission, no INTERNET permission).
 */
internal class MainActivity : Activity(), Exporter.Asker {
    private lateinit var outer: LinearLayout
    private lateinit var root: FrameLayout
    private lateinit var pdfHost: FrameLayout
    private lateinit var uiHost: FrameLayout
    private lateinit var theme: Theme

    private var core: CoreClient? = null
    private var pdfSandbox: PdfSandbox? = null
    private var lockScreen: LockScreen? = null
    private var readerScreen: ReaderScreen? = null

    private var settings: JSONObject = JSONObject()
    private var voices: JSONArray = JSONArray()
    private var lockStatus: JSONObject = JSONObject()
    private var recentCopyKeys: Set<String> = emptySet()
    private var canListen = false
    private var appVersion = "2.05"
    @Volatile private var isLockedUi = false
    @Volatile private var immediateLock = false
    @Volatile private var currentPdfId = 0
    private val openingDoc = AtomicBoolean(false)
    private val guardGen = AtomicInteger(0)

    private var pendingMicAction: (() -> Unit)? = null
    private var saving: Exporter.Saved? = null
    private var pickingExternal = false
    private var screenOffReceiver: BroadcastReceiver? = null
    private var blockedOldWebView = false

    private fun night(): Boolean = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    private fun landscape(): Boolean = resources.configuration.let {
        it.orientation == Configuration.ORIENTATION_LANDSCAPE && it.smallestScreenWidthDp < 600
    }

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

    override fun onConfigurationChanged(c: Configuration) {
        super.onConfigurationChanged(c)
        if (settings.optString("theme", "auto") == "auto") {
            applyThemeFromSettings()
            if (readerScreen != null) readerScreen?.applyTheme()
            else if (!isLockedUi && coreReady.get()) showHome()
        } else {
            applyBarColors(theme.bg)
        }
        applyFullScreen()
    }

    override fun dispatchTouchEvent(ev: MotionEvent?): Boolean {
        if ((isLockedUi || DialogGuard.screenSecure) && DialogGuard.isObscuredTouch(ev)) return true
        if (ev?.action == MotionEvent.ACTION_DOWN && !isLockedUi) core?.touchActivity()
        return super.dispatchTouchEvent(ev)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            Server.clearExpiredClipboard(this)
            applyFullScreen()
        }
    }

    @Suppress("DEPRECATION")
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        Closed.cancel()
        current = this
        if (saved == null) takeFile(intent)

        window.addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        if (Build.VERSION.SDK_INT >= 31) window.setHideOverlayWindows(true)

        theme = Theme(this)
        theme.apply("auto", false, 19f, 1.7f, isNight = night())

        outer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutDirection = View.LAYOUT_DIRECTION_RTL
            setBackgroundColor(BOOT_BLACK)
            filterTouchesWhenObscured = true
            if (Build.VERSION.SDK_INT >= 34) setAccessibilityDataSensitive(View.ACCESSIBILITY_DATA_SENSITIVE_YES)
        }
        root = FrameLayout(this).apply {
            setBackgroundColor(BOOT_BLACK)
            filterTouchesWhenObscured = true
        }
        pdfHost = FrameLayout(this).apply {
            filterTouchesWhenObscured = true
        }
        uiHost = FrameLayout(this).apply {
            layoutDirection = View.LAYOUT_DIRECTION_RTL
            filterTouchesWhenObscured = true
        }
        root.addView(pdfHost, FrameLayout.LayoutParams(1, 1))
        root.addView(uiHost, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        outer.addView(root, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        if (Build.VERSION.SDK_INT >= 30) window.attributes.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        else if (Build.VERSION.SDK_INT >= 28) window.attributes.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES

        outer.setOnApplyWindowInsetsListener { v, all ->
            if (Build.VERSION.SDK_INT >= 30) {
                val i = all.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                val c = all.getInsets(WindowInsets.Type.displayCutout())
                v.setPadding(max(i.left, c.left), max(i.top, c.top), max(i.right, c.right), max(i.bottom, c.bottom))
            } else {
                v.setPadding(all.systemWindowInsetLeft, all.systemWindowInsetTop, all.systemWindowInsetRight, all.systemWindowInsetBottom)
            }
            all
        }
        setContentView(outer)
        applyBarColors(BOOT_BLACK)
        applyFullScreen()

        if (Build.VERSION.SDK_INT >= 33) {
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
            blockedOldWebView = true
            showBootMessage(old)
            return
        }

        if (coreReady.get()) {
            onCoreStarted()
            return
        }
        val wait = showBootMessage("کتاب‌خوان آماده می‌شود…\nبار اول چند لحظه طول می‌کشد (صداها و مدل‌ها باز می‌شوند).")
        Thread({
            val fail = try {
                startCore()
                null
            } catch (e: Exception) {
                e.toString()
            }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                if (fail != null) wait.text = "کتاب‌خوان باز نشد:\n$fail"
                else onCoreStarted()
            }
        }, "khana-start").start()
    }

    @Suppress("DEPRECATION")
    private fun startCore() {
        val pi = packageManager.getPackageInfo(packageName, 0)
        val app = File(filesDir, "app")
        synchronized(MainActivity::class.java) {
            if (!coreReady.get()) {
                Assets.unpack(this, app, "${if (Build.VERSION.SDK_INT >= 28) pi.longVersionCode else pi.versionCode.toLong()}-${pi.lastUpdateTime}")
                val data = File(filesDir, "data")
                val out = File(filesDir, "saved")
                data.mkdirs()
                Os.setenv("TMPDIR", cacheDir.path, true)
                val ort = File(applicationInfo.nativeLibraryDir, "libonnxruntime.so")
                Native.init(
                    Native.utf8(data.path),
                    Native.utf8(out.path),
                    Native.utf8(File(app, "web").path),
                    Native.utf8(File(app, "models").path),
                    Native.utf8(ort.path),
                )
                Exporter.unsaved(out)
                coreReady.set(true)
            }
        }
        runOnUiThread { if (!isDestroyed && !isFinishing) current = this }
        applyScreenGuard()
        watchHeat()
    }

    private fun onCoreStarted() {
        if (isDestroyed) return
        if (!isFinishing) Exporter.setAsker(this)
        if (core == null) {
            core = CoreClient(this) { showLockedState() }
        }
        if (pdfSandbox == null) {
            pdfSandbox = PdfSandbox(this, pdfHost).also {
                it.setNeeded(drawing != 0)
                it.start()
            }
        }
        bootstrapUi()
    }

    private fun updateLockMeta(status: JSONObject) {
        lockStatus = status
        immediateLock = status.optBoolean("enabled", false) && !status.optBoolean("locked", true) && status.optInt("timeout", -1) == 0
        readerScreen?.updateLockEnabled(status.optBoolean("enabled", false))
    }

    private fun bootstrapUi() {
        val c = core ?: return
        c.getJson("/api/lock_status") { lockRes ->
            if (isDestroyed) return@getJson
            updateLockMeta(lockRes.json ?: JSONObject())
            if (lockStatus.optBoolean("locked", false)) {
                showLockedState()
                return@getJson
            }
            isLockedUi = false
            loadInitAndHome()
        }
    }

    private fun loadInitAndHome() {
        val c = core ?: return
        c.getJson("/api/init") { initRes ->
            if (isDestroyed) return@getJson
            if (initRes.locked) {
                showLockedState()
                return@getJson
            }
            val j = initRes.json ?: JSONObject()
            settings = j.optJSONObject("settings") ?: JSONObject()
            voices = j.optJSONArray("voices") ?: JSONArray()
            canListen = j.optBoolean("canListen", false)
            appVersion = j.optString("version", "2.05")
            applyThemeFromSettings()
            applyScreenGuard()

            // Reattach running export monitor if app reopened mid-export
            val jobObj = j.optJSONObject("job")
            val jobId = jobObj?.optString("id").orEmpty()
            if (jobId.isNotEmpty()) {
                ToolsAndSettingsDialogs.showJobMonitor(this, theme, c, jobId, pdf = pdfSandbox, pdfId = currentPdfId, docId = jobObj?.optString("docId").orEmpty())
            }

            c.getJson("/api/recent") { recRes ->
                if (isDestroyed || isLockedUi) return@getJson
                val arr = recRes.json?.optJSONArray("keys") ?: JSONArray()
                val keys = HashSet<String>()
                for (i in 0 until arr.length()) keys.add(arr.optString(i))
                recentCopyKeys = keys
                if (readerScreen == null) showHome()
                else readerScreen?.refreshControlLabels()
                checkOpenedFromOtherApp()
            }
        }
    }

    private fun applyThemeFromSettings() {
        val t = settings.optString("theme", "auto")
        val lv = settings.optBoolean("lowVision", false)
        val bt = settings.optBoolean("boldText", false)
        val fs = settings.optDouble("fontSize", 19.0).toFloat()
        val lh = settings.optDouble("lineHeight", 1.7).toFloat()
        val fnt = settings.optString("font", "vazir")
        theme.apply(t, lv, fs, lh, isNight = night(), font = fnt, boldTextWeight = bt)
        root.setBackgroundColor(theme.bg)
        applyBarColors(theme.bg)
    }

    private fun showLockedState() {
        if (isDestroyed) return
        isLockedUi = true
        immediateLock = false
        guardGen.incrementAndGet()
        DialogGuard.updateScreenSecurity(true)
        DialogGuard.dismissAll()
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        if (Build.VERSION.SDK_INT >= 31) window.setHideOverlayWindows(true)
        if (Build.VERSION.SDK_INT >= 34) outer.setAccessibilityDataSensitive(View.ACCESSIBILITY_DATA_SENSITIVE_YES)
        Server.clearClipboard(this)
        Exporter.wipeOneShotExports(this)
        VoiceAndPronunciationDialogs.stopPreview()
        SpeechPracticeDialogs.stopAll()
        ReadService.stop()
        ReadService.forget(this)
        AudioFileService.stop()
        pdfSandbox?.cancelPassword()
        pdfSandbox?.reset()
        closeReaderInternal(closeCoreDoc = false)
        settings = JSONObject()
        voices = JSONArray()
        recentCopyKeys = emptySet()
        lockScreen?.scrubInputs()
        val ls = LockScreen(
            this,
            theme,
            core ?: return,
            onUnlocked = {
                isLockedUi = false
                bootstrapUi()
            },
            onForgotten = {
                isLockedUi = false
                bootstrapUi()
            },
        )
        lockScreen = ls
        setUiView(ls.buildView(lockStatus.optInt("wait", 0)))
    }

    private fun showHome() {
        val c = core ?: return
        val hs = HomeScreen(
            ctx = this,
            theme = theme,
            core = c,
            onPickFile = { launchFilePicker(PICK_FILE, "*/*", multiple = true) },
            onOpenTyped = { title, txt, fg -> openTypedText(title, txt, fg) },
            onOpenShelfBook = { book -> openShelfBook(book, autoPlay = false) },
            onOpenRecentKey = { key, name, page -> openRecentCopy(key, name, page, fromPlaylist = false, autoPlay = false) },
            onAddToPlaylist = { key, name -> addBookToPlaylist(key, name) },
            onOpenMyFiles = { ToolsAndSettingsDialogs.showMyFilesDialog(this, theme, c) },
            onOpenPlaylist = {
                val pl = settings.optJSONArray("playlist") ?: JSONArray()
                ToolsAndSettingsDialogs.showPlaylistDialog(
                    this,
                    theme,
                    pl,
                    onPlayItem = { key, name -> openPlaylistBook(key, name, autoPlay = true) },
                    onSavePlaylist = { updated -> savePlaylist(updated) },
                )
            },
            onOpenSpeechPractice = { openSpeechPracticeDialog() },
            onOpenGuide = {
                GuideAndAboutDialogs.showGuideDialog(this, theme) { title, txt ->
                    openTypedText(title, txt, finglish = false, autoPlay = true)
                }
            },
            onOpenAbout = {
                GuideAndAboutDialogs.showAboutDialog(this, theme, c, appVersion)
            },
            onOpenOlduzBio = {
                GuideAndAboutDialogs.showOlduzBioDialog(this, theme) { title, txt ->
                    openTypedText(title, txt, finglish = false, autoPlay = true)
                }
            },
            onOpenSettings = { openSettingsDialog() },
            onLockNow = { lockNow() },
        )
        setUiView(hs.buildView(settings, lockStatus.optBoolean("enabled", false), recentCopyKeys))
    }

    private fun openSettingsDialog() {
        val c = core ?: return
        c.getJson("/api/lock_status") { lr ->
            if (isDestroyed || isLockedUi) return@getJson
            updateLockMeta(lr.json ?: lockStatus)
            ToolsAndSettingsDialogs.showSettingsDialog(
                ctx = this,
                theme = theme,
                core = c,
                settings = settings,
                lockStatus = lockStatus,
                version = appVersion,
                onSettingsUpdated = { updated ->
                    settings = updated
                    applyThemeFromSettings()
                    if (readerScreen != null) {
                        readerScreen?.applyTheme()
                        readerScreen?.refreshControlLabels()
                        readerScreen?.syncPlaybackIfActive()
                    } else showHome()
                },
                onLockChanged = {
                    c.getJson("/api/lock_status") { r2 ->
                        if (isDestroyed || isLockedUi) return@getJson
                        updateLockMeta(r2.json ?: lockStatus)
                        if (readerScreen == null) showHome()
                    }
                },
                onImportBackupPick = { launchFilePicker(PICK_BACKUP, "*/*", multiple = false) },
                onImportLexiconPick = { launchFilePicker(PICK_LEXICON, "*/*", multiple = false) },
                onEditLexiconWord = { w -> openPronunciationDialog(w) },
                onOpenVoices = { openVoicePickerDialog() },
                onOpenGuide = {
                    GuideAndAboutDialogs.showGuideDialog(this, theme) { title, txt ->
                        openTypedText(title, txt, finglish = false, autoPlay = true)
                    }
                },
                onOpenAbout = {
                    GuideAndAboutDialogs.showAboutDialog(this, theme, c, appVersion)
                },
                voices = voices,
                onLockNow = { lockNow() },
                onForgotten = {
                    closeReaderInternal(closeCoreDoc = false)
                    bootstrapUi()
                },
            )
        }
    }

    private fun openSpeechPracticeDialog() {
        val c = core ?: return
        SpeechPracticeDialogs.showHub(
            ctx = this,
            theme = theme,
            core = c,
            settingsProvider = { settings },
            canRecordMic = hasMicInManifest(),
            requestMic = { act -> requestMicPermission(act) },
            onSettingsUpdated = { updated ->
                settings = updated
                readerScreen?.refreshControlLabels()
                readerScreen?.syncPlaybackIfActive()
            },
        )
    }

    private fun lockNow() {
        val c = core ?: return
        c.postJson("/api/lock_now", JSONObject()) {
            showLockedState()
        }
    }

    private fun openShelfBook(book: ShelfCatalog.Book, autoPlay: Boolean) {
        if (!openingDoc.compareAndSet(false, true)) return
        val f = File(filesDir, "app/web/books/${book.file}")
        if (!f.isFile) {
            openingDoc.set(false)
            Toast.makeText(this, "فایل کتاب در بسته پیدا نشد.", Toast.LENGTH_LONG).show()
            return
        }
        closeReaderInternal(closeCoreDoc = false)
        val savedPage = settings.optJSONObject("recent")?.optJSONObject(book.file)?.optInt("p", 1) ?: 1
        val wait = showBootMessage("در حال باز کردن «${book.title}»…")
        core?.runBg {
            try {
                val bytes = try { f.readBytes() } catch (_: Exception) { null }
                if (bytes == null) {
                    runOnUiThread { Toast.makeText(this, "خواندن کتاب ممکن نشد.", Toast.LENGTH_LONG).show(); showHome() }
                    return@runBg
                }
                openBytesDocument(bytes, book.file, book.title, book.file, savedPage, saveCopy = false, autoPlay = autoPlay, statusView = wait)
            } finally {
                openingDoc.set(false)
            }
        } ?: openingDoc.set(false)
    }

    private fun openRecentCopy(key: String, name: String, page: Int, fromPlaylist: Boolean, autoPlay: Boolean) {
        if (!openingDoc.compareAndSet(false, true)) return
        closeReaderInternal(closeCoreDoc = false)
        val wait = showBootMessage("در حال باز کردن «$name»…")
        val c = core ?: run { openingDoc.set(false); return }
        c.runBg {
            try {
                val q = "key=${c.enc(key)}" + if (fromPlaylist) "&of=playlist" else ""
                val res = c.getBytesSync("/api/recent_book", q)
                val bytes = res.bytes
                if (!res.ok || bytes == null || bytes.isEmpty()) {
                    runOnUiThread { Toast.makeText(this, res.error ?: "نسخه‌ی این کتاب پیدا نشد.", Toast.LENGTH_LONG).show(); showHome() }
                    return@runBg
                }
                openBytesDocument(bytes, name, name.substringBeforeLast('.').ifEmpty { name }, key, page, saveCopy = false, autoPlay = autoPlay, statusView = wait)
            } finally {
                openingDoc.set(false)
            }
        }
    }

    private fun openPlaylistBook(key: String, name: String, autoPlay: Boolean) {
        val shelf = ShelfCatalog.findByFile(key)
        if (shelf != null) openShelfBook(shelf, autoPlay)
        else {
            val page = settings.optJSONObject("recent")?.optJSONObject(key)?.optInt("p", 1) ?: 1
            openRecentCopy(key, name, page, fromPlaylist = true, autoPlay = autoPlay)
        }
    }

    private fun openTypedText(title: String, text: String, finglish: Boolean, autoPlay: Boolean = false) {
        if (!openingDoc.compareAndSet(false, true)) return
        closeReaderInternal(closeCoreDoc = false)
        val c = core ?: run { openingDoc.set(false); return }
        val wait = showBootMessage("در حال آماده‌سازی متن…")
        c.runBg {
            try {
                val raw = Native.utf8(text)
                val q = "name=${c.enc(title)}&source=typed" + if (finglish) "&finglish=1" else ""
                val res = c.postBytesSync("/api/open", raw, q, wipeInput = true)
                val j = res.json
                runOnUiThread {
                    if (isDestroyed || isLockedUi) return@runOnUiThread
                    if (res.ok && j != null) {
                        openReaderScreen(j, bookKey = "", fileName = title, displayTitle = title, pdfId = 0, initialPage = 1, autoPlay = autoPlay)
                    } else {
                        wait.text = res.error ?: "باز کردن متن ممکن نشد."
                        Toast.makeText(this, res.error ?: "باز کردن متن ممکن نشد.", Toast.LENGTH_LONG).show()
                        showHome()
                    }
                }
            } finally {
                openingDoc.set(false)
            }
        }
    }

    private fun openSelectedUris(uris: List<Uri>) {
        if (uris.isEmpty() || !openingDoc.compareAndSet(false, true)) return
        closeReaderInternal(closeCoreDoc = false)
        val c = core ?: run { openingDoc.set(false); return }
        val wait = showBootMessage("در حال خواندن فایل…")
        c.runBg {
            try {
                val names = uris.map { queryDisplayName(it) }
                val allImages = uris.indices.all { i -> isImageFile(names[i], contentResolver.getType(uris[i])) }
                if (allImages) {
                    openImageUris(uris, names.first(), wait)
                    return@runBg
                }
                val uri = uris.first()
                val fileName = names.first()
                val bytes = readUriBytes(uri, MAX_DOC_BYTES)
                if (bytes == null) {
                    runOnUiThread { Toast.makeText(this, "فایل خوانده نشد یا بزرگ‌تر از ۳۰۰ مگابایت است.", Toast.LENGTH_LONG).show(); showHome() }
                    return@runBg
                }
                val key = makePlaceKey(fileName, bytes.size)
                val savedPage = settings.optJSONObject("recent")?.optJSONObject(key)?.optInt("p", 1) ?: 1
                val allowRecentCopy = settings.optBoolean("recentCopies", false)
                openBytesDocument(bytes, fileName, fileName.substringBeforeLast('.').ifEmpty { fileName }, key, savedPage, saveCopy = allowRecentCopy, autoPlay = false, statusView = wait)
            } finally {
                openingDoc.set(false)
            }
        }
    }

    private fun openImageUris(uris: List<Uri>, title: String, statusView: TextView) {
        val c = core ?: return
        val pagesArr = JSONArray()
        for ((idx, u) in uris.withIndex()) {
            runOnUiThread { statusView.text = "در حال تشخیص متن تصویر ${Theme.faDigits(idx + 1)} از ${Theme.faDigits(uris.size)}…" }
            val gray = decodeUriToGrayPayload(u) ?: continue
            val res = c.postBytesSync("/api/ocr_image", gray, wipeInput = true)
            val paras = res.json?.optJSONArray("paragraphs") ?: JSONArray()
            pagesArr.put(paras)
        }
        if (pagesArr.length() == 0) {
            runOnUiThread { Toast.makeText(this, "متنی از تصاویر خوانده نشد.", Toast.LENGTH_LONG).show(); showHome() }
            return
        }
        val res = c.postJsonSync("/api/open_pages", JSONObject().put("pages", pagesArr), "name=${c.enc(title)}")
        val j = res.json
        runOnUiThread {
            if (isDestroyed || isLockedUi) return@runOnUiThread
            if (res.ok && j != null) openReaderScreen(j, "", title, title, 0, 1, autoPlay = false)
            else { Toast.makeText(this, res.error ?: "تصاویر باز نشد.", Toast.LENGTH_LONG).show(); showHome() }
        }
    }

    private fun openBytesDocument(
        bytes: ByteArray,
        fileName: String,
        displayTitle: String,
        bookKey: String,
        initialPage: Int,
        saveCopy: Boolean,
        autoPlay: Boolean,
        statusView: TextView,
    ) {
        val c = core ?: return
        val sb = pdfSandbox
        try {
            val isPdf = fileName.lowercase(Locale.ROOT).endsWith(".pdf") ||
                (bytes.size >= 5 && bytes[0] == '%'.code.toByte() && bytes[1] == 'P'.code.toByte() && bytes[2] == 'D'.code.toByte() && bytes[3] == 'F'.code.toByte() && bytes[4] == '-'.code.toByte())
            if (isPdf && sb != null) {
                val newPdfId = sb.nextPdfId()
                val (numPages, err) = sb.open(bytes, newPdfId, currentPdfId) { again -> promptPdfPasswordSync(again) }
                if (numPages == null) {
                    runOnUiThread {
                        Toast.makeText(this, err ?: "این PDF باز نشد.", Toast.LENGTH_LONG).show()
                        if (!isLockedUi) showHome()
                    }
                    return
                }
                val pagesArr = JSONArray()
                for (p in 1..numPages) {
                    if (isDestroyed || isLockedUi) {
                        sb.closeDoc(newPdfId)
                        return
                    }
                    if (p == 1 || p % 5 == 0 || p == numPages) {
                        runOnUiThread { statusView.text = "در حال استخراج متن PDF… صفحه‌ی ${Theme.faDigits(p)} از ${Theme.faDigits(numPages)}" }
                    }
                    val pageObj = sb.text(newPdfId, p) ?: JSONObject().put("items", JSONArray()).put("w", 595).put("h", 842).put("images", false)
                    pagesArr.put(pageObj)
                }
                runOnUiThread { statusView.text = "در حال آماده‌سازی کتاب…" }
                val layoutBytes = Native.utf8(JSONObject().put("pages", pagesArr).toString())
                val openRes = c.postBytesSync("/api/open_layout", layoutBytes, "name=${c.enc(fileName)}", wipeInput = true)
                val docJson = openRes.json
                if (!openRes.ok || docJson == null) {
                    sb.closeDoc(newPdfId)
                    runOnUiThread { Toast.makeText(this, openRes.error ?: "باز کردن PDF ممکن نشد.", Toast.LENGTH_LONG).show(); showHome() }
                    return
                }
                if (saveCopy && bookKey.isNotEmpty() && bytes.size <= 100 * 1024 * 1024) {
                    c.postBytesSync("/api/recent_book", bytes, "key=${c.enc(bookKey)}", wipeInput = false)
                }
                val oldPdf = currentPdfId
                currentPdfId = newPdfId
                if (oldPdf > 0 && oldPdf != newPdfId) sb.closeDoc(oldPdf)
                runOnUiThread {
                    if (!isDestroyed && !isLockedUi) openReaderScreen(docJson, bookKey, fileName, displayTitle, newPdfId, initialPage, autoPlay)
                }
            } else {
                runOnUiThread { statusView.text = "در حال باز کردن سند…" }
                val openRes = c.postBytesSync("/api/open", bytes, "name=${c.enc(fileName)}", wipeInput = false)
                val docJson = openRes.json
                if (!openRes.ok || docJson == null) {
                    runOnUiThread { Toast.makeText(this, openRes.error ?: "این فایل باز نشد.", Toast.LENGTH_LONG).show(); showHome() }
                    return
                }
                if (saveCopy && bookKey.isNotEmpty() && bytes.size <= 100 * 1024 * 1024) {
                    c.postBytesSync("/api/recent_book", bytes, "key=${c.enc(bookKey)}", wipeInput = false)
                }
                val oldPdf = currentPdfId
                currentPdfId = 0
                if (oldPdf > 0) sb?.closeDoc(oldPdf)
                runOnUiThread {
                    if (!isDestroyed && !isLockedUi) openReaderScreen(docJson, bookKey, fileName, displayTitle, 0, initialPage, autoPlay)
                }
            }
        } finally {
            bytes.fill(0)
        }
    }

    private fun openReaderScreen(docJson: JSONObject, bookKey: String, fileName: String, displayTitle: String, pdfId: Int, initialPage: Int, autoPlay: Boolean) {
        val c = core ?: return
        val sb = pdfSandbox ?: return
        readerScreen?.destroy()
        val docId = docJson.optString("id")
        val nPages = docJson.optInt("pages", 1).coerceAtLeast(1)
        val canTr = docJson.optBoolean("canTranslate", false)
        val docLang = docJson.optString("lang", "fa")
        if (!canTr && docLang != "fa") {
            Toast.makeText(this, "این نسخه بدون مدل ترجمه‌ی آفلاین است؛ کتاب به زبان اصلی نمایش داده می‌شود.", Toast.LENGTH_LONG).show()
        }
        val rs = ReaderScreen(
            ctx = this,
            theme = theme,
            core = c,
            pdf = sb,
            docId = docId,
            bookKey = bookKey,
            fileName = fileName,
            title = displayTitle,
            pages = nPages,
            pdfId = pdfId,
            canTranslate = canTr,
            initialLang = docLang,
            initialPage = initialPage,
            settingsProvider = { settings },
            voicesProvider = { voices },
            lockEnabled = lockStatus.optBoolean("enabled", false),
            onBackHome = {
                closeReaderInternal(closeCoreDoc = true)
                loadInitAndHome()
            },
            onUpdateSettings = { updated ->
                settings = updated
                applyThemeFromSettings()
            },
            onOpenVoicePicker = { openVoicePickerDialog() },
            onOpenPronunciation = { word -> openPronunciationDialog(word) },
            onAddToPlaylist = { k, n -> addBookToPlaylist(k, n) },
            onOpenNextPlaylistBook = { k, n -> openPlaylistBook(k, n, autoPlay = true) },
            onOpenSpeechPractice = { openSpeechPracticeDialog() },
            onOpenSettings = { openSettingsDialog() },
            onLockNow = { lockNow() },
        )
        readerScreen = rs
        setUiView(rs.buildView())
        if (autoPlay) rs.startReadingNow(0, 0)
    }

    private fun closeReaderInternal(closeCoreDoc: Boolean) {
        val prev = readerScreen
        readerScreen = null
        prev?.destroy()
        if (closeCoreDoc) {
            ReadService.stop()
            ReadService.forget(this)
            val oldPdf = currentPdfId
            currentPdfId = 0
            core?.runBg {
                if (oldPdf > 0) pdfSandbox?.closeDoc(oldPdf)
                core?.postJsonSync("/api/close", JSONObject())
            }
        }
    }

    private fun openVoicePickerDialog() {
        val c = core ?: return
        VoiceAndPronunciationDialogs.showVoicePicker(
            ctx = this,
            theme = theme,
            core = c,
            voices = voices,
            currentVoice = settings.optString("voice", "seda14"),
            canRecordMic = hasMicInManifest(),
            requestMic = { action -> requestMicPermission(action) },
            onPickAudioFile = { launchFilePicker(PICK_VOICE_AUDIO, "audio/*", multiple = false) },
            onVoiceChosen = { voiceId ->
                c.postJson("/api/settings", JSONObject().put("voice", voiceId)) { res ->
                    if (res.ok && res.json != null) {
                        settings = res.json
                        readerScreen?.refreshControlLabels()
                        readerScreen?.syncPlaybackIfActive()
                    }
                }
            },
            onMyVoiceChanged = {
                c.getJson("/api/init") { res ->
                    res.json?.optJSONArray("voices")?.let { voices = it }
                    res.json?.optJSONObject("settings")?.let { settings = it }
                    readerScreen?.refreshControlLabels()
                }
            },
        )
    }

    private fun normalizeLexiconKey(w: String): String =
        w.trim()
            .trim { it in "«»()[]{}،؛:.!?؟\"'-–—" }
            .replace('ي', 'ی')
            .replace('ى', 'ی')
            .replace('ك', 'ک')
            .replace("\u0640", "")

    private fun openPronunciationDialog(word: String) {
        val c = core ?: return
        val normWord = normalizeLexiconKey(word).ifEmpty { word.trim() }
        val lex = settings.optJSONObject("lexicon") ?: JSONObject()
        val existing = lex.optString(normWord, "").ifEmpty { lex.optString(word, "") }
        VoiceAndPronunciationDialogs.showPronunciationDialog(
            ctx = this,
            theme = theme,
            core = c,
            word = normWord,
            bookLang = readerScreen?.currentLang() ?: "en",
            currentVoice = settings.optString("voice", "seda14"),
            existingSpelling = existing,
            canListen = canListen && hasMicInManifest(),
            requestMic = { action -> requestMicPermission(action) },
            onSaveLexicon = { w, sp ->
                val nk = normalizeLexiconKey(w).ifEmpty { w }
                val nextLex = JSONObject(lex.toString())
                if (sp == null) {
                    nextLex.remove(nk)
                    nextLex.remove(w)
                } else {
                    nextLex.put(nk, sp)
                }
                c.postJson("/api/settings", JSONObject().put("lexicon", nextLex)) { res ->
                    if (res.ok && res.json != null) {
                        settings = res.json
                        readerScreen?.syncPlaybackIfActive()
                        Toast.makeText(this, if (sp == null) "اصلاح تلفظ حذف شد." else "تلفظ «$nk» ذخیره شد.", Toast.LENGTH_SHORT).show()
                    }
                }
            },
        )
    }

    private fun addBookToPlaylist(key: String, name: String) {
        val list = settings.optJSONArray("playlist") ?: JSONArray()
        for (i in 0 until list.length()) {
            if (list.optJSONObject(i)?.optString("k") == key) {
                Toast.makeText(this, "این کتاب از قبل در فهرست شنیدن هست.", Toast.LENGTH_SHORT).show()
                return
            }
        }
        val isShelf = ShelfCatalog.findByFile(key) != null
        if (isShelf) {
            val next = JSONArray(list.toString())
            next.put(JSONObject().put("k", key).put("n", name))
            savePlaylist(next)
            Toast.makeText(this, "به فهرست شنیدن اضافه شد.", Toast.LENGTH_SHORT).show()
            return
        }
        val c = core ?: return
        c.runBg {
            val copyRes = c.getBytesSync("/api/recent_book", "key=${c.enc(key)}")
            val data = copyRes.bytes
            if (!copyRes.ok || data == null || data.isEmpty()) {
                runOnUiThread {
                    Toast.makeText(this, "برای افزودن کتاب شخصی به فهرست شنیدن، ابتدا گزینه‌ی «نگه داشتن نسخه‌ی کتاب‌های اخیر» را در تنظیمات روشن کنید.", Toast.LENGTH_LONG).show()
                }
                return@runBg
            }
            val putRes = c.postBytesSync("/api/recent_book", data, "key=${c.enc(key)}&of=playlist", wipeInput = true)
            runOnUiThread {
                if (putRes.ok) {
                    val next = JSONArray(list.toString())
                    next.put(JSONObject().put("k", key).put("n", name))
                    savePlaylist(next)
                    Toast.makeText(this, "به فهرست شنیدن اضافه شد.", Toast.LENGTH_SHORT).show()
                } else {
                    Toast.makeText(this, putRes.error ?: "افزودن به فهرست شنیدن ممکن نشد.", Toast.LENGTH_LONG).show()
                }
            }
        }
    }

    private fun savePlaylist(updated: JSONArray) {
        val c = core ?: return
        c.postJson("/api/settings", JSONObject().put("playlist", updated)) { res ->
            if (res.ok && res.json != null) settings = res.json
        }
        val keep = JSONArray()
        for (i in 0 until updated.length()) updated.optJSONObject(i)?.optString("k")?.let { keep.put(it) }
        c.postJson("/api/recent_keep", JSONObject().put("keep", keep), "of=playlist") {}
    }

    private fun promptPdfPasswordSync(again: Boolean): String? {
        val latch = CountDownLatch(1)
        val out = AtomicReference<String?>(null)
        runOnUiThread {
            if (isDestroyed || isLockedUi) {
                latch.countDown()
                return@runOnUiThread
            }
            val box = LinearLayout(this).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(18), theme.dp(12), theme.dp(18), theme.dp(8)) }
            val inp = theme.secureInput(this, "رمز فایل PDF", password = true)
            box.addView(theme.label(this, if (again) "رمز نادرست بود. دوباره وارد کنید:" else "این فایل PDF رمز دارد:", 14f))
            box.addView(inp)
            DialogGuard.show(
                AlertDialog.Builder(this)
                    .setTitle("رمز فایل PDF")
                    .setView(box)
                    .setCancelable(false)
                    .setPositiveButton("باز کن") { _, _ ->
                        out.set(inp.text.toString())
                        inp.setText("")
                        latch.countDown()
                    }
                    .setNegativeButton("لغو") { _, _ ->
                        inp.setText("")
                        out.set(null)
                        latch.countDown()
                    },
                forceSecure = true,
                onDismiss = {
                    inp.setText("")
                    latch.countDown()
                },
            )
        }
        try { latch.await() } catch (_: InterruptedException) { return null }
        return out.get()
    }

    private fun launchFilePicker(requestCode: Int, mime: String, multiple: Boolean) {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(mime)
        if (multiple) i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        pickingExternal = true
        try {
            startActivityForResult(i, requestCode)
        } catch (_: Exception) {
            pickingExternal = false
            Toast.makeText(this, "انتخابگر فایل در دسترس نیست.", Toast.LENGTH_SHORT).show()
        }
    }

    private fun hasMicInManifest(): Boolean = try {
        val perms = packageManager.getPackageInfo(packageName, PackageManager.GET_PERMISSIONS).requestedPermissions
        perms?.contains(Manifest.permission.RECORD_AUDIO) == true
    } catch (_: Exception) {
        false
    }

    private fun requestMicPermission(onGranted: () -> Unit) {
        if (!hasMicInManifest()) {
            Toast.makeText(this, "این نسخه بدون دسترسی میکروفون ساخته شده است.", Toast.LENGTH_SHORT).show()
            return
        }
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
            onGranted()
        } else {
            pendingMicAction = onGranted
            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), ASK_MIC)
        }
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        takeFile(intent)
    }

    private fun takeFile(intent: Intent?) {
        if (Opened.receive(this, intent)) checkOpenedFromOtherApp()
    }

    private fun checkOpenedFromOtherApp() {
        if (isLockedUi || !coreReady.get()) return
        val c = core ?: return
        c.runBg {
            if (!openingDoc.compareAndSet(false, true)) return@runBg
            val stream = Opened.take(this)
            if (stream == null) {
                openingDoc.set(false)
                return@runBg
            }
            val chunks = ArrayList<ByteArray>()
            val buf = ByteArray(1 shl 16)
            try {
                val br = stream.buffered()
                val headerBuf = ByteArray(4096)
                var hLen = 0
                while (hLen < headerBuf.size) {
                    val ch = br.read()
                    if (ch < 0 || ch == '\n'.code) break
                    headerBuf[hLen++] = ch.toByte()
                }
                val headerStr = String(headerBuf, 0, hLen, Charsets.UTF_8)
                headerBuf.fill(0)
                val j = try { JSONObject(headerStr) } catch (_: Exception) { return@runBg }
                val files = j.optJSONArray("files")
                if (files == null || files.length() == 0) {
                    runOnUiThread { Toast.makeText(this, "فایل ارسالی باز نشد.", Toast.LENGTH_LONG).show() }
                    return@runBg
                }
                val name = files.optJSONObject(0)?.optString("name").orEmpty().ifEmpty { "file" }
                var total = 0L
                while (true) {
                    val n = br.read(buf)
                    if (n <= 0) break
                    total += n
                    if (total > MAX_DOC_BYTES) {
                        runOnUiThread { Toast.makeText(this, "فایل ارسالی بزرگ‌تر از ۳۰۰ مگابایت است.", Toast.LENGTH_LONG).show() }
                        return@runBg
                    }
                    chunks.add(buf.copyOf(n))
                }
                val bytes = ByteArray(total.toInt())
                var off = 0
                for (ch in chunks) {
                    ch.copyInto(bytes, off)
                    off += ch.size
                    ch.fill(0)
                }
                chunks.clear()
                val wait = AtomicReference<TextView?>()
                val latch = CountDownLatch(1)
                runOnUiThread {
                    if (!isDestroyed && !isLockedUi) {
                        closeReaderInternal(closeCoreDoc = false)
                        wait.set(showBootMessage("در حال باز کردن «$name»…"))
                    }
                    latch.countDown()
                }
                if (!latch.await(5, TimeUnit.SECONDS)) {
                    bytes.fill(0)
                    return@runBg
                }
                val statusView = wait.get()
                if (statusView == null || isDestroyed || isLockedUi) {
                    bytes.fill(0)
                    return@runBg
                }
                if (isImageFile(name, null)) {
                    val gray = decodeBytesToGrayPayload(bytes)
                    bytes.fill(0)
                    if (gray == null) {
                        runOnUiThread { Toast.makeText(this, "تصویر باز نشد.", Toast.LENGTH_LONG).show(); showHome() }
                        return@runBg
                    }
                    val ocrRes = c.postBytesSync("/api/ocr_image", gray, wipeInput = true)
                    val paras = ocrRes.json?.optJSONArray("paragraphs") ?: JSONArray()
                    val res = c.postJsonSync("/api/open_pages", JSONObject().put("pages", JSONArray().put(paras)), "name=${c.enc(name)}")
                    val docJ = res.json
                    runOnUiThread {
                        if (isDestroyed || isLockedUi) return@runOnUiThread
                        if (res.ok && docJ != null) openReaderScreen(docJ, "", name, name, 0, 1, autoPlay = false)
                        else { Toast.makeText(this, res.error ?: "تصویر باز نشد.", Toast.LENGTH_LONG).show(); showHome() }
                    }
                    return@runBg
                }
                val key = makePlaceKey(name, bytes.size)
                val allowRecentCopy = settings.optBoolean("recentCopies", false)
                openBytesDocument(bytes, name, name.substringBeforeLast('.').ifEmpty { name }, key, 1, saveCopy = allowRecentCopy, autoPlay = false, statusView = statusView)
            } catch (_: Exception) {
            } finally {
                buf.fill(0)
                for (ch in chunks) ch.fill(0)
                chunks.clear()
                openingDoc.set(false)
                try { stream.close() } catch (_: Exception) { }
            }
        }
    }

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
        when (request) {
            PICK_FILE -> {
                pickingExternal = false
                if (result == RESULT_OK && data != null) {
                    val clip = data.clipData
                    val uris = if (clip != null) List(clip.itemCount) { clip.getItemAt(it).uri }
                    else if (u != null) listOf(u) else emptyList()
                    if (uris.isNotEmpty()) openSelectedUris(uris)
                }
            }
            PICK_VOICE_AUDIO -> {
                pickingExternal = false
                if (u != null) importVoiceSample(u)
            }
            PICK_BACKUP -> {
                pickingExternal = false
                if (u != null) importBackupFile(u)
            }
            PICK_LEXICON -> {
                pickingExternal = false
                if (u != null) importLexiconFile(u)
            }
            SAVE -> {
                val save = saving
                saving = null
                if (save != null) Exporter.chosen(this, save, u)
            }
            else -> super.onActivityResult(request, result, data)
        }
    }

    private fun importVoiceSample(uri: Uri) {
        val c = core ?: return
        Toast.makeText(this, "در حال پردازش فایل صوتی…", Toast.LENGTH_SHORT).show()
        c.runBg {
            val raw = readUriBytes(uri, 50L * 1024 * 1024)
            if (raw == null) {
                runOnUiThread { Toast.makeText(this, "فایل صوتی خیلی بزرگ است یا خوانده نشد.", Toast.LENGTH_LONG).show() }
                return@runBg
            }
            val name = queryDisplayName(uri)
            val wav = try {
                if (name.lowercase(Locale.ROOT).endsWith(".wav")) raw.copyOf()
                else AudioDecode.toWav(this, raw)
            } finally {
                raw.fill(0)
            }
            if (wav == null) {
                runOnUiThread { Toast.makeText(this, "این فایل صوتی باز نشد.", Toast.LENGTH_LONG).show() }
                return@runBg
            }
            val res = c.postBytesSync("/api/myvoice", wav, "name=voice.wav", wipeInput = true)
            runOnUiThread {
                if (res.ok) {
                    Toast.makeText(this, "صدای من ساخته و ذخیره شد.", Toast.LENGTH_SHORT).show()
                    loadInitAndHome()
                } else {
                    Toast.makeText(this, res.error ?: "ذخیره‌ی صدای من ممکن نشد.", Toast.LENGTH_LONG).show()
                }
            }
        }
    }

    private fun importLexiconFile(uri: Uri) {
        val c = core ?: return
        c.runBg {
            val raw = readUriBytes(uri, 512L * 1024L)
            if (raw == null) {
                runOnUiThread { Toast.makeText(this, "فایل واژه‌نامه خوانده نشد یا بیش از ۵۱۲ کیلوبایت است.", Toast.LENGTH_LONG).show() }
                return@runBg
            }
            val txt = try { String(raw, Charsets.UTF_8) } finally { raw.fill(0) }
            val parsed = try { JSONObject(txt) } catch (_: Exception) { null }
            val src = parsed?.optJSONObject("lexicon") ?: parsed
            if (src == null) {
                runOnUiThread { Toast.makeText(this, "قالب فایل JSON معتبر نیست.", Toast.LENGTH_LONG).show() }
                return@runBg
            }
            val merged = JSONObject(settings.optJSONObject("lexicon")?.toString() ?: "{}")
            var added = 0
            val ks = src.keys()
            while (ks.hasNext() && merged.length() < 2000) {
                val k = ks.next().trim()
                val v = src.optString(k).trim()
                if (k.isNotEmpty() && v.isNotEmpty() && k.length <= 60 && v.length <= 120) {
                    merged.put(k, v)
                    added++
                }
            }
            if (added == 0) {
                runOnUiThread { Toast.makeText(this, "واژه‌ی معتبری در فایل پیدا نشد.", Toast.LENGTH_LONG).show() }
                return@runBg
            }
            val count = added
            c.postJson("/api/settings", JSONObject().put("lexicon", merged)) { res ->
                if (isDestroyed || isLockedUi) return@postJson
                if (res.ok && res.json != null) {
                    settings = res.json
                    readerScreen?.syncPlaybackIfActive()
                    Toast.makeText(this, "${Theme.faDigits(count)} اصلاح تلفظ اضافه شد.", Toast.LENGTH_LONG).show()
                } else {
                    Toast.makeText(this, res.error ?: "ذخیره‌ی واژه‌نامه ممکن نشد.", Toast.LENGTH_LONG).show()
                }
            }
        }
    }

    private fun importBackupFile(uri: Uri) {
        val c = core ?: return
        c.runBg {
            val raw = readUriBytes(uri, 48L * 1024 * 1024)
            if (raw == null) {
                runOnUiThread { Toast.makeText(this, "فایل پشتیبان خوانده نشد.", Toast.LENGTH_LONG).show() }
                return@runBg
            }
            val b64 = try { Base64.encodeToString(raw, Base64.NO_WRAP) } finally { raw.fill(0) }
            runOnUiThread {
                if (isDestroyed || isLockedUi) return@runOnUiThread
                ToolsAndSettingsDialogs.showBackupImportPasswordDialog(this, theme, c, b64) { restored ->
                    closeReaderInternal(closeCoreDoc = true)
                    settings = restored
                    applyThemeFromSettings()
                    showHome()
                }
            }
        }
    }

    override fun onRequestPermissionsResult(request: Int, perms: Array<String>, results: IntArray) {
        if (request != ASK_MIC) return
        val act = pendingMicAction ?: return
        pendingMicAction = null
        if (results.isNotEmpty() && results[0] == PackageManager.PERMISSION_GRANTED && !Server.isLocked()) {
            act()
        } else {
            Toast.makeText(this, "دسترسی میکروفون داده نشد.", Toast.LENGTH_SHORT).show()
        }
    }

    private fun sanitizeFileName(raw: String): String {
        val cleaned = buildString(raw.length.coerceAtMost(180)) {
            for (ch in raw) {
                val c = ch.code
                if (c < 0x20 || c == 0x7F || ch == '/' || ch == '\\' ||
                    c in 0x202A..0x202E || c in 0x2066..0x2069 || c == 0x200E || c == 0x200F || c == 0x061C
                ) continue
                append(ch)
                if (length >= 180) break
            }
        }.trim()
        return cleaned.ifEmpty { "document" }
    }

    private fun queryDisplayName(uri: Uri): String {
        try {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null).use { cur ->
                if (cur != null && cur.moveToFirst()) {
                    val idx = cur.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0 && !cur.isNull(idx)) return sanitizeFileName(cur.getString(idx))
                }
            }
        } catch (_: Exception) { }
        return sanitizeFileName(uri.lastPathSegment?.substringAfterLast('/') ?: "document")
    }

    private fun readUriBytes(uri: Uri, maxBytes: Long): ByteArray? = try {
        contentResolver.openInputStream(uri)?.use { inp ->
            val chunks = ArrayList<ByteArray>()
            val buf = ByteArray(1 shl 16)
            var total = 0L
            try {
                while (true) {
                    val n = inp.read(buf)
                    if (n <= 0) break
                    total += n
                    if (total > maxBytes) {
                        for (c in chunks) c.fill(0)
                        return null
                    }
                    chunks.add(buf.copyOf(n))
                }
                val out = ByteArray(total.toInt())
                var off = 0
                for (c in chunks) {
                    c.copyInto(out, off)
                    off += c.size
                    c.fill(0)
                }
                out
            } finally {
                buf.fill(0)
            }
        }
    } catch (_: Exception) {
        null
    }

    private fun decodeUriToGrayPayload(uri: Uri): ByteArray? {
        val raw = readUriBytes(uri, 40L * 1024 * 1024) ?: return null
        return try {
            decodeBytesToGrayPayload(raw)
        } finally {
            raw.fill(0)
        }
    }

    private fun decodeBytesToGrayPayload(raw: ByteArray): ByteArray? {
        var bmp: Bitmap? = null
        return try {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(raw, 0, raw.size, bounds)
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
            val px = bounds.outWidth.toLong() * bounds.outHeight.toLong()
            var sample = 1
            while (px / (sample.toLong() * sample.toLong()) > 12_000_000L) sample *= 2
            val opts = BitmapFactory.Options().apply {
                inSampleSize = sample
                inPreferredConfig = Bitmap.Config.ARGB_8888
            }
            bmp = BitmapFactory.decodeByteArray(raw, 0, raw.size, opts) ?: return null
            val w = bmp.width
            val h = bmp.height
            if (w <= 0 || h <= 0 || w.toLong() * h.toLong() > 16_000_000L) return null
            val pixels = IntArray(w * h)
            bmp.getPixels(pixels, 0, w, 0, 0, w, h)
            val out = ByteArray(8 + w * h)
            ByteBuffer.wrap(out, 0, 8).order(ByteOrder.LITTLE_ENDIAN).putInt(w).putInt(h)
            for (i in pixels.indices) {
                val p = pixels[i]
                val r = (p shr 16) and 0xFF
                val g = (p shr 8) and 0xFF
                val b = p and 0xFF
                out[8 + i] = ((r * 299 + g * 587 + b * 114) / 1000).toByte()
            }
            pixels.fill(0)
            out
        } catch (_: Throwable) {
            null
        } finally {
            bmp?.recycle()
        }
    }

    private fun isImageFile(name: String, mime: String?): Boolean {
        if (mime?.startsWith("image/") == true) return true
        val l = name.lowercase(Locale.ROOT)
        return l.endsWith(".png") || l.endsWith(".jpg") || l.endsWith(".jpeg") || l.endsWith(".webp") || l.endsWith(".gif") || l.endsWith(".bmp")
    }

    private fun makePlaceKey(name: String, size: Int): String {
        var h = 2166136261L
        val s = "$name|$size"
        for (c in s) {
            h = h xor c.code.toLong()
            h = (h * 16777619L) and 0xFFFFFFFFL
        }
        return "b" + h.toString(36)
    }

    private fun showBootMessage(text: String): TextView {
        val ready = coreReady.get()
        val t = TextView(this).apply {
            this.text = text
            setTextColor(if (ready) theme.ink else BOOT_INK)
            setBackgroundColor(if (ready) theme.bg else BOOT_BLACK)
            gravity = Gravity.CENTER
            textSize = 17f
            typeface = theme.regular
            setPadding(48, 48, 48, 48)
        }
        setUiView(t)
        return t
    }

    private fun setUiView(v: View) {
        uiHost.removeAllViews()
        uiHost.addView(v, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
    }

    private fun webViewTooOld(): String? {
        val version = WebView.getCurrentWebViewPackage()?.versionName ?: return "Android System WebView روی این گوشی نیست."
        val major = version.substringBefore('.').toIntOrNull() ?: return "نسخه‌ی Android System WebView قابل تشخیص نیست. لطفاً آن را به‌روز کنید."
        return if (major < MIN_WEBVIEW_MAJOR) "WebView این گوشی قدیمی است ($version). لطفاً Android System WebView را به‌روز کنید." else null
    }

    private fun watchHeat() {
        if (Build.VERSION.SDK_INT < 29 || !heatWatched.compareAndSet(false, true)) return
        try {
            val appCtx = applicationContext
            appCtx.getSystemService(PowerManager::class.java).addThermalStatusListener(appCtx.mainExecutor) { status ->
                val level = heatLevel(status)
                guardWorker.execute {
                    val body = Native.utf8("{}")
                    try {
                        Native.withToken { tok ->
                            Native.send("POST", "/api/heat", "level=$level", tok, body)?.fill(0)
                        }
                    } catch (_: Throwable) {
                    } finally {
                        body.fill(0)
                    }
                }
            }
        } catch (_: Throwable) {
            heatWatched.set(false)
        }
    }

    @Suppress("DEPRECATION")
    private fun applyBarColors(ground: Int) {
        outer.setBackgroundColor(ground)
        if (Build.VERSION.SDK_INT < 35) {
            window.statusBarColor = ground
            window.navigationBarColor = ground
        }
        val light = 0.299 * Color.red(ground) + 0.587 * Color.green(ground) + 0.114 * Color.blue(ground) > 150
        if (Build.VERSION.SDK_INT >= 30) {
            val f = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (light) f else 0, f)
        } else {
            var vis = window.decorView.systemUiVisibility
            val mask = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
            vis = if (light) (vis or mask) else (vis and mask.inv())
            window.decorView.systemUiVisibility = vis
        }
    }

    override fun onStart() {
        super.onStart()
        pdfSandbox?.setAway(false)
    }

    override fun onResume() {
        super.onResume()
        if (blockedOldWebView && webViewTooOld() == null) {
            blockedOldWebView = false
            recreate()
            return
        }
        pdfSandbox?.setAway(false)
        if (coreReady.get()) {
            applyScreenGuard()
            Exporter.setAsker(this)
            if (Server.isLocked() && !isLockedUi) showLockedState()
        }
    }

    override fun onPause() {
        if (saving == null) Exporter.setAsker(null)
        // Synchronously engage FLAG_SECURE & lock UI before Android captures the Recents snapshot.
        if (!pickingExternal && saving == null && !isChangingConfigurations && immediateLock) {
            showLockedState()
            guardWorker.execute {
                try {
                    Native.withToken { tok ->
                        val body = Native.utf8("{}")
                        try { Native.send("POST", "/api/lock_now", "", tok, body)?.fill(0) } finally { body.fill(0) }
                    }
                } catch (_: Throwable) { }
            }
        }
        super.onPause()
    }

    override fun onStop() {
        pdfSandbox?.setAway(true)
        super.onStop()
        if (!pickingExternal && saving == null && !isChangingConfigurations) lockIfImmediate()
    }

    private fun lockIfImmediate() {
        if (!coreReady.get()) return
        guardWorker.execute {
            try {
                Native.withToken { tok ->
                    val r = Native.ask("GET", "/api/lock_status", "", tok, null)
                    val shouldLock = try {
                        if (r.status == 200) {
                            val j = JSONObject(Native.text(r.body))
                            j.optBoolean("enabled") && !j.optBoolean("locked", true) && j.optInt("timeout", -1) == 0
                        } else false
                    } finally {
                        r.body.fill(0)
                    }
                    if (shouldLock) {
                        Native.send("POST", "/api/lock_now", "", tok, null)?.fill(0)
                        ReadService.stop()
                        ReadService.forget(this)
                        AudioFileService.stop()
                        Server.clearClipboard(this)
                        applyScreenGuard()
                        runOnUiThread { showLockedState() }
                    }
                }
            } catch (_: Throwable) { }
        }
    }

    @Suppress("OVERRIDE_DEPRECATION")
    override fun onBackPressed() = goBack()

    private fun goBack() {
        if (!isLockedUi && readerScreen != null) {
            closeReaderInternal(closeCoreDoc = true)
            loadInitAndHome()
        } else {
            moveTaskToBack(true)
        }
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        // Ignore TRIM_MEMORY_UI_HIDDEN so active background reading does not thrash; purge caches on background pressure.
        if (level >= android.content.ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) {
            trimBackgroundMemory()
        }
    }

    @Suppress("DEPRECATION")
    override fun onLowMemory() {
        super.onLowMemory()
        trimBackgroundMemory()
    }

    private fun trimBackgroundMemory() {
        readerScreen?.trimBitmapCache()
        if (coreReady.get() && !ReadService.reading()) {
            guardWorker.execute {
                try {
                    Native.withToken { tok -> Native.send("POST", "/api/trim_memory", "", tok, null)?.fill(0) }
                } catch (_: RuntimeException) { }
            }
        }
    }

    override fun onDestroy() {
        screenOffReceiver?.let { try { unregisterReceiver(it) } catch (_: Throwable) { } }
        screenOffReceiver = null
        if (current === this) {
            current = null
            if (isFinishing) Opened.clear()
        }
        Exporter.setAsker(null)
        VoiceAndPronunciationDialogs.stopPreview()
        SpeechPracticeDialogs.stopAll()
        DialogGuard.dismissAll()
        if (isFinishing) Server.clearClipboard(this)
        lockScreen?.scrubInputs()
        readerScreen?.destroy()
        readerScreen = null
        if (isFinishing && coreReady.get() && !ReadService.reading()) {
            guardWorker.execute {
                try {
                    Native.withToken { tok -> Native.send("POST", "/api/close", "", tok, null)?.fill(0) }
                } catch (_: RuntimeException) { }
            }
        }
        pdfSandbox?.destroy()
        pdfSandbox = null
        core?.shutdown()
        core = null
        super.onDestroy()
    }

    companion object {
        const val DEV_TOOLS = false
        private const val MIN_WEBVIEW_MAJOR = 133
        private const val MAX_DOC_BYTES = 300L * 1024 * 1024
        private const val PICK_FILE = 1
        private const val ASK_MIC = 2
        private const val SAVE = 3
        private const val PICK_VOICE_AUDIO = 4
        private const val PICK_BACKUP = 5
        private const val PICK_LEXICON = 6

        private const val BOOT_BLACK = Color.BLACK
        private val BOOT_INK = Color.rgb(235, 238, 244)

        private val coreReady = AtomicBoolean(false)
        @Volatile private var current: MainActivity? = null
        private val heatWatched = AtomicBoolean(false)
        private val guardWorker = Executors.newSingleThreadExecutor()

        fun heatLevel(status: Int): Int = if (status >= 4) 3 else if (status == 3) 2 else if (status == 2) 1 else 0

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

        fun clearWebData() {
            current?.pdfSandbox?.clearWebData()
        }

        fun applyScreenGuard() {
            val act = current ?: return
            val gen = act.guardGen.get()
            guardWorker.execute {
                val a = current ?: return@execute
                val allow = !a.isLockedUi && !Server.isLocked() && try {
                    val r = Native.withToken { tok -> Native.ask("GET", "/api/init", "", tok, null) }
                    try {
                        r.status == 200 && JSONObject(Native.text(r.body)).optJSONObject("settings")?.optBoolean("allowScreenshots", false) == true
                    } finally {
                        r.body.fill(0)
                    }
                } catch (_: Throwable) {
                    false
                }
                a.runOnUiThread {
                    if (a.isDestroyed || a.isLockedUi || a.guardGen.get() != gen) return@runOnUiThread
                    DialogGuard.updateScreenSecurity(!allow)
                    if (allow) a.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                    else a.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                    if (Build.VERSION.SDK_INT >= 31) a.window.setHideOverlayWindows(!allow)
                    if (Build.VERSION.SDK_INT >= 34) {
                        a.outer.setAccessibilityDataSensitive(if (allow) View.ACCESSIBILITY_DATA_SENSITIVE_AUTO else View.ACCESSIBILITY_DATA_SENSITIVE_YES)
                    }
                }
            }
        }

        const val READING = 1
        const val MAKING_A_FILE = 2
        const val NEXT_BOOK = 4
        @Volatile private var drawing = 0

        fun drawPages(who: Int, on: Boolean) {
            synchronized(this) {
                val now = if (on) drawing or who else drawing and who.inv()
                if (now == drawing) return
                drawing = now
            }
            current?.pdfSandbox?.setNeeded(drawing != 0)
        }

        fun hasPage(): Boolean = current?.pdfSandbox != null

        fun setKeepScreenOn(on: Boolean) {
            val a = current ?: return
            a.runOnUiThread {
                if (on) a.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                else a.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
        }
    }
}
