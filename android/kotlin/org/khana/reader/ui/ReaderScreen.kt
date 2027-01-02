package org.khana.reader.ui

import android.app.AlertDialog
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.os.Handler
import android.os.Looper
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.BackgroundColorSpan
import android.text.style.ForegroundColorSpan
import android.view.GestureDetector
import android.view.Gravity
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.util.LinkedHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.max
import kotlin.math.min
import org.json.JSONArray
import org.json.JSONObject
import org.khana.reader.ReadService
import org.khana.reader.Server

/**
 * Native Kotlin RTL Persian Reader & Synchronized Original PDF Page Viewer:
 *  - Text mode: crisp Vazirmatn RTL paragraphs with live sentence & word highlighting
 *  - Original PDF page mode: hardware-accelerated pinch-zoom/pan canvas with live highlight boxes
 *  - Automatic scanned-page OCR feeding via isolated PdfSandbox (even with display off)
 *  - Full playback bar, voice/speed/sleep/repeat/cast controls, chapters, bookmarks, search, edits, lexicon
 */
internal class ReaderScreen(
    private val ctx: Context,
    private val theme: Theme,
    private val core: CoreClient,
    private val pdf: PdfSandbox,
    val docId: String,
    val bookKey: String,
    val fileName: String,
    val title: String,
    val pages: Int,
    val pdfId: Int,
    private var canTranslate: Boolean,
    initialLang: String,
    initialPage: Int,
    private val settingsProvider: () -> JSONObject,
    private val voicesProvider: () -> JSONArray,
    private var lockEnabled: Boolean,
    private val onBackHome: () -> Unit,
    private val onUpdateSettings: (JSONObject) -> Unit,
    private val onOpenVoicePicker: () -> Unit,
    private val onOpenPronunciation: (word: String) -> Unit,
    private val onAddToPlaylist: (key: String, name: String) -> Unit,
    private val onOpenNextPlaylistBook: (key: String, name: String) -> Unit,
    private val onOpenSpeechPractice: () -> Unit,
    private val onOpenSettings: () -> Unit,
    private val onLockNow: () -> Unit,
) {
    private val ui = Handler(Looper.getMainLooper())
    private val destroyed = AtomicBoolean(false)
    private val pageGen = AtomicInteger(0)
    private val ocrBusy = AtomicBoolean(false)

    var currentPage: Int = initialPage.coerceIn(1, max(1, pages))
        private set
    private var showOriginalPage = false
    private var paragraphs: List<String> = emptyList()
    private var pageBoxes: JSONObject? = null
    private var paraViews: List<TextView> = emptyList()
    private var lastHighlightPara = -1
    private var lastHighlightStart = -1
    private var lastHighlightEnd = -1
    private var lastHighlightWord = -1
    private var lastSyncedPlayPage = -1
    private var autoOpenedNextKey = ""
    private var bookLetters: IntArray? = null
    private var pendingScrollPara = -1
    private var focusMode = settingsProvider().optBoolean("focusMode", false)
    private var bookLang: String = initialLang.ifEmpty { "fa" }

    fun currentLang(): String = bookLang

    // 3-page LRU cache for rendered PDF bitmaps (API 26+ NativeAllocationRegistry reclaims pixel buffers safely without HWUI recycle races)
    private val pageBitmaps = object : LinkedHashMap<Int, Bitmap>(4, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Int, Bitmap>?): Boolean = size > 3
    }

    private lateinit var rootView: LinearLayout
    private lateinit var topBar: LinearLayout
    private lateinit var topDivider: View
    private lateinit var contentHost: FrameLayout
    private lateinit var navBar: LinearLayout
    private lateinit var navDivider: View
    private lateinit var dockView: LinearLayout
    private lateinit var titleLbl: TextView
    private lateinit var pageTitleBtn: TextView
    private lateinit var viewModeBtn: Button
    private lateinit var textScroll: ScrollView
    private lateinit var paraContainer: LinearLayout
    private lateinit var zoomView: ZoomPageView
    private lateinit var statusBox: LinearLayout
    private lateinit var statusText: TextView
    private lateinit var statusBar: ProgressBar
    private lateinit var playPauseBtn: Button
    private lateinit var voiceBtn: Button
    private lateinit var speedBtn: Button
    private lateinit var sleepBtn: Button
    private lateinit var repeatBtn: Button
    private lateinit var pageNavLbl: TextView
    private val chromeButtons = ArrayList<Pair<Button, Int>>() // 0=normal, 1=primary, 2=danger

    private val pollTask = object : Runnable {
        override fun run() {
            if (destroyed.get()) return
            updatePlaybackUi()
            ui.postDelayed(this, 220L)
        }
    }

    fun buildView(): View {
        chromeButtons.clear()
        fun trackBtn(text: String, primary: Boolean = false, dangerBtn: Boolean = false, onClick: () -> Unit): Button {
            val b = theme.button(ctx, text, primary = primary, dangerBtn = dangerBtn, onClick = onClick)
            chromeButtons.add(b to (if (dangerBtn) 2 else if (primary) 1 else 0))
            return b
        }

        val root = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(theme.bg)
        }
        rootView = root

        // Top toolbar
        val top = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(theme.surface)
            setPadding(theme.dp(10), theme.dp(8), theme.dp(10), theme.dp(8))
        }
        topBar = top
        val backBtn = trackBtn("بازگشت") { onBackHome() }
        val titleCol = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(8), 0, theme.dp(8), 0)
            setOnClickListener { showJumpPageDialog() }
        }
        titleLbl = theme.label(ctx, title, 15f, boldText = true).apply { maxLines = 1 }
        titleCol.addView(titleLbl)
        pageTitleBtn = theme.label(ctx, "صفحه‌ی ${Theme.faDigits(currentPage)} از ${Theme.faDigits(pages)}", 12f, muted = true)
        titleCol.addView(pageTitleBtn)

        viewModeBtn = trackBtn("صفحه اصلی") { toggleViewMode() }.apply {
            visibility = if (pdfId > 0) View.VISIBLE else View.GONE
        }
        val exportBtn = trackBtn("خروجی") {
            ToolsAndSettingsDialogs.showExportDialog(ctx, theme, core, docId, pages, currentPage, canTranslate, settingsProvider(), voices = voicesProvider(), pdf = pdf, pdfId = pdfId) {}
        }
        val moreBtn = trackBtn("⋮") { showMoreMenu() }

        top.addView(backBtn)
        top.addView(titleCol, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        top.addView(viewModeBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(4) })
        top.addView(exportBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(4) })
        top.addView(moreBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(4) })
        root.addView(top)
        topDivider = View(ctx).apply {
            setBackgroundColor(theme.border)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(1))
        }
        root.addView(topDivider)

        // Middle content host (Text ScrollView + Original Page ZoomPageView)
        contentHost = FrameLayout(ctx).apply {
            theme.rtl(this)
            setBackgroundColor(theme.bg)
        }
        textScroll = ScrollView(ctx).apply {
            theme.rtl(this)
            isVerticalScrollBarEnabled = true
        }
        paraContainer = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(14), theme.dp(16), theme.dp(24))
        }
        textScroll.addView(paraContainer)
        zoomView = ZoomPageView(ctx).apply {
            visibility = View.GONE
            filterTouchesWhenObscured = true
            setHighlightColor(theme.highlightBg)
        }
        contentHost.addView(textScroll, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        contentHost.addView(zoomView, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        root.addView(contentHost, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        // Page navigation strip
        val nav = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(theme.surface)
            setPadding(theme.dp(10), theme.dp(6), theme.dp(10), theme.dp(6))
        }
        navBar = nav
        val prevPageBtn = trackBtn("صفحه قبل") { goToPage(currentPage - 1) }
        pageNavLbl = theme.label(ctx, "${Theme.faDigits(currentPage)} / ${Theme.faDigits(pages)}", 14f, boldText = true).apply {
            gravity = Gravity.CENTER
            setOnClickListener { showJumpPageDialog() }
        }
        val nextPageBtn = trackBtn("صفحه بعد") { goToPage(currentPage + 1) }
        nav.addView(prevPageBtn)
        nav.addView(pageNavLbl, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        nav.addView(nextPageBtn)
        navDivider = View(ctx).apply {
            setBackgroundColor(theme.border)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(1))
        }
        root.addView(navDivider)
        root.addView(nav)

        // Bottom playback dock
        val dock = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(theme.surfaceAlt)
            setPadding(theme.dp(10), theme.dp(8), theme.dp(10), theme.dp(10))
        }
        dockView = dock
        statusBox = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
            setPadding(0, 0, 0, theme.dp(6))
        }
        statusText = theme.label(ctx, "", 12f, muted = true)
        statusBar = ProgressBar(ctx, null, android.R.attr.progressBarStyleHorizontal).apply { max = 100 }
        statusBox.addView(statusText)
        statusBox.addView(statusBar)
        dock.addView(statusBox)

        val playRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        val prevSentBtn = trackBtn("⏮") { ReadService.skip(-1, "sentence") }
        playPauseBtn = trackBtn("▶ خواندن", primary = true) { togglePlayPause() }
        val nextSentBtn = trackBtn("⏭") { ReadService.skip(1, "sentence") }
        val stopBtn = trackBtn("⏹", dangerBtn = true) { ReadService.stop() }
        playRow.addView(prevSentBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = theme.dp(4) })
        playRow.addView(playPauseBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        playRow.addView(nextSentBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = theme.dp(4) })
        playRow.addView(stopBtn)
        dock.addView(playRow)

        val pills = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        voiceBtn = trackBtn(currentVoiceLabel()) { onOpenVoicePicker() }
        speedBtn = trackBtn(currentSpeedLabel()) { showSpeedDialog() }
        sleepBtn = trackBtn("خواب") { showSleepDialog() }
        repeatBtn = trackBtn(currentRepeatLabel()) { cycleRepeat() }
        pills.addView(voiceBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        pills.addView(speedBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        pills.addView(sleepBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        pills.addView(repeatBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        dock.addView(pills, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })

        root.addView(dock)

        saveRecentPlace()
        loadLengths()
        loadPage(currentPage)
        ui.post(pollTask)
        return root
    }

    fun trimBitmapCache() {
        synchronized(pageBitmaps) { pageBitmaps.clear() }
    }

    private fun loadLengths() {
        val s = settingsProvider()
        val q = "doc=${core.enc(docId)}&rev=${s.optBoolean("reversed", false)}&yeh=${s.optBoolean("persianYeh", true)}"
        core.getJson("/api/lengths", q) { res ->
            if (destroyed.get() || !res.ok || res.json == null) return@getJson
            val arr = res.json.optJSONArray("letters") ?: return@getJson
            val out = IntArray(arr.length()) { arr.optInt(it, -1) }
            bookLetters = out
            updateProgressLabel()
        }
    }

    private fun formatRemainingMinutes(sec: Double): String {
        if (sec <= 0.0 || sec.isNaN()) return ""
        if (sec < 50.0) return "کمتر از ۱ دقیقه"
        val totalMin = kotlin.math.round(sec / 60.0).toInt().coerceAtLeast(1)
        val h = totalMin / 60
        val m = totalMin % 60
        return if (h > 0) {
            if (m > 0) "~${Theme.faDigits(h)} س و ${Theme.faDigits(m)} د"
            else "~${Theme.faDigits(h)} ساعت"
        } else {
            "~${Theme.faDigits(m)} دقیقه"
        }
    }

    private fun updateProgressLabel() {
        if (!::pageTitleBtn.isInitialized) return
        val total = max(1, pages)
        val pct = ((currentPage * 100.0) / total).toInt().coerceIn(0, 100)
        val base = "صفحه‌ی ${Theme.faDigits(currentPage)} از ${Theme.faDigits(pages)} • ${Theme.faDigits(pct)}٪"
        val arr = bookLetters
        if (arr == null || arr.isEmpty()) {
            pageTitleBtn.text = base
            return
        }
        var knownSum = 0.0
        var knownCnt = 0
        for (v in arr) {
            if (v >= 0) {
                knownSum += v
                knownCnt++
            }
        }
        val avg = if (knownCnt > 0) knownSum / knownCnt else 0.0
        var remLetters = 0.0
        val startIdx = (currentPage - 1).coerceIn(0, arr.size - 1)
        for (i in startIdx until arr.size) {
            remLetters += if (arr[i] >= 0) arr[i].toDouble() else avg
        }
        val s = settingsProvider()
        val tr = s.optBoolean("translate", true) && canTranslate
        if (tr) remLetters *= 0.8
        val spd = s.optDouble("speed", 1.0).coerceIn(0.5, 2.5)
        val rep = s.optInt("repeatTimes", 1).coerceIn(1, 5)
        val sec = (remLetters / (9.6 * spd)) * rep
        val remStr = formatRemainingMinutes(sec)
        pageTitleBtn.text = if (remStr.isNotEmpty()) "$base • $remStr" else base
    }

    fun updateLockEnabled(enabled: Boolean) {
        lockEnabled = enabled
    }

    fun applyTheme() {
        if (!::rootView.isInitialized) return
        rootView.setBackgroundColor(theme.bg)
        topBar.setBackgroundColor(theme.surface)
        topDivider.setBackgroundColor(theme.border)
        contentHost.setBackgroundColor(theme.bg)
        navBar.setBackgroundColor(theme.surface)
        navDivider.setBackgroundColor(theme.border)
        dockView.setBackgroundColor(theme.surfaceAlt)
        titleLbl.setTextColor(theme.ink)
        titleLbl.textSize = theme.uiTextSp(15f)
        pageTitleBtn.setTextColor(theme.inkMuted)
        pageTitleBtn.textSize = theme.uiTextSp(12f)
        pageNavLbl.setTextColor(theme.ink)
        pageNavLbl.textSize = theme.uiTextSp(14f)
        statusText.setTextColor(theme.inkMuted)
        val stroke = if (theme.lowVision) 2 else 1
        val ph = theme.dp(if (theme.lowVision) 16 else 12)
        val pv = theme.dp(if (theme.lowVision) 12 else 8)
        val mh = theme.dp(if (theme.lowVision) 50 else 42)
        for ((btn, kind) in chromeButtons) {
            val fill = when (kind) { 2 -> theme.danger; 1 -> theme.accent; else -> theme.surfaceAlt }
            val fg = when (kind) { 2 -> theme.dangerInk; 1 -> theme.accentInk; else -> theme.ink }
            btn.setTextColor(fg)
            btn.textSize = theme.uiTextSp(14f)
            btn.background = theme.rounded(fill, 10, if (kind != 0) fill else theme.border, stroke)
            btn.setPadding(ph, pv, ph, pv)
            btn.minHeight = mh
        }
        zoomView.setHighlightColor(theme.highlightBg)
        renderParagraphViews()
    }

    fun refreshControlLabels() {
        voiceBtn.text = currentVoiceLabel()
        speedBtn.text = currentSpeedLabel()
        repeatBtn.text = currentRepeatLabel()
        updateProgressLabel()
        renderParagraphViews()
    }

    /** If active reading is currently playing this book, restart seamlessly at the current sentence with updated voice/speed/options. */
    fun syncPlaybackIfActive() {
        val st = try { JSONObject(ReadService.status()) } catch (_: Exception) { return }
        if (st.optBoolean("active") && !st.optBoolean("paused") && st.optString("doc") == docId) {
            val pg = st.optInt("page", currentPage).coerceIn(1, max(1, pages))
            val para = st.optInt("para", 0).coerceAtLeast(0)
            val start = st.optInt("start", 0).coerceAtLeast(0)
            currentPage = pg
            startReadingNow(para, start, exact = true)
        }
    }

    fun startReadingNow(fromPara: Int = 0, fromStart: Int = 0, exact: Boolean = false) {
        lastSyncedPlayPage = currentPage
        val s = settingsProvider()
        val readAhead = s.optString("readAhead", "now")
        val req = JSONObject()
            .put("doc", docId)
            .put("key", bookKey)
            .put("page", currentPage)
            .put("pages", pages)
            .put("para", fromPara.coerceAtLeast(0))
            .put("start", fromStart.coerceAtLeast(0))
            .put("voice", s.optString("voice", "seda14"))
            .put("speed", s.optDouble("speed", 1.0).coerceIn(0.5, 2.5))
            .put("rev", s.optBoolean("reversed", false))
            .put("yeh", s.optBoolean("persianYeh", true))
            .put("tr", s.optBoolean("translate", true) && canTranslate)
            .put("cast", s.optBoolean("castVoices", false))
            .put("autoNext", s.optBoolean("autoNext", true))
            .put("announceEnd", s.optBoolean("announceEnd", true))
            .put("readAhead", readAhead)
            .put("eachPage", readAhead == "page")
            .put("sentencePause", s.optString("sentencePause", "normal"))
            .put("repeatTimes", s.optInt("repeatTimes", 1).coerceIn(1, 5))
            .put("repeatPause", s.optDouble("repeatPause", 2.0))
            .put("exact", exact)
        ReadService.start(ctx, req)
    }

    private fun togglePlayPause() {
        if (ReadService.reading()) {
            ReadService.pause(!ReadService.paused())
        } else {
            startReadingNow(0, 0)
        }
    }

    fun goToPage(n: Int) {
        val target = n.coerceIn(1, max(1, pages))
        if (target == currentPage && paragraphs.isNotEmpty()) return
        val wasPlaying = ReadService.reading() && !ReadService.paused()
        if (ReadService.reading()) ReadService.stop()
        lastSyncedPlayPage = -1
        currentPage = target
        core.touchActivity()
        saveRecentPlace()
        loadPage(target)
        if (wasPlaying) startReadingNow(0, 0)
    }

    private fun saveRecentPlace() {
        if (bookKey.isEmpty()) return
        val s = settingsProvider()
        val recent = JSONObject(s.optJSONObject("recent")?.toString() ?: "{}")
        val storedName = if (ShelfCatalog.findByFile(bookKey) != null) title else fileName.ifEmpty { title }
        val entry = JSONObject()
            .put("n", storedName.take(120))
            .put("p", currentPage)
            .put("pages", pages)
            .put("t", System.currentTimeMillis())
        recent.put(bookKey, entry)
        // Prune to the 5 most recent entries so settings.recent stays well below the 4 KB limit.
        val all = ArrayList<Pair<String, Long>>()
        val ks = recent.keys()
        while (ks.hasNext()) {
            val k = ks.next()
            all.add(k to (recent.optJSONObject(k)?.optLong("t", 0L) ?: 0L))
        }
        all.sortByDescending { it.second }
        val pruned = JSONObject()
        val keepKeys = JSONArray()
        for ((k, _) in all.take(5)) {
            pruned.put(k, recent.optJSONObject(k))
            keepKeys.put(k)
        }
        core.postJson("/api/settings", JSONObject().put("recent", pruned)) { res ->
            if (res.ok && res.json != null) onUpdateSettings(res.json)
        }
        if (s.optBoolean("recentCopies", false)) {
            core.postJson("/api/recent_keep", JSONObject().put("keep", keepKeys)) {}
        }
    }

    private fun loadPage(n: Int, isStreamPoll: Boolean = false) {
        val gen = if (isStreamPoll) pageGen.get() else pageGen.incrementAndGet()
        if (!isStreamPoll) {
            updateProgressLabel()
            pageNavLbl.text = "${Theme.faDigits(n)} / ${Theme.faDigits(pages)}"
            paraContainer.removeAllViews()
            paraContainer.addView(theme.label(ctx, "در حال بارگذاری صفحه‌ی ${Theme.faDigits(n)}…", 15f, muted = true))
            pageBoxes = null
            lastHighlightPara = -1
        }

        val s = settingsProvider()
        val tr = s.optBoolean("translate", true) && canTranslate
        val q = "doc=${core.enc(docId)}&n=$n&rev=${s.optBoolean("reversed", false)}&yeh=${s.optBoolean("persianYeh", true)}&tr=$tr" +
            if (tr) "&partial=1" else ""
        core.getJson("/api/page", q) { res ->
            if (destroyed.get() || pageGen.get() != gen) return@getJson
            val j = res.json
            if (!res.ok || j == null) {
                if (!isStreamPoll) {
                    paraContainer.removeAllViews()
                    paraContainer.addView(theme.label(ctx, res.error ?: "صفحه باز نشد.", 15f).apply { setTextColor(theme.danger) })
                }
                return@getJson
            }
            val newLang = j.optString("lang", "")
            if (newLang.isNotEmpty()) bookLang = newLang
            val newCanTr = j.optBoolean("canTranslate", canTranslate)
            val newlyTranslatable = !canTranslate && newCanTr
            if (newCanTr != canTranslate) canTranslate = newCanTr
            if (newlyTranslatable && settingsProvider().optBoolean("translate", true)) {
                loadPage(n, isStreamPoll = false)
                return@getJson
            }
            if (j.optBoolean("needsPicture")) {
                paraContainer.removeAllViews()
                paraContainer.addView(theme.label(ctx, "در حال تشخیص متن صفحه‌ی اسکن‌شده (OCR)…", 15f, muted = true))
                supplyPictureForPage(n, retriesLeft = 15) { ok ->
                    if (destroyed.get() || pageGen.get() != gen) return@supplyPictureForPage
                    if (ok) loadPage(n)
                    else {
                        paraContainer.removeAllViews()
                        paraContainer.addView(theme.label(ctx, "تشخیص متن این صفحه‌ی اسکن‌شده ممکن نشد.", 15f).apply { setTextColor(theme.danger) })
                    }
                }
                return@getJson
            }
            val arr = j.optJSONArray("paragraphs") ?: JSONArray()
            val list = ArrayList<String>(arr.length())
            for (i in 0 until arr.length()) list.add(arr.optString(i))
            val isDone = !tr || j.optBoolean("done", true)
            val savedScrollY = if (isStreamPoll) textScroll.scrollY else 0
            val changed = !isStreamPoll || list != paragraphs
            paragraphs = list
            pageBoxes = j.optJSONObject("boxes")
            if (changed) {
                renderParagraphViews(translatingPending = tr && !isDone)
                if (isStreamPoll) {
                    textScroll.post { if (!destroyed.get()) textScroll.scrollTo(0, savedScrollY) }
                } else {
                    val scrollTarget = pendingScrollPara
                    pendingScrollPara = -1
                    if (scrollTarget in paraViews.indices) {
                        textScroll.post {
                            if (!destroyed.get() && scrollTarget in paraViews.indices) {
                                val v = paraViews[scrollTarget]
                                textScroll.smoothScrollTo(0, (v.top - textScroll.height / 4).coerceAtLeast(0))
                            }
                        }
                    } else {
                        textScroll.scrollTo(0, 0)
                    }
                }
            }
            if (!isStreamPoll && showOriginalPage && pdfId > 0) loadOriginalBitmap(n)
            if (tr && !isDone) {
                ui.postDelayed({ if (!destroyed.get() && pageGen.get() == gen) loadPage(n, isStreamPoll = true) }, 600L)
            }
        }
    }

    private fun supplyPictureForPage(pageNum: Int, retriesLeft: Int = 0, onDone: ((Boolean) -> Unit)? = null) {
        if (pdfId <= 0) {
            onDone?.invoke(false)
            return
        }
        if (!ocrBusy.compareAndSet(false, true)) {
            if (retriesLeft > 0 && !destroyed.get()) {
                ui.postDelayed({ if (!destroyed.get()) supplyPictureForPage(pageNum, retriesLeft - 1, onDone) }, 350L)
            } else {
                onDone?.invoke(false)
            }
            return
        }
        core.runBg {
            var ok = false
            try {
                val gray = pdf.gray(pdfId, pageNum, 200)
                if (gray != null) {
                    val r = core.postBytesSync("/api/page_picture", gray, "doc=${core.enc(docId)}&n=$pageNum", wipeInput = true)
                    ok = r.ok
                }
            } finally {
                ocrBusy.set(false)
                if (onDone != null) ui.post { onDone(ok) }
            }
        }
    }

    private fun renderParagraphViews(translatingPending: Boolean = false) {
        paraContainer.removeAllViews()
        val views = ArrayList<TextView>(paragraphs.size)
        if (paragraphs.isEmpty()) {
            val emptyMsg = if (translatingPending) "در حال ترجمه‌ی آفلاین صفحه…" else "(این صفحه متنی ندارد.)"
            paraContainer.addView(theme.label(ctx, emptyMsg, 15f, muted = true))
            paraViews = emptyList()
            return
        }
        paragraphs.forEachIndexed { idx, txt ->
            val tv = TextView(ctx).apply {
                theme.rtl(this)
                text = txt
                typeface = theme.bookTypeface()
                textSize = theme.bookTextSp()
                setTextColor(theme.ink)
                setLineSpacing(0f, theme.bookLineMult())
                textDirection = View.TEXT_DIRECTION_FIRST_STRONG
                setPadding(theme.dp(6), theme.dp(6), theme.dp(6), theme.dp(10))
                setOnClickListener { startReadingNow(idx, 0) }
                setOnLongClickListener {
                    showParagraphActions(idx, txt)
                    true
                }
            }
            views.add(tv)
            paraContainer.addView(tv, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        }
        if (translatingPending) {
            paraContainer.addView(theme.label(ctx, "در حال ترجمه‌ی ادامه‌ی صفحه…", 13f, muted = true).apply {
                setPadding(theme.dp(6), theme.dp(8), theme.dp(6), theme.dp(12))
            })
        }
        paraViews = views
    }

    private fun toggleViewMode() {
        if (pdfId <= 0) return
        showOriginalPage = !showOriginalPage
        viewModeBtn.text = if (showOriginalPage) "نمایش متن" else "صفحه اصلی"
        textScroll.visibility = if (showOriginalPage) View.GONE else View.VISIBLE
        zoomView.visibility = if (showOriginalPage) View.VISIBLE else View.GONE
        if (showOriginalPage) loadOriginalBitmap(currentPage)
    }

    private fun loadOriginalBitmap(pageNum: Int) {
        val cached = synchronized(pageBitmaps) { pageBitmaps[pageNum] }
        if (cached != null && !cached.isRecycled) {
            zoomView.setPageBitmap(cached)
            return
        }
        val targetW = max(ctx.resources.displayMetrics.widthPixels, 1080).coerceAtMost(2400)
        core.runBg {
            val imgBytes = pdf.render(pdfId, pageNum, targetW) ?: return@runBg
            val bmp = try {
                BitmapFactory.decodeByteArray(imgBytes, 0, imgBytes.size)
            } catch (_: OutOfMemoryError) {
                null
            } finally {
                imgBytes.fill(0)
            }
            if (bmp == null) return@runBg
            ui.post {
                if (destroyed.get()) {
                    bmp.recycle()
                    return@post
                }
                synchronized(pageBitmaps) { pageBitmaps[pageNum] = bmp }
                if (currentPage == pageNum && showOriginalPage) zoomView.setPageBitmap(bmp)
            }
        }
    }

    private fun updatePlaybackUi() {
        val st = try { JSONObject(ReadService.status()) } catch (_: Exception) { return }
        val active = st.optBoolean("active")
        val paused = st.optBoolean("paused")
        val phase = st.optString("phase")
        val waitReason = st.optString("waitReason")
        val pauseReason = st.optString("pauseReason")
        val progress = st.optInt("progress", -1)
        val needPic = st.optInt("needPicturePage", 0)
        val sleepLeft = st.optDouble("sleepLeft", 0.0)
        val sleepUntil = st.optInt("sleepUntilPage", 0)

        if (needPic > 0) supplyPictureForPage(needPic)

        // Playlist continuous auto-next book handling
        if (active && phase == "next_book") {
            maybeOpenNextInPlaylist()
        }

        playPauseBtn.text = when {
            !active -> "▶ خواندن"
            paused -> "▶ ادامه"
            else -> "⏸ مکث"
        }
        sleepBtn.text = when {
            sleepLeft > 0 -> "خواب ${Theme.faDigits((sleepLeft / 60.0).toInt().coerceAtLeast(1))}د"
            sleepUntil > 0 -> "تا ص ${Theme.faDigits(sleepUntil)}"
            else -> "خواب"
        }

        val banner = when {
            waitReason.isNotEmpty() -> waitReason
            paused && pauseReason.isNotEmpty() -> pauseReason
            st.optString("error").isNotEmpty() -> st.optString("error")
            else -> ""
        }
        if (banner.isNotEmpty()) {
            statusBox.visibility = View.VISIBLE
            statusText.text = banner
            if (progress in 0..100) {
                statusBar.visibility = View.VISIBLE
                statusBar.isIndeterminate = false
                statusBar.progress = progress
            } else if (waitReason.isNotEmpty()) {
                statusBar.visibility = View.VISIBLE
                statusBar.isIndeterminate = true
            } else {
                statusBar.visibility = View.GONE
            }
        } else {
            statusBox.visibility = View.GONE
        }

        if (!active || st.optString("doc") != docId) {
            lastSyncedPlayPage = -1
            clearHighlight()
            return
        }
        val playPage = st.optInt("page", currentPage)
        if (playPage in 1..pages && playPage != lastSyncedPlayPage) {
            lastSyncedPlayPage = playPage
            if (playPage != currentPage) {
                currentPage = playPage
                saveRecentPlace()
                loadPage(playPage)
                return
            }
        }
        if (playPage != currentPage) {
            clearHighlight()
            return
        }
        val para = st.optInt("para", -1)
        val start = st.optInt("start", 0)
        val end = st.optInt("end", 0)
        val elapsed = st.optDouble("elapsed", 0.0)
        val dur = st.optDouble("duration", 0.0)
        applyHighlight(para, start, end, elapsed, dur)
    }

    private fun maybeOpenNextInPlaylist() {
        val list = settingsProvider().optJSONArray("playlist") ?: return
        var idx = -1
        for (i in 0 until list.length()) {
            if (list.optJSONObject(i)?.optString("k") == bookKey) { idx = i; break }
        }
        if (idx < 0 || idx + 1 >= list.length()) return
        val next = list.optJSONObject(idx + 1) ?: return
        val nextKey = next.optString("k")
        if (nextKey.isEmpty() || nextKey == autoOpenedNextKey) return
        autoOpenedNextKey = nextKey
        onOpenNextPlaylistBook(nextKey, next.optString("n", nextKey))
    }

    private fun clearHighlight() {
        if (lastHighlightPara in paraViews.indices) {
            paraViews[lastHighlightPara].text = paragraphs[lastHighlightPara]
        }
        lastHighlightPara = -1
        for (v in paraViews) v.alpha = 1f
        zoomView.setHighlightBoxes(null, 0f, 0f)
    }

    private fun applyHighlight(para: Int, start: Int, end: Int, elapsed: Double, duration: Double) {
        if (para !in paragraphs.indices || para !in paraViews.indices) {
            clearHighlight()
            return
        }
        val txt = paragraphs[para]
        val s = start.coerceIn(0, txt.length)
        val e = end.coerceIn(s, txt.length)
        var wordStart = -1
        var wordEnd = -1
        if (e > s && duration > 0.05) {
            val frac = (elapsed / duration).coerceIn(0.0, 0.999)
            val target = s + ((e - s) * frac).toInt()
            var ws = target
            while (ws > s && !txt[ws - 1].isWhitespace()) ws--
            var we = target
            while (we < e && !txt[we].isWhitespace()) we++
            if (we > ws) {
                wordStart = ws
                wordEnd = we
            }
        }
        if (para == lastHighlightPara && s == lastHighlightStart && e == lastHighlightEnd && wordStart == lastHighlightWord) return
        if (focusMode) {
            for (i in paraViews.indices) paraViews[i].alpha = if (i == para) 1f else 0.36f
        }
        if (lastHighlightPara in paraViews.indices && lastHighlightPara != para) {
            paraViews[lastHighlightPara].text = paragraphs[lastHighlightPara]
        }
        val span = SpannableStringBuilder(txt)
        if (e > s) span.setSpan(BackgroundColorSpan(theme.highlightBg), s, e, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        if (wordEnd > wordStart) {
            span.setSpan(BackgroundColorSpan(theme.highlightWordBg), wordStart, wordEnd, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            span.setSpan(ForegroundColorSpan(theme.highlightWordInk), wordStart, wordEnd, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        paraViews[para].text = span

        val changedPara = para != lastHighlightPara
        lastHighlightPara = para
        lastHighlightStart = s
        lastHighlightEnd = e
        lastHighlightWord = wordStart
        if (changedPara && !showOriginalPage) {
            val v = paraViews[para]
            val targetY = (v.top - textScroll.height / 3).coerceAtLeast(0)
            textScroll.smoothScrollTo(0, targetY)
        }
        if (showOriginalPage) {
            val b = pageBoxes
            val w = b?.optDouble("w", 0.0)?.toFloat() ?: 0f
            val h = b?.optDouble("h", 0.0)?.toFloat() ?: 0f
            val rects = b?.optJSONArray("paras")?.optJSONArray(para)
            zoomView.setHighlightBoxes(rects, w, h)
        }
    }

    private fun showParagraphActions(paraIdx: Int, paraText: String) {
        val actions = arrayOf(
            "خواندن از این بند",
            "اصلاح تلفظ یا لغت‌نامه‌ی یک کلمه",
            "ویرایش متن این بند",
            "جایگزینی یک کلمه در کل کتاب",
            "ثبت نشانک و یادداشت",
            "افزودن به فهرست بدخوانی",
            "کپی این بند",
        )
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("ابزار بند ${Theme.faDigits(paraIdx + 1)}")
                .setItems(actions) { _, which ->
                    when (which) {
                        0 -> startReadingNow(paraIdx, 0)
                        1 -> showWordPicker(paraText) { word -> onOpenPronunciation(word) }
                        2 -> showEditParagraphDialog(paraText)
                        3 -> showReplaceWordDialog()
                        4 -> showAddBookmarkDialog(paraIdx, paraText)
                        5 -> showWordPicker(paraText) { word -> addMisreadWord(word, paraText) }
                        6 -> {
                            Server.copySensitive(ctx, paraText)
                            Toast.makeText(ctx, "بند کپی شد (پاک‌سازی خودکار پس از ۹۰ ثانیه).", Toast.LENGTH_SHORT).show()
                        }
                    }
                },
        )
    }

    private fun showWordPicker(text: String, onPicked: (String) -> Unit) {
        val words = text.split(Regex("[\\s،؛.!؟«»()\\[\\]{}:\"'\\-–—/…]+")).map { it.trim() }.filter { it.length >= 2 }.distinct().take(200)
        if (words.isEmpty()) return
        theme.showThemedList(ctx, "کدام کلمه؟", words) { i -> onPicked(words[i]) }
    }

    private fun editQuery(): String {
        val s = settingsProvider()
        val tr = s.optBoolean("translate", true) && canTranslate
        return "doc=${core.enc(docId)}&rev=${s.optBoolean("reversed", false)}&yeh=${s.optBoolean("persianYeh", true)}&tr=$tr"
    }

    private fun showEditParagraphDialog(shown: String) {
        val box = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(16), theme.dp(10), theme.dp(16), theme.dp(8)) }
        val input = theme.secureInput(ctx, "متن ویرایش‌شده", multiline = true).apply { setText(shown); minLines = 5 }
        box.addView(input)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("ویرایش این بند")
                .setView(box)
                .setPositiveButton("ذخیره") { _, _ ->
                    val next = input.text.toString()
                    val req = JSONObject().put("kind", "paragraph").put("n", currentPage).put("shown", shown).put("text", next)
                    core.postJson("/api/edit", req, editQuery()) { res ->
                        if (res.ok) loadPage(currentPage)
                        else Toast.makeText(ctx, res.error ?: "ذخیره نشد.", Toast.LENGTH_LONG).show()
                    }
                }
                .setNegativeButton("لغو", null),
            onDismiss = { input.setText("") },
        )
    }

    private fun showReplaceWordDialog() {
        val box = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(16), theme.dp(10), theme.dp(16), theme.dp(8)) }
        val fromIn = theme.secureInput(ctx, "کلمه‌ی فعلی (غلط)")
        val toIn = theme.secureInput(ctx, "جایگزین (درست)")
        box.addView(fromIn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
        box.addView(toIn)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("جایگزینی کلمه در کل کتاب")
                .setView(box)
                .setPositiveButton("اعمال") { _, _ ->
                    val f = fromIn.text.toString().trim()
                    val t = toIn.text.toString().trim()
                    if (f.isEmpty()) return@setPositiveButton
                    val req = JSONObject().put("kind", "word").put("n", currentPage).put("from", f).put("to", t)
                    core.postJson("/api/edit", req, editQuery()) { res ->
                        if (res.ok) {
                            val found = res.json?.optInt("found", -1) ?: -1
                            if (found >= 0) Toast.makeText(ctx, "در ${Theme.faDigits(found)} جا اعمال شد.", Toast.LENGTH_SHORT).show()
                            loadPage(currentPage)
                        } else Toast.makeText(ctx, res.error ?: "اعمال نشد.", Toast.LENGTH_LONG).show()
                    }
                }
                .setNegativeButton("لغو", null),
            onDismiss = { fromIn.setText(""); toIn.setText("") },
        )
    }

    private fun addMisreadWord(word: String, sentence: String) {
        core.getJson("/api/misread") { res ->
            if (destroyed.get()) return@getJson
            val arr = res.json?.optJSONArray("words") ?: JSONArray()
            arr.put(JSONObject().put("word", word).put("text", sentence.take(160)))
            core.postJson("/api/misread", JSONObject().put("words", arr)) {
                Toast.makeText(ctx, "«$word» به فهرست بدخوانی اضافه شد.", Toast.LENGTH_SHORT).show()
            }
        }
    }

    private fun showAddBookmarkDialog(paraIdx: Int, snippet: String) {
        val mKey = ShelfCatalog.marksKey(bookKey)
        if (mKey.isEmpty()) return
        val box = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(16), theme.dp(10), theme.dp(16), theme.dp(8)) }
        val noteIn = theme.secureInput(ctx, "یادداشت شما (اختیاری)", multiline = true)
        box.addView(theme.label(ctx, "صفحه‌ی ${Theme.faDigits(currentPage)} — ${snippet.take(80)}", 13f, muted = true))
        box.addView(noteIn)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("ثبت نشانک و یادداشت")
                .setView(box)
                .setPositiveButton("ذخیره") { _, _ ->
                    val note = noteIn.text.toString().trim()
                    core.getJson("/api/marks", "key=${core.enc(mKey)}") { res ->
                        if (destroyed.get()) return@getJson
                        val arr = res.json?.optJSONArray("marks") ?: JSONArray()
                        arr.put(JSONObject().put("page", currentPage).put("p", paraIdx).put("text", snippet.take(140)).put("note", note).put("at", System.currentTimeMillis()))
                        core.postJson("/api/marks", JSONObject().put("marks", arr), "key=${core.enc(mKey)}") { saveRes ->
                            if (saveRes.ok) Toast.makeText(ctx, "نشانک ذخیره شد.", Toast.LENGTH_SHORT).show()
                            else Toast.makeText(ctx, saveRes.error ?: "ذخیره‌ی نشانک ممکن نشد.", Toast.LENGTH_LONG).show()
                        }
                    }
                }
                .setNegativeButton("لغو", null),
            onDismiss = { noteIn.setText("") },
        )
    }

    private fun showJumpPageDialog() {
        val box = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(18), theme.dp(12), theme.dp(18), theme.dp(8)) }
        val inp = theme.secureInput(ctx, "شماره صفحه (۱ تا $pages)").apply { setText(currentPage.toString()) }
        box.addView(inp)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("رفتن به صفحه")
                .setView(box)
                .setPositiveButton("برو") { _, _ ->
                    ToolsAndSettingsDialogs.parseIntDigits(inp.text.toString())?.let { goToPage(it) }
                }
                .setNegativeButton("لغو", null),
        )
    }

    private fun showSleepDialog() {
        val items = listOf("خاموش", "۵ دقیقه", "۱۰ دقیقه", "۱۵ دقیقه", "۳۰ دقیقه", "۶۰ دقیقه", "تا پایان این صفحه", "تا پایان این فصل")
        val secs = longArrayOf(0, 300, 600, 900, 1800, 3600, -1, -2)
        theme.showThemedList(ctx, "تایمر خواب", items) { i ->
            val v = secs[i]
            when {
                v == -1L -> ReadService.setSleep(0, currentPage + 1)
                v == -2L -> {
                    core.runBg {
                        val res = core.getJsonSync("/api/chapters", "doc=${core.enc(docId)}")
                        val chapters = res.json?.optJSONArray("chapters") ?: JSONArray()
                        val list = if (chapters.length() > 0) chapters else if (pdfId > 0) pdf.outline(pdfId) else JSONArray()
                        var nextPg = -1
                        for (k in 0 until list.length()) {
                            val pg = list.optJSONObject(k)?.optInt("page", -1) ?: -1
                            if (pg > currentPage && (nextPg < 0 || pg < nextPg)) nextPg = pg
                        }
                        ui.post {
                            if (destroyed.get() || Server.isLocked()) return@post
                            if (nextPg in 1..pages) {
                                ReadService.setSleep(0, nextPg)
                                Toast.makeText(ctx, "تایمر خواب تا صفحه‌ی ${Theme.faDigits(nextPg)} (فصل بعد) تنظیم شد.", Toast.LENGTH_SHORT).show()
                            } else {
                                ReadService.setSleep(0, currentPage + 1)
                                Toast.makeText(ctx, "فصل بعدی یافت نشد؛ تایمر تا پایان این صفحه تنظیم شد.", Toast.LENGTH_SHORT).show()
                            }
                        }
                    }
                }
                else -> ReadService.setSleep(v, 0)
            }
        }
    }

    private fun showSpeedDialog() {
        val stops = doubleArrayOf(0.75, 0.9, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0)
        val cur = settingsProvider().optDouble("speed", 1.0)
        val labels = stops.map { s ->
            val mark = if (kotlin.math.abs(s - cur) < 0.03) "✓ " else ""
            val tag = if (kotlin.math.abs(s - 1.0) < 0.01) " (عادی)" else ""
            "$mark${ToolsAndSettingsDialogs.formatSpeed(s)}×$tag"
        }
        theme.showThemedList(ctx, "سرعت خواندن", labels) { i ->
            val next = stops[i]
            core.postJson("/api/settings", JSONObject().put("speed", next)) { res ->
                if (res.ok && res.json != null) {
                    onUpdateSettings(res.json)
                    speedBtn.text = currentSpeedLabel()
                    updateProgressLabel()
                    syncPlaybackIfActive()
                }
            }
        }
    }

    private fun cycleRepeat() {
        val cur = settingsProvider().optInt("repeatTimes", 1)
        val next = if (cur >= 5) 1 else cur + 1
        core.postJson("/api/settings", JSONObject().put("repeatTimes", next)) { res ->
            if (res.ok && res.json != null) {
                onUpdateSettings(res.json)
                repeatBtn.text = currentRepeatLabel()
                updateProgressLabel()
                syncPlaybackIfActive()
            }
        }
    }

    private fun showMoreMenu() {
        val entries = ArrayList<Pair<String, () -> Unit>>()
        entries.add("فهرست مطالب و فصل‌ها" to { showChaptersDialog() })
        entries.add("نشانک‌ها و یادداشت‌ها" to { showBookmarksDialog() })
        entries.add("جستجو در این صفحه" to { showSearchDialog() })
        entries.add("جستجو در کل کتاب" to { showWholeBookSearchDialog() })
        entries.add("واژه‌های دشوار و مشکوک" to { showHardWordsDialog() })
        entries.add("فهرست بدخوانی‌ها" to { showMisreadDialog() })
        entries.add("کپی متن صفحه" to {
            Server.copySensitive(ctx, paragraphs.joinToString("\n\n"))
            Toast.makeText(ctx, "متن صفحه کپی شد (پاک‌سازی پس از ۹۰ ثانیه).", Toast.LENGTH_SHORT).show()
        })
        if (canTranslate) {
            val trOn = settingsProvider().optBoolean("translate", true)
            entries.add((if (trOn) "خاموش کردن ترجمه‌ی فارسی" else "ترجمه‌ی آفلاین به فارسی") to {
                val next = !settingsProvider().optBoolean("translate", true)
                core.postJson("/api/settings", JSONObject().put("translate", next)) { res ->
                    if (res.ok && res.json != null) {
                        onUpdateSettings(res.json)
                        loadPage(currentPage)
                        syncPlaybackIfActive()
                    }
                }
            })
            if (trOn) entries.add("مقایسه با متن اصلی (دوزبانه)" to { showBilingualCompareDialog() })
        }
        entries.add((if (focusMode) "خروج از نمای خلوت" else "نمای خلوت (حالت تمرکز)") to { toggleFocusMode() })
        entries.add("تمرین گفتار" to { onOpenSpeechPractice() })
        entries.add("تغییر وضعیت متن معکوس (RTL)" to {
            val next = !settingsProvider().optBoolean("reversed", false)
            core.postJson("/api/settings", JSONObject().put("reversed", next)) { res ->
                if (res.ok && res.json != null) {
                    onUpdateSettings(res.json)
                    loadPage(currentPage)
                    syncPlaybackIfActive()
                }
            }
        })
        entries.add("افزودن به فهرست شنیدن" to {
            if (bookKey.isNotEmpty()) onAddToPlaylist(bookKey, if (ShelfCatalog.findByFile(bookKey) != null) title else fileName.ifEmpty { title })
        })
        entries.add("واگرد آخرین ویرایش" to {
            core.postJson("/api/edit", JSONObject().put("kind", "undo").put("n", currentPage), editQuery()) { res ->
                if (res.ok) loadPage(currentPage) else Toast.makeText(ctx, res.error ?: "ویرایشی برای واگرد نیست.", Toast.LENGTH_SHORT).show()
            }
        })
        entries.add("تنظیمات" to { onOpenSettings() })
        if (lockEnabled) entries.add("قفل کردن برنامه" to { onLockNow() })
        theme.showThemedList(ctx, "ابزارهای کتاب", entries.map { it.first }) { idx ->
            entries.getOrNull(idx)?.second?.invoke()
        }
    }

    private fun toggleFocusMode() {
        focusMode = !focusMode
        val vis = if (focusMode) View.GONE else View.VISIBLE
        if (::navBar.isInitialized) navBar.visibility = vis
        if (::navDivider.isInitialized) navDivider.visibility = vis
        for (i in paraViews.indices) {
            paraViews[i].alpha = if (focusMode && lastHighlightPara in paraViews.indices && i != lastHighlightPara) 0.36f else 1f
        }
        core.postJson("/api/settings", JSONObject().put("focusMode", focusMode)) { res ->
            if (res.ok && res.json != null) onUpdateSettings(res.json)
        }
        Toast.makeText(ctx, if (focusMode) "نمای خلوت روشن شد." else "نمای عادی بازگشت.", Toast.LENGTH_SHORT).show()
    }

    private fun showBilingualCompareDialog() {
        val s = settingsProvider()
        val q = "doc=${core.enc(docId)}&n=$currentPage&rev=${s.optBoolean("reversed", false)}&yeh=${s.optBoolean("persianYeh", true)}&tr=false"
        core.getJson("/api/page", q) { res ->
            if (destroyed.get() || res.locked) return@getJson
            val orig = res.json?.optJSONArray("paragraphs") ?: JSONArray()
            val count = max(orig.length(), paragraphs.size)
            if (count == 0) {
                Toast.makeText(ctx, "متنی در این صفحه برای مقایسه نیست.", Toast.LENGTH_SHORT).show()
                return@getJson
            }
            val scroll = ScrollView(ctx).apply { theme.rtl(this) }
            val col = LinearLayout(ctx).apply {
                theme.rtl(this); orientation = LinearLayout.VERTICAL
                setPadding(theme.dp(14), theme.dp(10), theme.dp(14), theme.dp(14))
            }
            for (i in 0 until count) {
                val card = theme.card(ctx)
                val o = orig.optString(i).trim()
                val t = paragraphs.getOrNull(i)?.trim().orEmpty()
                if (o.isNotEmpty()) {
                    val origLbl = theme.label(ctx, o, 14f, muted = true).apply {
                        textDirection = View.TEXT_DIRECTION_FIRST_STRONG
                        setPadding(0, 0, 0, theme.dp(6))
                    }
                    card.addView(origLbl)
                }
                if (t.isNotEmpty()) {
                    card.addView(theme.label(ctx, t, 15f))
                }
                col.addView(card, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
            }
            scroll.addView(col)
            DialogGuard.show(
                AlertDialog.Builder(ctx)
                    .setTitle("مقایسه با متن اصلی — ص ${Theme.faDigits(currentPage)}")
                    .setView(scroll)
                    .setNegativeButton("بستن", null),
            )
        }
    }

    private fun showChaptersDialog() {
        core.runBg {
            val res = core.getJsonSync("/api/chapters", "doc=${core.enc(docId)}")
            val chapters = res.json?.optJSONArray("chapters") ?: JSONArray()
            val outline = if (chapters.length() == 0 && pdfId > 0) pdf.outline(pdfId) else JSONArray()
            val list = if (chapters.length() > 0) chapters else outline
            ui.post {
                if (destroyed.get() || Server.isLocked()) return@post
                if (list.length() == 0) {
                    Toast.makeText(ctx, "فهرست فصلی برای این کتاب یافت نشد.", Toast.LENGTH_SHORT).show()
                    return@post
                }
                val labels = Array(list.length()) { i ->
                    val o = list.optJSONObject(i)
                    val pg = o?.optInt("page", -1) ?: -1
                    val t = o?.optString("title", "فصل") ?: "فصل"
                    if (pg > 0) "$t (ص ${Theme.faDigits(pg)})" else t
                }
                DialogGuard.show(
                    AlertDialog.Builder(ctx)
                        .setTitle("فهرست مطالب")
                        .setItems(labels) { _, i ->
                            val pg = list.optJSONObject(i)?.optInt("page", -1) ?: -1
                            if (pg in 1..pages) goToPage(pg)
                        },
                )
            }
        }
    }

    private fun showBookmarksDialog() {
        val mKey = ShelfCatalog.marksKey(bookKey)
        if (mKey.isEmpty()) return
        core.getJson("/api/marks", "key=${core.enc(mKey)}") { res ->
            if (destroyed.get() || res.locked) return@getJson
            val arr = res.json?.optJSONArray("marks") ?: JSONArray()
            if (arr.length() == 0) {
                Toast.makeText(ctx, "هنوز نشانک یا یادداشتی برای این کتاب ثبت نشده است.", Toast.LENGTH_SHORT).show()
                return@getJson
            }
            val list = ArrayList<JSONObject>()
            for (i in 0 until arr.length()) arr.optJSONObject(i)?.let { list.add(JSONObject(it.toString())) }
            val scroll = ScrollView(ctx).apply { theme.rtl(this) }
            val col = LinearLayout(ctx).apply {
                theme.rtl(this); orientation = LinearLayout.VERTICAL
                setPadding(theme.dp(14), theme.dp(10), theme.dp(14), theme.dp(12))
            }
            var dlg: AlertDialog? = null
            fun rebuild() {
                col.removeAllViews()
                if (list.isEmpty()) {
                    col.addView(theme.label(ctx, "نشانکی باقی نمانده است.", 14f, muted = true))
                    return
                }
                list.forEachIndexed { idx, o ->
                    val pg = o.optInt("page", 1)
                    val pIdx = o.optInt("p", -1)
                    val note = o.optString("note").orEmpty()
                    val quote = o.optString("text").orEmpty()
                    val card = theme.card(ctx)
                    card.addView(theme.label(ctx, "صفحه‌ی ${Theme.faDigits(pg)}", 14f, boldText = true))
                    if (note.isNotEmpty()) card.addView(theme.label(ctx, note, 14f))
                    if (quote.isNotEmpty()) card.addView(theme.label(ctx, quote.take(100), 12f, muted = true))
                    val row = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
                    row.addView(theme.button(ctx, "رفتن", primary = true) {
                        dlg?.dismiss()
                        if (pg == currentPage && pIdx in paraViews.indices) {
                            val v = paraViews[pIdx]
                            textScroll.smoothScrollTo(0, (v.top - textScroll.height / 4).coerceAtLeast(0))
                        } else {
                            if (pIdx >= 0) pendingScrollPara = pIdx
                            goToPage(pg)
                        }
                    }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
                    row.addView(theme.button(ctx, "حذف", dangerBtn = true) {
                        list.removeAt(idx)
                        core.postJson("/api/marks", JSONObject().put("marks", JSONArray(list)), "key=${core.enc(mKey)}") {
                            rebuild()
                        }
                    }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
                    card.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })
                    col.addView(card, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
                }
            }
            rebuild()
            scroll.addView(col)
            dlg = DialogGuard.show(
                AlertDialog.Builder(ctx)
                    .setTitle("نشانک‌ها و یادداشت‌ها")
                    .setView(scroll)
                    .setNeutralButton("برون‌بری Markdown") { _, _ ->
                        val md = buildString {
                            append("# ").append(title).append("\n\n")
                            for (o in list) {
                                append("- صفحه ").append(o.optInt("page", 1)).append(": ")
                                append(o.optString("note").ifEmpty { o.optString("text") }).append("\n")
                            }
                        }
                        core.postJson("/api/marks_export", JSONObject().put("name", title).put("text", md)) {}
                    }
                    .setNegativeButton("بستن", null),
            )
        }
    }

    private fun normFa(s: String): String {
        val sb = StringBuilder(s.length)
        var prevSpace = false
        for (ch in s) {
            when (ch) {
                in '\u064B'..'\u065F', '\u0670', '\u0640' -> continue
                '\u200C', '\u00A0', '\t', '\n', '\r', ' ' -> {
                    if (!prevSpace) {
                        sb.append(' ')
                        prevSpace = true
                    }
                }
                'ي', 'ى' -> { sb.append('ی'); prevSpace = false }
                'ك' -> { sb.append('ک'); prevSpace = false }
                'أ', 'إ', 'ٱ' -> { sb.append('ا'); prevSpace = false }
                'ۀ' -> { sb.append('ه'); prevSpace = false }
                else -> { sb.append(ch.lowercaseChar()); prevSpace = false }
            }
        }
        return sb.toString().trim()
    }

    private fun showSearchDialog() {
        val box = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(16), theme.dp(10), theme.dp(16), theme.dp(8)) }
        val inp = theme.secureInput(ctx, "عبارت جستجو در این صفحه…")
        box.addView(inp)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("جستجو در این صفحه")
                .setView(box)
                .setPositiveButton("بیاب") { _, _ ->
                    val q = normFa(inp.text.toString())
                    if (q.isEmpty()) return@setPositiveButton
                    val idx = paragraphs.indexOfFirst { normFa(it).contains(q) }
                    if (idx >= 0 && idx in paraViews.indices) {
                        val v = paraViews[idx]
                        textScroll.smoothScrollTo(0, (v.top - textScroll.height / 4).coerceAtLeast(0))
                        Toast.makeText(ctx, "در بند ${Theme.faDigits(idx + 1)} پیدا شد.", Toast.LENGTH_SHORT).show()
                    } else {
                        Toast.makeText(ctx, "در این صفحه پیدا نشد.", Toast.LENGTH_SHORT).show()
                    }
                }
                .setNegativeButton("لغو", null),
            onDismiss = { inp.setText("") },
        )
    }

    private fun showWholeBookSearchDialog() {
        val box = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(16), theme.dp(10), theme.dp(16), theme.dp(8)) }
        val inp = theme.secureInput(ctx, "عبارت جستجو در کل کتاب (دست‌کم ۲ حرف)…")
        box.addView(inp)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("جستجو در کل کتاب")
                .setView(box)
                .setPositiveButton("جستجو") { _, _ ->
                    val q = normFa(inp.text.toString())
                    if (q.length < 2) {
                        Toast.makeText(ctx, "دست‌کم دو حرف بنویسید.", Toast.LENGTH_SHORT).show()
                        return@setPositiveButton
                    }
                    runWholeBookSearch(q)
                }
                .setNegativeButton("لغو", null),
            onDismiss = { inp.setText("") },
        )
    }

    private fun runWholeBookSearch(normQuery: String) {
        val cancelled = AtomicBoolean(false)
        val statusLbl = theme.label(ctx, "در حال جستجو در صفحه‌ی ۱ از ${Theme.faDigits(pages)}…", 14f, muted = true).apply {
            setPadding(theme.dp(18), theme.dp(14), theme.dp(18), theme.dp(10))
        }
        val progDlg = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("جستجو در کل کتاب")
                .setView(statusLbl)
                .setNegativeButton("توقف") { _, _ -> cancelled.set(true) },
            onDismiss = { cancelled.set(true) },
        )
        val s = settingsProvider()
        val rev = s.optBoolean("reversed", false)
        val yeh = s.optBoolean("persianYeh", true)
        // Always search untranslated source pages directly so whole-book search stays instant and never stalls translating 100s of pages.
        val tr = false
        core.runBg {
            val hits = ArrayList<Triple<Int, Int, String>>() // page, paraIdx, label
            val maxHits = 150
            for (pg in 1..pages) {
                if (cancelled.get() || destroyed.get() || Server.isLocked() || hits.size >= maxHits) break
                if (pg == 1 || pg % 5 == 0) {
                    val foundNow = hits.size
                    ui.post {
                        if (!cancelled.get() && !destroyed.get()) {
                            statusLbl.text = "در حال جستجو در صفحه‌ی ${Theme.faDigits(pg)} از ${Theme.faDigits(pages)}… (${Theme.faDigits(foundNow)} مورد)"
                        }
                    }
                }
                val q = "doc=${core.enc(docId)}&n=$pg&rev=$rev&yeh=$yeh&tr=$tr"
                val res = core.getJsonSync("/api/page", q)
                if (!res.ok || res.json == null || res.json.optBoolean("needsPicture")) continue
                val arr = res.json.optJSONArray("paragraphs") ?: continue
                for (pi in 0 until arr.length()) {
                    if (hits.size >= maxHits) break
                    val raw = arr.optString(pi)
                    val norm = normFa(raw)
                    val at = norm.indexOf(normQuery)
                    if (at >= 0) {
                        val words = raw.trim().split(Regex("[\\s\\u200C]+")).filter { it.isNotEmpty() }
                        val beforeWords = norm.substring(0, at).split(' ').size - 1
                        val from = (beforeWords - 4).coerceIn(0, words.size)
                        val to = (beforeWords + 8).coerceIn(from, words.size)
                        val snip = words.subList(from, to).joinToString(" ").take(110)
                        hits.add(Triple(pg, pi, "ص ${Theme.faDigits(pg)}: …$snip…"))
                    }
                }
            }
            ui.post {
                try { progDlg.dismiss() } catch (_: Exception) { }
                if (destroyed.get() || Server.isLocked()) return@post
                if (hits.isEmpty()) {
                    Toast.makeText(ctx, if (cancelled.get()) "جستجو متوقف شد." else "چیزی پیدا نشد.", Toast.LENGTH_SHORT).show()
                    return@post
                }
                val labels = Array(hits.size) { hits[it].third }
                val titleStr = "نتایج جستجو (${Theme.faDigits(hits.size)} مورد" + (if (hits.size >= maxHits) " — ۱۵۰ مورد اول)" else ")")
                DialogGuard.show(
                    AlertDialog.Builder(ctx)
                        .setTitle(titleStr)
                        .setItems(labels) { _, i ->
                            val (pg, pi, _) = hits[i]
                            if (pg == currentPage && pi in paraViews.indices) {
                                val v = paraViews[pi]
                                textScroll.smoothScrollTo(0, (v.top - textScroll.height / 4).coerceAtLeast(0))
                            } else {
                                pendingScrollPara = pi
                                goToPage(pg)
                            }
                        }
                        .setNegativeButton("بستن", null),
                )
            }
        }
    }

    private fun showHardWordsDialog() {
        val req = JSONObject().put("paras", JSONArray(paragraphs)).put("translated", settingsProvider().optBoolean("translate", true) && canTranslate)
        core.postJson("/api/words", req, "doc=${core.enc(docId)}&n=$currentPage") { res ->
            if (destroyed.get() || res.locked) return@postJson
            val hard = res.json?.optJSONArray("hard") ?: JSONArray()
            val doubt = res.json?.optJSONArray("doubt") ?: JSONArray()
            val items = ArrayList<String>()
            val words = ArrayList<String>()
            for (i in 0 until hard.length()) {
                val h = hard.optJSONObject(i) ?: continue
                val w = h.optString("word")
                words.add(w)
                items.add("$w — ${h.optString("meaning")}")
            }
            for (i in 0 until doubt.length()) {
                val d = doubt.optJSONObject(i) ?: continue
                val w = d.optString("word")
                words.add(w)
                items.add("مشکوک (اسکن): $w")
            }
            if (items.isEmpty()) {
                Toast.makeText(ctx, "واژه‌ی دشوار یا مشکوکی در این صفحه پیدا نشد.", Toast.LENGTH_SHORT).show()
                return@postJson
            }
            DialogGuard.show(
                AlertDialog.Builder(ctx)
                    .setTitle("واژه‌های دشوار و مشکوک")
                    .setItems(items.toTypedArray()) { _, i -> onOpenPronunciation(words[i]) },
            )
        }
    }

    private fun showMisreadDialog() {
        core.getJson("/api/misread") { res ->
            if (destroyed.get() || res.locked) return@getJson
            val arr = res.json?.optJSONArray("words") ?: JSONArray()
            if (arr.length() == 0) {
                Toast.makeText(ctx, "فهرست بدخوانی خالی است.", Toast.LENGTH_SHORT).show()
                return@getJson
            }
            val items = Array(arr.length()) { i ->
                val o = arr.optJSONObject(i)
                "${o?.optString("word").orEmpty()} — ${o?.optString("text").orEmpty().take(50)}"
            }
            DialogGuard.show(
                AlertDialog.Builder(ctx)
                    .setTitle("فهرست کلمات بدخوانده‌شده")
                    .setItems(items) { _, i ->
                        val w = arr.optJSONObject(i)?.optString("word").orEmpty()
                        if (w.isNotEmpty()) onOpenPronunciation(w)
                    }
                    .setNeutralButton("کپی همه") { _, _ ->
                        Server.copySensitive(ctx, items.joinToString("\n"))
                        Toast.makeText(ctx, "فهرست کپی شد.", Toast.LENGTH_SHORT).show()
                    }
                    .setNegativeButton("بستن", null),
            )
        }
    }

    private fun currentVoiceLabel(): String {
        val id = settingsProvider().optString("voice", "seda14")
        val voices = voicesProvider()
        for (i in 0 until voices.length()) {
            val v = voices.optJSONObject(i) ?: continue
            if (v.optString("id") == id) return v.optString("name", id)
        }
        return if (id == "mine") "صدای من" else "صدا"
    }

    private fun currentSpeedLabel(): String = "${ToolsAndSettingsDialogs.formatSpeed(settingsProvider().optDouble("speed", 1.0))}×"

    private fun currentRepeatLabel(): String {
        val r = settingsProvider().optInt("repeatTimes", 1)
        return if (r <= 1) "تکرار ۱×" else "تکرار ${Theme.faDigits(r)}×"
    }

    fun destroy() {
        destroyed.set(true)
        ui.removeCallbacks(pollTask)
        paragraphs = emptyList()
        pageBoxes = null
        paraViews = emptyList()
        if (::paraContainer.isInitialized) paraContainer.removeAllViews()
        if (::zoomView.isInitialized) zoomView.clearBitmap()
        synchronized(pageBitmaps) {
            for (b in pageBitmaps.values) if (!b.isRecycled) b.recycle()
            pageBitmaps.clear()
        }
    }

    /** Hardware-accelerated pure-Android PDF page canvas with pinch zoom, pan, double-tap, and highlight boxes. */
    private class ZoomPageView(ctx: Context) : View(ctx) {
        private var bmp: Bitmap? = null
        private var boxes: JSONArray? = null
        private var pageW = 0f
        private var pageH = 0f
        private var scale = 1f
        private var tx = 0f
        private var ty = 0f
        private val mat = Matrix()
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        private val hlPaint = Paint().apply { color = 0x554FA3FF; style = Paint.Style.FILL }

        fun setHighlightColor(color: Int) {
            hlPaint.color = color
            invalidate()
        }

        private val scaleDetector = ScaleGestureDetector(ctx, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
            override fun onScale(detector: ScaleGestureDetector): Boolean {
                scale = (scale * detector.scaleFactor).coerceIn(1f, 5f)
                if (scale <= 1.01f) { tx = 0f; ty = 0f }
                invalidate()
                return true
            }
        })

        private val gestureDetector = GestureDetector(ctx, object : GestureDetector.SimpleOnGestureListener() {
            override fun onScroll(e1: MotionEvent?, e2: MotionEvent, dx: Float, dy: Float): Boolean {
                if (scale > 1.01f) {
                    tx -= dx
                    ty -= dy
                    invalidate()
                }
                return true
            }

            override fun onDoubleTap(e: MotionEvent): Boolean {
                scale = if (scale > 1.5f) 1f else 2.2f
                if (scale <= 1.01f) { tx = 0f; ty = 0f }
                invalidate()
                return true
            }
        })

        fun setPageBitmap(b: Bitmap) {
            bmp = b
            scale = 1f
            tx = 0f
            ty = 0f
            invalidate()
        }

        fun clearBitmap() {
            bmp = null
            boxes = null
            invalidate()
        }

        fun setHighlightBoxes(b: JSONArray?, w: Float, h: Float) {
            boxes = b
            pageW = w
            pageH = h
            invalidate()
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {
            scaleDetector.onTouchEvent(event)
            gestureDetector.onTouchEvent(event)
            return true
        }

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            val b = bmp ?: return
            if (b.isRecycled || width <= 0 || height <= 0) return
            val fit = min(width.toFloat() / b.width, height.toFloat() / b.height)
            val eff = fit * scale
            val drawW = b.width * eff
            val drawH = b.height * eff
            val maxTx = max(0f, (drawW - width) / 2f)
            val maxTy = max(0f, (drawH - height) / 2f)
            tx = tx.coerceIn(-maxTx, maxTx)
            ty = ty.coerceIn(-maxTy, maxTy)
            val left = (width - drawW) / 2f + tx
            val top = (height - drawH) / 2f + ty
            mat.reset()
            mat.postScale(eff, eff)
            mat.postTranslate(left, top)
            canvas.drawBitmap(b, mat, paint)

            val arr = boxes
            if (arr != null && pageW > 0f && pageH > 0f) {
                val sx = drawW / pageW
                val sy = drawH / pageH
                for (i in 0 until arr.length()) {
                    val r = arr.optJSONArray(i) ?: continue
                    if (r.length() < 4) continue
                    val rx0 = left + r.optDouble(0).toFloat() * sx
                    val ry0 = top + r.optDouble(1).toFloat() * sy
                    val rx1 = left + r.optDouble(2).toFloat() * sx
                    val ry1 = top + r.optDouble(3).toFloat() * sy
                    canvas.drawRect(RectF(rx0, ry0, rx1, ry1), hlPaint)
                }
            }
        }
    }
}
