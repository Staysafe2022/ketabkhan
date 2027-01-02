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
import android.view.GestureDetector
import android.view.Gravity
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.PopupMenu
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
    val title: String,
    val pages: Int,
    val pdfId: Int,
    val canTranslate: Boolean,
    initialPage: Int,
    private val settingsProvider: () -> JSONObject,
    private val voicesProvider: () -> JSONArray,
    private val canListen: Boolean,
    private val lockEnabled: Boolean,
    private val onBackHome: () -> Unit,
    private val onUpdateSettings: (JSONObject) -> Unit,
    private val onOpenVoicePicker: () -> Unit,
    private val onOpenPronunciation: (word: String) -> Unit,
    private val onAddToPlaylist: (key: String, name: String) -> Unit,
    private val onOpenNextPlaylistBook: (key: String, name: String) -> Unit,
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
    private var autoOpenedNextKey = ""

    // 3-page LRU cache for rendered PDF bitmaps (API 26+ NativeAllocationRegistry reclaims pixel buffers safely without HWUI recycle races)
    private val pageBitmaps = object : LinkedHashMap<Int, Bitmap>(4, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Int, Bitmap>?): Boolean = size > 3
    }

    private lateinit var pageTitleBtn: TextView
    private lateinit var viewModeBtn: TextView
    private lateinit var textScroll: ScrollView
    private lateinit var paraContainer: LinearLayout
    private lateinit var zoomView: ZoomPageView
    private lateinit var statusBox: LinearLayout
    private lateinit var statusText: TextView
    private lateinit var statusBar: ProgressBar
    private lateinit var playPauseBtn: TextView
    private lateinit var voiceBtn: TextView
    private lateinit var speedBtn: TextView
    private lateinit var sleepBtn: TextView
    private lateinit var repeatBtn: TextView
    private lateinit var pageNavLbl: TextView

    private val pollTask = object : Runnable {
        override fun run() {
            if (destroyed.get()) return
            updatePlaybackUi()
            ui.postDelayed(this, 220L)
        }
    }

    fun buildView(): View {
        val root = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(theme.bg)
        }

        // Top toolbar
        val top = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(theme.surface)
            setPadding(theme.dp(10), theme.dp(8), theme.dp(10), theme.dp(8))
        }
        val backBtn = theme.button(ctx, "بازگشت") { onBackHome() }
        val titleCol = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(8), 0, theme.dp(8), 0)
            setOnClickListener { showJumpPageDialog() }
        }
        titleCol.addView(theme.label(ctx, title, 15f, boldText = true).apply { maxLines = 1 })
        pageTitleBtn = theme.label(ctx, "صفحه‌ی ${Theme.faDigits(currentPage)} از ${Theme.faDigits(pages)}", 12f, muted = true)
        titleCol.addView(pageTitleBtn)

        viewModeBtn = theme.button(ctx, "صفحه اصلی") { toggleViewMode() }.apply {
            visibility = if (pdfId > 0) View.VISIBLE else View.GONE
        }
        val exportBtn = theme.button(ctx, "خروجی") {
            ToolsAndSettingsDialogs.showExportDialog(ctx, theme, core, docId, pages, currentPage, canTranslate, settingsProvider()) {}
        }
        val moreBtn = theme.button(ctx, "⋮") {}
        moreBtn.setOnClickListener { showMoreMenu(it) }

        top.addView(backBtn)
        top.addView(titleCol, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        top.addView(viewModeBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(4) })
        top.addView(exportBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(4) })
        top.addView(moreBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(4) })
        root.addView(top)
        root.addView(View(ctx).apply {
            setBackgroundColor(theme.border)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(1))
        })

        // Middle content host (Text ScrollView + Original Page ZoomPageView)
        val contentHost = FrameLayout(ctx).apply {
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
        val prevPageBtn = theme.button(ctx, "صفحه قبل") { goToPage(currentPage - 1) }
        pageNavLbl = theme.label(ctx, "${Theme.faDigits(currentPage)} / ${Theme.faDigits(pages)}", 14f, boldText = true).apply {
            gravity = Gravity.CENTER
            setOnClickListener { showJumpPageDialog() }
        }
        val nextPageBtn = theme.button(ctx, "صفحه بعد") { goToPage(currentPage + 1) }
        nav.addView(prevPageBtn)
        nav.addView(pageNavLbl, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        nav.addView(nextPageBtn)
        root.addView(View(ctx).apply {
            setBackgroundColor(theme.border)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, theme.dp(1))
        })
        root.addView(nav)

        // Bottom playback dock
        val dock = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(theme.surfaceAlt)
            setPadding(theme.dp(10), theme.dp(8), theme.dp(10), theme.dp(10))
        }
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
        val prevSentBtn = theme.button(ctx, "⏮") { ReadService.skip(-1, "sentence") }
        playPauseBtn = theme.button(ctx, "▶ خواندن", primary = true) { togglePlayPause() }
        val nextSentBtn = theme.button(ctx, "⏭") { ReadService.skip(1, "sentence") }
        val stopBtn = theme.button(ctx, "⏹", dangerBtn = true) { ReadService.stop() }
        playRow.addView(prevSentBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = theme.dp(4) })
        playRow.addView(playPauseBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        playRow.addView(nextSentBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = theme.dp(4) })
        playRow.addView(stopBtn)
        dock.addView(playRow)

        val pills = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        voiceBtn = theme.button(ctx, currentVoiceLabel()) { onOpenVoicePicker() }
        speedBtn = theme.button(ctx, currentSpeedLabel()) { cycleSpeed() }
        sleepBtn = theme.button(ctx, "خواب") { showSleepDialog() }
        repeatBtn = theme.button(ctx, currentRepeatLabel()) { cycleRepeat() }
        pills.addView(voiceBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        pills.addView(speedBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        pills.addView(sleepBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        pills.addView(repeatBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        dock.addView(pills, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })

        root.addView(dock)

        loadPage(currentPage)
        ui.post(pollTask)
        return root
    }

    fun refreshControlLabels() {
        voiceBtn.text = currentVoiceLabel()
        speedBtn.text = currentSpeedLabel()
        repeatBtn.text = currentRepeatLabel()
        renderParagraphViews()
    }

    fun startReadingNow(fromPara: Int = 0, fromStart: Int = 0) {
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
            .put("speed", s.optDouble("speed", 1.0).coerceIn(0.5, 2.0))
            .put("rev", s.optBoolean("reversed", false))
            .put("yeh", s.optBoolean("persianYeh", true))
            .put("tr", s.optBoolean("translate", false) && canTranslate)
            .put("cast", s.optBoolean("castVoices", false))
            .put("autoNext", s.optBoolean("autoNext", true))
            .put("announceEnd", s.optBoolean("announceEnd", true))
            .put("readAhead", readAhead)
            .put("eachPage", readAhead == "page")
            .put("sentencePause", s.optString("sentencePause", "normal"))
            .put("repeatTimes", s.optInt("repeatTimes", 1).coerceIn(1, 5))
            .put("repeatPause", s.optDouble("repeatPause", 2.0))
            .put("exact", false)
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
        currentPage = target
        saveRecentPlace()
        loadPage(target)
    }

    private fun saveRecentPlace() {
        if (bookKey.isEmpty()) return
        val s = settingsProvider()
        val recent = JSONObject(s.optJSONObject("recent")?.toString() ?: "{}")
        val entry = JSONObject()
            .put("n", title.take(120))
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

    private fun loadPage(n: Int) {
        val gen = pageGen.incrementAndGet()
        pageTitleBtn.text = "صفحه‌ی ${Theme.faDigits(n)} از ${Theme.faDigits(pages)}"
        pageNavLbl.text = "${Theme.faDigits(n)} / ${Theme.faDigits(pages)}"
        paraContainer.removeAllViews()
        paraContainer.addView(theme.label(ctx, "در حال بارگذاری صفحه‌ی ${Theme.faDigits(n)}…", 15f, muted = true))
        pageBoxes = null
        lastHighlightPara = -1

        val s = settingsProvider()
        val tr = s.optBoolean("translate", false) && canTranslate
        val q = "doc=${core.enc(docId)}&n=$n&rev=${s.optBoolean("reversed", false)}&yeh=${s.optBoolean("persianYeh", true)}&tr=$tr" +
            if (tr) "&partial=1" else ""
        core.getJson("/api/page", q) { res ->
            if (destroyed.get() || pageGen.get() != gen) return@getJson
            val j = res.json
            if (!res.ok || j == null) {
                paraContainer.removeAllViews()
                paraContainer.addView(theme.label(ctx, res.error ?: "صفحه باز نشد.", 15f).apply { setTextColor(theme.danger) })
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
            paragraphs = list
            pageBoxes = j.optJSONObject("boxes")
            renderParagraphViews()
            textScroll.scrollTo(0, 0)
            if (showOriginalPage && pdfId > 0) loadOriginalBitmap(n)
            if (tr && !j.optBoolean("done", true)) {
                ui.postDelayed({ if (!destroyed.get() && pageGen.get() == gen) loadPage(n) }, 600L)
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

    private fun renderParagraphViews() {
        paraContainer.removeAllViews()
        val views = ArrayList<TextView>(paragraphs.size)
        if (paragraphs.isEmpty()) {
            paraContainer.addView(theme.label(ctx, "(این صفحه متنی ندارد.)", 15f, muted = true))
            paraViews = emptyList()
            return
        }
        paragraphs.forEachIndexed { idx, txt ->
            val tv = TextView(ctx).apply {
                theme.rtl(this)
                text = txt
                typeface = theme.regular
                textSize = theme.fontSizeSp
                setTextColor(theme.ink)
                setLineSpacing(0f, theme.lineMult)
                textDirection = View.TEXT_DIRECTION_RTL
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
            clearHighlight()
            return
        }
        val playPage = st.optInt("page", currentPage)
        if (playPage in 1..pages && playPage != currentPage) {
            currentPage = playPage
            saveRecentPlace()
            loadPage(playPage)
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
        if (lastHighlightPara in paraViews.indices && lastHighlightPara != para) {
            paraViews[lastHighlightPara].text = paragraphs[lastHighlightPara]
        }
        val span = SpannableStringBuilder(txt)
        if (e > s) span.setSpan(BackgroundColorSpan(theme.highlightBg), s, e, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        if (wordEnd > wordStart) span.setSpan(BackgroundColorSpan(theme.highlightWordBg), wordStart, wordEnd, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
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
        val words = text.split(Regex("[\\s،؛.!؟«»()\\[\\]:\"']+")).map { it.trim() }.filter { it.length >= 2 }.distinct().take(60)
        if (words.isEmpty()) return
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("کدام کلمه؟")
                .setItems(words.toTypedArray()) { _, i -> onPicked(words[i]) },
        )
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
                    core.postJson("/api/edit", req, "doc=${core.enc(docId)}") { res ->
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
                    core.postJson("/api/edit", req, "doc=${core.enc(docId)}") { res ->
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
        if (bookKey.isEmpty()) return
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
                    core.getJson("/api/marks", "key=${core.enc(bookKey)}") { res ->
                        if (destroyed.get()) return@getJson
                        val arr = res.json?.optJSONArray("marks") ?: JSONArray()
                        arr.put(JSONObject().put("page", currentPage).put("p", paraIdx).put("text", snippet.take(140)).put("note", note).put("at", System.currentTimeMillis()))
                        core.postJson("/api/marks", JSONObject().put("marks", arr), "key=${core.enc(bookKey)}") {
                            Toast.makeText(ctx, "نشانک ذخیره شد.", Toast.LENGTH_SHORT).show()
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
                    inp.text.toString().trim().toIntOrNull()?.let { goToPage(it) }
                }
                .setNegativeButton("لغو", null),
        )
    }

    private fun showSleepDialog() {
        val items = arrayOf("خاموش", "۵ دقیقه", "۱۰ دقیقه", "۱۵ دقیقه", "۳۰ دقیقه", "۶۰ دقیقه", "تا پایان این صفحه")
        val secs = longArrayOf(0, 300, 600, 900, 1800, 3600, -1)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("تایمر خواب")
                .setItems(items) { _, i ->
                    val v = secs[i]
                    if (v < 0) ReadService.setSleep(0, min(pages, currentPage + 1))
                    else ReadService.setSleep(v, 0)
                },
        )
    }

    private fun cycleSpeed() {
        val stops = doubleArrayOf(0.75, 0.9, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0)
        val cur = settingsProvider().optDouble("speed", 1.0)
        val next = stops.firstOrNull { it > cur + 0.02 } ?: stops[0]
        core.postJson("/api/settings", JSONObject().put("speed", next)) { res ->
            if (res.ok && res.json != null) {
                onUpdateSettings(res.json)
                speedBtn.text = currentSpeedLabel()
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
            }
        }
    }

    private fun showMoreMenu(anchor: View) {
        val m = PopupMenu(ctx, anchor)
        m.menu.add(0, 1, 0, "فهرست مطالب و فصل‌ها")
        m.menu.add(0, 2, 1, "نشانک‌ها و یادداشت‌ها")
        m.menu.add(0, 3, 2, "جستجو در این صفحه")
        m.menu.add(0, 4, 3, "واژه‌های دشوار و مشکوک")
        m.menu.add(0, 5, 4, "فهرست بدخوانی‌ها")
        m.menu.add(0, 6, 5, "کپی متن صفحه")
        if (canTranslate) {
            val trOn = settingsProvider().optBoolean("translate", false)
            m.menu.add(0, 7, 6, if (trOn) "خاموش کردن ترجمه‌ی فارسی" else "ترجمه‌ی آفلاین به فارسی")
        }
        m.menu.add(0, 8, 7, "تغییر وضعیت متن معکوس (RTL)")
        m.menu.add(0, 9, 8, "افزودن به فهرست شنیدن")
        m.menu.add(0, 10, 9, "واگرد آخرین ویرایش")
        m.menu.add(0, 11, 10, "تنظیمات")
        if (lockEnabled) m.menu.add(0, 12, 11, "قفل کردن برنامه")
        m.setOnMenuItemClickListener { item ->
            when (item.itemId) {
                1 -> showChaptersDialog()
                2 -> showBookmarksDialog()
                3 -> showSearchDialog()
                4 -> showHardWordsDialog()
                5 -> showMisreadDialog()
                6 -> {
                    Server.copySensitive(ctx, paragraphs.joinToString("\n\n"))
                    Toast.makeText(ctx, "متن صفحه کپی شد (پاک‌سازی پس از ۹۰ ثانیه).", Toast.LENGTH_SHORT).show()
                }
                7 -> {
                    val next = !settingsProvider().optBoolean("translate", false)
                    core.postJson("/api/settings", JSONObject().put("translate", next)) { res ->
                        if (res.ok && res.json != null) {
                            onUpdateSettings(res.json)
                            loadPage(currentPage)
                        }
                    }
                }
                8 -> {
                    val next = !settingsProvider().optBoolean("reversed", false)
                    core.postJson("/api/settings", JSONObject().put("reversed", next)) { res ->
                        if (res.ok && res.json != null) {
                            onUpdateSettings(res.json)
                            loadPage(currentPage)
                        }
                    }
                }
                9 -> if (bookKey.isNotEmpty()) onAddToPlaylist(bookKey, title)
                10 -> core.postJson("/api/edit", JSONObject().put("kind", "undo").put("n", currentPage), "doc=${core.enc(docId)}") { res ->
                    if (res.ok) loadPage(currentPage) else Toast.makeText(ctx, res.error ?: "ویرایشی برای واگرد نیست.", Toast.LENGTH_SHORT).show()
                }
                11 -> onOpenSettings()
                12 -> onLockNow()
            }
            true
        }
        m.show()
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
        if (bookKey.isEmpty()) return
        core.getJson("/api/marks", "key=${core.enc(bookKey)}") { res ->
            if (destroyed.get() || res.locked) return@getJson
            val arr = res.json?.optJSONArray("marks") ?: JSONArray()
            if (arr.length() == 0) {
                Toast.makeText(ctx, "هنوز نشانک یا یادداشتی برای این کتاب ثبت نشده است.", Toast.LENGTH_SHORT).show()
                return@getJson
            }
            val labels = Array(arr.length()) { i ->
                val o = arr.optJSONObject(i)
                val pg = o?.optInt("page", 1) ?: 1
                val note = o?.optString("note").orEmpty()
                val quote = o?.optString("text").orEmpty()
                "ص ${Theme.faDigits(pg)}: ${note.ifEmpty { quote.take(60) }}"
            }
            DialogGuard.show(
                AlertDialog.Builder(ctx)
                    .setTitle("نشانک‌ها و یادداشت‌ها")
                    .setItems(labels) { _, i ->
                        val pg = arr.optJSONObject(i)?.optInt("page", 1) ?: 1
                        goToPage(pg)
                    }
                    .setNeutralButton("برون‌بری Markdown") { _, _ ->
                        val md = buildString {
                            append("# ").append(title).append("\n\n")
                            for (i in 0 until arr.length()) {
                                val o = arr.optJSONObject(i) ?: continue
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

    private fun showSearchDialog() {
        val box = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(16), theme.dp(10), theme.dp(16), theme.dp(8)) }
        val inp = theme.secureInput(ctx, "عبارت جستجو در این صفحه…")
        box.addView(inp)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("جستجو")
                .setView(box)
                .setPositiveButton("بیاب") { _, _ ->
                    val q = inp.text.toString().trim()
                    if (q.isEmpty()) return@setPositiveButton
                    val idx = paragraphs.indexOfFirst { it.contains(q, ignoreCase = true) }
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

    private fun showHardWordsDialog() {
        val req = JSONObject().put("paras", JSONArray(paragraphs)).put("translated", settingsProvider().optBoolean("translate", false) && canTranslate)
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
        zoomView.clearBitmap()
        synchronized(pageBitmaps) { pageBitmaps.clear() }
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
