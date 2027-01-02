package org.khana.reader.ui

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Switch
import android.widget.Toast
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONArray
import org.json.JSONObject
import org.khana.reader.AudioFileService
import org.khana.reader.MainActivity
import org.khana.reader.Opened
import org.khana.reader.Server

/**
 * Native Kotlin dialogs for:
 *  - Export (MP3 / WAV / Translated PDF / EPUB) + live job monitor
 *  - My Files Audio Library (wired directly to AudioFileService, with Loudness Leveling & Sleep Timer)
 *  - Listening Playlist («فهرست شنیدن»)
 *  - Chapters / PDF Outline, Bookmarks / Notes, Misread list, Hard/Doubtful words
 *  - Settings (Reading, Appearance/Low-Vision, Lexicon & Encrypted Backup, Security & GrapheneOS Privacy)
 */
internal object ToolsAndSettingsDialogs {
    private val ui = Handler(Looper.getMainLooper())
    @Volatile private var activeJobId: String? = null

    fun showExportDialog(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        docId: String,
        pages: Int,
        currentPage: Int,
        canTranslate: Boolean,
        settings: JSONObject,
        voices: JSONArray = JSONArray(),
        pdf: PdfSandbox? = null,
        pdfId: Int = 0,
        onJobStarted: (String) -> Unit,
    ) {
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val box = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(12))
        }

        val formats = ArrayList<Pair<String, String>>().apply {
            add("mp3" to "صوتی MP3")
            add("wav" to "صوتی WAV")
            add("epub" to "کتاب EPUB")
            if (canTranslate) add("pdf" to "PDF ترجمه‌ی فارسی")
        }
        var selectedFmt = "mp3"
        val fmtLabel = theme.label(ctx, "قالب خروجی: صوتی MP3", 15f, boldText = true)
        box.addView(fmtLabel)
        val fmtRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        lateinit var updateVisibility: () -> Unit
        for ((code, name) in formats) {
            val b = theme.button(ctx, code.uppercase()) {
                selectedFmt = code
                fmtLabel.text = "قالب خروجی: $name"
                updateVisibility()
            }
            fmtRow.addView(b, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(3) })
        }
        box.addView(fmtRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = theme.dp(6); bottomMargin = theme.dp(10)
        })

        val fromIn = theme.secureInput(ctx, "از صفحه (۱)").apply { setText(currentPage.toString()) }
        val toIn = theme.secureInput(ctx, "تا صفحه ($pages)").apply { setText(pages.toString()) }
        val rangeRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        rangeRow.addView(fromIn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(6) })
        rangeRow.addView(toIn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(6) })
        box.addView(theme.label(ctx, "بازه‌ی صفحات (کل کتاب: ${Theme.faDigits(pages)} صفحه)", 13f, muted = true))
        box.addView(rangeRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = theme.dp(4); bottomMargin = theme.dp(10)
        })

        var selectedBitrate = settings.optInt("bitrate", 64).let { if (it in listOf(48, 64, 96, 128)) it else 64 }
        val brLabel = theme.label(ctx, "کیفیت MP3: ${Theme.faDigits(selectedBitrate)} کیلوبیت", 13f, muted = true)
        val brRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        for (br in intArrayOf(48, 64, 96, 128)) {
            brRow.addView(theme.button(ctx, "${Theme.faDigits(br)}k") {
                selectedBitrate = br
                brLabel.text = "کیفیت MP3: ${Theme.faDigits(br)} کیلوبیت"
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(2) })
        }
        box.addView(brLabel)
        box.addView(brRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = theme.dp(4); bottomMargin = theme.dp(10)
        })

        val selectedMultiVoices = LinkedHashSet<String>().apply {
            val saved = settings.optJSONArray("exportVoices")
            if (saved != null && saved.length() >= 2) {
                for (i in 0 until saved.length()) saved.optString(i).takeIf { it.isNotEmpty() }?.let { add(it) }
            } else {
                add("seda14"); add("seda2"); add("seda5")
            }
        }
        val castSw = Switch(ctx).apply {
            theme.rtl(this)
            text = "شخصیت‌های داستان با صدای خودشان"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("castVoices", false)
        }
        val multiSw = Switch(ctx).apply {
            theme.rtl(this)
            text = "چند صدا به نوبت (چرخش صداها بین بندها)"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("exportMultiVoice", false) && !castSw.isChecked
        }
        val multiVoicesBox = LinearLayout(ctx).apply {
            theme.rtl(this); orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(8), theme.dp(4), theme.dp(8), theme.dp(6))
            visibility = if (multiSw.isChecked) View.VISIBLE else View.GONE
        }
        if (voices.length() > 0) {
            multiVoicesBox.addView(theme.label(ctx, "صداهای چرخشی (دست‌کم ۲ صدا):", 12f, muted = true))
            for (i in 0 until voices.length()) {
                val vo = voices.optJSONObject(i) ?: continue
                val vid = vo.optString("id")
                val vname = vo.optString("name", vid)
                if (vid.isEmpty()) continue
                val cb = CheckBox(ctx).apply {
                    theme.rtl(this)
                    text = vname
                    setTextColor(theme.ink); typeface = theme.regular
                    isChecked = vid in selectedMultiVoices
                    setOnCheckedChangeListener { _, on ->
                        if (on) selectedMultiVoices.add(vid) else selectedMultiVoices.remove(vid)
                    }
                }
                multiVoicesBox.addView(cb)
            }
        }
        castSw.setOnCheckedChangeListener { _, on ->
            if (on) { multiSw.isChecked = false; multiVoicesBox.visibility = View.GONE }
        }
        multiSw.setOnCheckedChangeListener { _, on ->
            if (on) castSw.isChecked = false
            multiVoicesBox.visibility = if (on && (selectedFmt == "mp3" || selectedFmt == "wav")) View.VISIBLE else View.GONE
        }
        val poetrySw = Switch(ctx).apply {
            theme.rtl(this)
            text = "آهنگ خوانش شعر (کمی آرام‌تر)"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("poetryMode", false)
        }
        val trSw = Switch(ctx).apply {
            theme.rtl(this)
            text = "ترجمه‌ی آفلاین به فارسی"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("translate", true) && canTranslate
            visibility = if (canTranslate) View.VISIBLE else View.GONE
        }
        updateVisibility = {
            val isAudio = selectedFmt == "mp3" || selectedFmt == "wav"
            brLabel.visibility = if (selectedFmt == "mp3") View.VISIBLE else View.GONE
            brRow.visibility = if (selectedFmt == "mp3") View.VISIBLE else View.GONE
            castSw.visibility = if (isAudio) View.VISIBLE else View.GONE
            multiSw.visibility = if (isAudio) View.VISIBLE else View.GONE
            multiVoicesBox.visibility = if (isAudio && multiSw.isChecked) View.VISIBLE else View.GONE
            poetrySw.visibility = if (isAudio) View.VISIBLE else View.GONE
            trSw.visibility = if (canTranslate && selectedFmt != "pdf") View.VISIBLE else View.GONE
        }
        box.addView(castSw)
        box.addView(multiSw)
        box.addView(multiVoicesBox)
        box.addView(poetrySw)
        box.addView(trSw)
        updateVisibility()
        scroll.addView(box)

        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("ساخت فایل خروجی")
                .setView(scroll)
                .setPositiveButton("شروع ساخت") { _, _ ->
                    val f = (parseIntDigits(fromIn.text.toString()) ?: 1).coerceIn(1, pages)
                    val t = (parseIntDigits(toIn.text.toString()) ?: pages).coerceIn(f, pages)
                    val req = JSONObject()
                        .put("doc", docId)
                        .put("first", f)
                        .put("last", t)
                        .put("voice", settings.optString("voice", "seda14"))
                        .put("speed", settings.optDouble("speed", 1.0))
                        .put("bitrate", selectedBitrate)
                        .put("cast", castSw.isChecked)
                        .put("poetry", poetrySw.isChecked)
                        .put("translate", trSw.isChecked)
                        .put("reversed", settings.optBoolean("reversed", false))
                        .put("persianYeh", settings.optBoolean("persianYeh", true))
                    if (multiSw.isChecked) {
                        val vs = JSONArray()
                        for (v in selectedMultiVoices) vs.put(v)
                        req.put("voices", if (vs.length() >= 2) vs else JSONArray().put("seda14").put("seda2").put("seda5"))
                    }
                    val ep = when (selectedFmt) {
                        "pdf" -> "/api/pdf"
                        "epub" -> "/api/epub"
                        else -> {
                            req.put("format", selectedFmt)
                            "/api/mp3"
                        }
                    }
                    core.runBg {
                        if (ep == "/api/mp3" && pdf != null && pdfId > 0) {
                            val outline = pdf.outline(pdfId)
                            if (outline.length() > 0) req.put("chapters", outline)
                        }
                        val res = core.postJsonSync(ep, req)
                        ui.post {
                            val id = res.json?.optString("id").orEmpty()
                            if (res.ok && id.isNotEmpty()) {
                                onJobStarted(id)
                                if (!Server.isLocked()) showJobMonitor(ctx, theme, core, id, pdf = pdf, pdfId = pdfId, docId = docId)
                            } else {
                                Toast.makeText(ctx, res.error ?: "شروع ساخت فایل ممکن نشد.", Toast.LENGTH_LONG).show()
                            }
                        }
                    }
                }
                .setNegativeButton("لغو", null),
        )
    }

    fun showJobMonitor(ctx: Context, theme: Theme, core: CoreClient, jobId: String, pdf: PdfSandbox? = null, pdfId: Int = 0, docId: String = "") {
        if (activeJobId == jobId) return
        activeJobId = jobId
        val box = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(18), theme.dp(14), theme.dp(18), theme.dp(10))
        }
        val statusLbl = theme.label(ctx, "در حال ساختن فایل…", 15f, boldText = true)
        val detailLbl = theme.label(ctx, "", 13f, muted = true).apply { setPadding(0, theme.dp(4), 0, theme.dp(10)) }
        val bar = ProgressBar(ctx, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 0
        }
        val saveBtn = theme.button(ctx, "ذخیره در گوشی…", primary = true) {
            core.postJson("/api/reveal", JSONObject(), "id=${core.enc(jobId)}") {}
        }.apply { visibility = View.GONE }
        box.addView(statusLbl)
        box.addView(detailLbl)
        box.addView(bar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(10) })
        box.addView(saveBtn)

        var uiOpen = true
        var jobActive = true
        val pumping = AtomicBoolean(false)
        val supplied = HashSet<Int>()
        if (pdf != null && pdfId > 0) MainActivity.drawPages(MainActivity.MAKING_A_FILE, true)
        fun stopDrawing() {
            jobActive = false
            if (activeJobId == jobId) activeJobId = null
            if (pdf != null && pdfId > 0) MainActivity.drawPages(MainActivity.MAKING_A_FILE, false)
        }
        val dlg = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("پیشرفت ساخت فایل")
                .setView(box)
                .setNegativeButton("بستن پنجره") { _, _ -> uiOpen = false }
                .setNeutralButton("توقف ساخت", null),
            onDismiss = { uiOpen = false },
        )
        dlg.getButton(AlertDialog.BUTTON_NEUTRAL)?.setOnClickListener { btn ->
            btn.isEnabled = false
            statusLbl.text = "در حال توقف و ذخیره‌ی بخش ساخته‌شده…"
            core.postJson("/api/cancel", JSONObject(), "id=${core.enc(jobId)}") {}
        }

        fun pumpScannedPage(targetDocId: String, pageNum: Int) {
            if (pdf == null || pdfId <= 0 || targetDocId.isEmpty() || pageNum <= 0) return
            if (pageNum in supplied || !pumping.compareAndSet(false, true)) return
            core.runBg {
                try {
                    // Explicitly pass tr=false so probing scanned pages never triggers synchronous translation.
                    val check = core.getJsonSync("/api/page", "doc=${core.enc(targetDocId)}&n=$pageNum&tr=false")
                    if (check.ok && check.json?.optBoolean("needsPicture") == true) {
                        val gray = pdf.gray(pdfId, pageNum, 200)
                        if (gray != null) {
                            val up = core.postBytesSync("/api/page_picture", gray, "doc=${core.enc(targetDocId)}&n=$pageNum", wipeInput = true)
                            if (up.ok) synchronized(supplied) { supplied.add(pageNum) }
                        }
                    } else if (check.ok) {
                        synchronized(supplied) { supplied.add(pageNum) }
                    }
                } finally {
                    pumping.set(false)
                }
            }
        }

        fun poll() {
            val dead = (ctx as? Activity)?.isDestroyed == true
            if (!jobActive || dead || Server.isLocked()) {
                stopDrawing()
                return
            }
            core.getJson("/api/job", "id=${core.enc(jobId)}") { res ->
                val deadNow = (ctx as? Activity)?.isDestroyed == true
                if (!jobActive || deadNow || Server.isLocked()) {
                    stopDrawing()
                    return@getJson
                }
                val j = res.json
                if (!res.ok || j == null) {
                    stopDrawing()
                    if (uiOpen && dlg.isShowing) {
                        statusLbl.text = res.error ?: "وضعیت ساخت فایل در دسترس نیست."
                    }
                    return@getJson
                }
                val st = j.optString("status")
                val pct = (j.optDouble("progress", 0.0) * 100.0).toInt().coerceIn(0, 100)
                if (uiOpen && dlg.isShowing) {
                    bar.progress = pct
                    val fname = j.optString("filename")
                    detailLbl.text = if (fname.isNotEmpty()) "$fname — ${Theme.faDigits(pct)}٪" else "${Theme.faDigits(pct)}٪"
                }
                when (st) {
                    "done" -> {
                        stopDrawing()
                        if (uiOpen && dlg.isShowing) {
                            bar.progress = 100
                            statusLbl.text = "فایل آماده شد."
                            saveBtn.visibility = View.VISIBLE
                        }
                        return@getJson
                    }
                    "error" -> {
                        stopDrawing()
                        if (uiOpen && dlg.isShowing) {
                            statusLbl.text = j.optString("error").ifEmpty { "ساخت فایل با خطا متوقف شد." }
                        }
                        return@getJson
                    }
                    "cancelled" -> {
                        stopDrawing()
                        if (uiOpen && dlg.isShowing) {
                            statusLbl.text = "ساخت فایل متوقف شد."
                            if (j.optString("saved").isNotEmpty()) saveBtn.visibility = View.VISIBLE
                        }
                        return@getJson
                    }
                    "running" -> {
                        val curPg = j.optInt("currentPage", 0)
                        val jobDoc = j.optString("docId").ifEmpty { docId }
                        if (curPg > 0) pumpScannedPage(jobDoc, curPg)
                    }
                    else -> {
                        stopDrawing()
                        return@getJson
                    }
                }
                // Keep pumping scanned pages in background even if the monitor dialog was dismissed.
                if (uiOpen || (pdf != null && pdfId > 0)) {
                    ui.postDelayed({ poll() }, 1000L)
                } else {
                    stopDrawing()
                }
            }
        }
        poll()
    }

    fun showMyFilesDialog(ctx: Context, theme: Theme, core: CoreClient) {
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(14), theme.dp(10), theme.dp(14), theme.dp(14))
        }
        val playerCard = theme.card(ctx).apply { visibility = View.GONE }
        val nowTitle = theme.label(ctx, "", 14f, boldText = true)
        val timeLbl = theme.label(ctx, "", 12f, muted = true)
        val seek = SeekBar(ctx)
        val ctrlRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        val ctrlRow2 = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        val back15Btn = theme.button(ctx, "-۱۵ث") { AudioFileService.skipBy(-15_000) }
        val fwd15Btn = theme.button(ctx, "+۱۵ث") { AudioFileService.skipBy(15_000) }
        val pauseBtn = theme.button(ctx, "مکث", primary = true) {
            try {
                val st = JSONObject(AudioFileService.status())
                AudioFileService.pause(!st.optBoolean("paused"))
            } catch (_: Exception) { }
        }
        val stopBtn = theme.button(ctx, "توقف", dangerBtn = true) { AudioFileService.stop() }
        var curSpeed = try { JSONObject(AudioFileService.status()).optDouble("speed", 1.0).toFloat() } catch (_: Exception) { 1.0f }
        var trackingSeek = false
        val speedStops = floatArrayOf(0.75f, 1.0f, 1.25f, 1.5f, 1.75f, 2.0f)
        val speedBtn = theme.button(ctx, "${formatSpeed(curSpeed.toDouble())}×") {
            curSpeed = speedStops.firstOrNull { it > curSpeed + 0.03f } ?: speedStops[0]
            AudioFileService.speed(curSpeed)
        }
        val sleepAudioBtn = theme.button(ctx, "خواب") {
            val labels = listOf("خاموش", "۱۰ دقیقه", "۱۵ دقیقه", "۳۰ دقیقه", "۶۰ دقیقه")
            val secs = longArrayOf(0, 600, 900, 1800, 3600)
            theme.showThemedList(ctx, "تایمر خواب فایل صوتی", labels) { i ->
                AudioFileService.setSleep(secs[i])
                Toast.makeText(ctx, if (secs[i] == 0L) "تایمر خواب خاموش شد." else "تایمر خواب: ${labels[i]}", Toast.LENGTH_SHORT).show()
            }
        }
        val loudSw = Switch(ctx).apply {
            theme.rtl(this)
            text = "تقویت و یکنواخت‌سازی بلندی صدا"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = AudioFileService.isLoudness()
            setOnCheckedChangeListener { _, on -> AudioFileService.setLoudness(on) }
        }
        ctrlRow.addView(back15Btn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        ctrlRow.addView(pauseBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1.3f).apply { marginEnd = theme.dp(3) })
        ctrlRow.addView(fwd15Btn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        ctrlRow2.addView(speedBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        ctrlRow2.addView(sleepAudioBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(3) })
        ctrlRow2.addView(stopBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        seek.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(s: SeekBar?, p: Int, fromUser: Boolean) {
                if (fromUser && trackingSeek) {
                    timeLbl.text = "${formatTime(p / 1000)} / ${formatTime((s?.max ?: 0) / 1000)}"
                }
            }
            override fun onStartTrackingTouch(s: SeekBar?) { trackingSeek = true }
            override fun onStopTrackingTouch(s: SeekBar?) {
                trackingSeek = false
                s?.let { AudioFileService.seek(it.progress) }
            }
        })
        playerCard.addView(nowTitle)
        playerCard.addView(timeLbl)
        playerCard.addView(seek)
        playerCard.addView(ctrlRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(4) })
        playerCard.addView(ctrlRow2, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(4) })
        playerCard.addView(loudSw)
        col.addView(playerCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(10) })

        val listBox = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL }
        col.addView(listBox)
        scroll.addView(col)

        var open = true
        fun refreshList() {
            listBox.removeAllViews()
            listBox.addView(theme.label(ctx, "در حال بارگذاری…", 14f, muted = true))
            core.getJson("/api/library") { res ->
                listBox.removeAllViews()
                val files = res.json?.optJSONArray("files") ?: JSONArray()
                if (files.length() == 0) {
                    listBox.addView(theme.label(ctx, "هنوز فایل صوتی ساخته نشده است.", 14f, muted = true))
                    return@getJson
                }
                for (i in 0 until files.length()) {
                    val f = files.optJSONObject(i) ?: continue
                    val name = f.optString("name")
                    val mb = String.format(Locale.ROOT, "%.1f MB", f.optLong("bytes") / (1024.0 * 1024.0))
                    val sec = f.optInt("seconds", 0)
                    val card = theme.card(ctx)
                    card.addView(theme.label(ctx, name, 14f, boldText = true))
                    card.addView(theme.label(ctx, "$mb · ${formatTime(sec)}", 12f, muted = true).apply { setPadding(0, theme.dp(2), 0, theme.dp(6)) })
                    val row = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
                    row.addView(theme.button(ctx, "پخش", primary = true) {
                        AudioFileService.start(ctx, name, curSpeed)
                    }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
                    row.addView(theme.button(ctx, "ذخیره") {
                        core.postJson("/api/library_export", JSONObject(), "name=${core.enc(name)}") {}
                    }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
                    row.addView(theme.button(ctx, "حذف", dangerBtn = true) {
                        AudioFileService.stopIfPlaying(name)
                        core.postJson("/api/library_delete", JSONObject(), "name=${core.enc(name)}") { refreshList() }
                    }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
                    card.addView(row)
                    listBox.addView(card, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
                }
            }
        }

        val dlg = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("فایل‌های من")
                .setView(scroll)
                .setNegativeButton("بستن") { _, _ -> open = false },
            onDismiss = { open = false },
        )

        fun pollPlayer() {
            if (!open || !dlg.isShowing) return
            try {
                val st = JSONObject(AudioFileService.status())
                if (st.optBoolean("active")) {
                    playerCard.visibility = View.VISIBLE
                    nowTitle.text = st.optString("name")
                    val pos = st.optInt("positionMs", 0)
                    val dur = st.optInt("durationMs", 0).coerceAtLeast(1)
                    if (!trackingSeek) {
                        seek.max = dur
                        seek.progress = pos.coerceIn(0, dur)
                        val remSec = (((dur - pos).coerceAtLeast(0)) / (1000.0 * curSpeed.coerceAtLeast(0.5f))).toInt()
                        val sleepMs = st.optLong("sleepLeftMs", 0L)
                        val sleepTag = if (sleepMs > 0L) " · خواب ${formatTime((sleepMs / 1000L).toInt())}" else ""
                        timeLbl.text = "${formatTime(pos / 1000)} / ${formatTime(dur / 1000)} · باقی‌مانده ${formatTime(remSec)}$sleepTag"
                    }
                    pauseBtn.text = if (st.optBoolean("paused")) "ادامه" else "مکث"
                    curSpeed = st.optDouble("speed", curSpeed.toDouble()).toFloat()
                    speedBtn.text = "${formatSpeed(curSpeed.toDouble())}×"
                } else {
                    playerCard.visibility = View.GONE
                }
            } catch (_: Exception) { }
            ui.postDelayed({ pollPlayer() }, 500L)
        }
        refreshList()
        pollPlayer()
    }

    fun showPlaylistDialog(
        ctx: Context,
        theme: Theme,
        playlist: JSONArray,
        onPlayItem: (key: String, name: String) -> Unit,
        onSavePlaylist: (JSONArray) -> Unit,
    ) {
        val items = ArrayList<JSONObject>()
        for (i in 0 until playlist.length()) playlist.optJSONObject(i)?.let { items.add(JSONObject(it.toString())) }
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(14), theme.dp(10), theme.dp(14), theme.dp(12))
        }
        var dlg: AlertDialog? = null
        fun rebuild() {
            col.removeAllViews()
            if (items.isEmpty()) {
                col.addView(theme.label(ctx, "فهرست شنیدن خالی است. از طاقچه یا منوی کتاب، کتاب اضافه کنید.", 14f, muted = true))
                return
            }
            items.forEachIndexed { idx, it ->
                val k = it.optString("k")
                val n = it.optString("n", k)
                val card = theme.card(ctx)
                val displayName = n.substringBeforeLast('.').ifEmpty { n }
                card.addView(theme.label(ctx, "${Theme.faDigits(idx + 1)}. $displayName", 14f, boldText = true))
                val row = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
                row.addView(theme.button(ctx, "پخش", primary = true) {
                    dlg?.dismiss()
                    onPlayItem(k, n)
                }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
                if (idx > 0) {
                    row.addView(theme.button(ctx, "↑") {
                        val tmp = items[idx - 1]; items[idx - 1] = items[idx]; items[idx] = tmp
                        onSavePlaylist(JSONArray(items)); rebuild()
                    }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = theme.dp(4) })
                }
                if (idx + 1 < items.size) {
                    row.addView(theme.button(ctx, "↓") {
                        val tmp = items[idx + 1]; items[idx + 1] = items[idx]; items[idx] = tmp
                        onSavePlaylist(JSONArray(items)); rebuild()
                    }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = theme.dp(4) })
                }
                row.addView(theme.button(ctx, "حذف", dangerBtn = true) {
                    items.removeAt(idx)
                    onSavePlaylist(JSONArray(items)); rebuild()
                })
                card.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })
                col.addView(card, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
            }
        }
        rebuild()
        scroll.addView(col)
        dlg = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("فهرست شنیدن")
                .setView(scroll)
                .setNeutralButton("پاک کردن همه") { _, _ ->
                    items.clear()
                    onSavePlaylist(JSONArray())
                }
                .setNegativeButton("بستن", null),
        )
    }

    fun showSettingsDialog(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        settings: JSONObject,
        lockStatus: JSONObject,
        version: String,
        onSettingsUpdated: (JSONObject) -> Unit,
        onLockChanged: () -> Unit,
        onImportBackupPick: () -> Unit,
        onImportLexiconPick: () -> Unit,
        onEditLexiconWord: (String) -> Unit,
        onOpenVoices: () -> Unit = {},
        onOpenGuide: () -> Unit = {},
        onOpenAbout: () -> Unit = {},
        voices: JSONArray = JSONArray(),
        onLockNow: () -> Unit,
        onForgotten: () -> Unit,
    ) {
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(16))
        }
        var dlg: AlertDialog? = null

        fun patch(vararg pairs: Pair<String, Any>) {
            val req = JSONObject()
            for ((k, v) in pairs) req.put(k, v)
            core.postJson("/api/settings", req) { res ->
                if (res.ok && res.json != null) onSettingsUpdated(res.json)
            }
        }

        // --- Appearance & Accessibility ---
        col.addView(theme.label(ctx, "ظاهر، قلم و دید", 16f, boldText = true))
        val curTheme = settings.optString("theme", "auto").lowercase(Locale.ROOT)
        val themeRow1 = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        val themeRow2 = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        val themes = listOf(
            "auto" to "خودکار", "light" to "روشن", "sepia" to "سپیا",
            "dark" to "تیره", "night" to "شب گرم", "black" to "سیاه", "blackyellow" to "کنتراست"
        )
        themes.forEachIndexed { idx, (id, label) ->
            val target = if (idx < 3) themeRow1 else themeRow2
            val isActive = curTheme == id || (id == "blackyellow" && curTheme == "hc")
            target.addView(theme.button(ctx, label, primary = isActive) {
                patch("theme" to id)
                dlg?.dismiss()
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(2); marginEnd = theme.dp(2) })
        }
        col.addView(themeRow1, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = theme.dp(6); bottomMargin = theme.dp(4)
        })
        col.addView(themeRow2, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(8)
        })

        // Font family picker (Vazirmatn variable weights + Noto Naskh Arabic + system)
        val curFont = settings.optString("font", "vazir").lowercase(Locale.ROOT)
        col.addView(theme.label(ctx, "قلم متن", 13f, muted = true))
        val fontRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        val fonts = listOf("vazir" to "وزیر", "vazirbold" to "ضخیم", "naskh" to "نسخ", "vazirlight" to "ظریف", "system" to "سیستم")
        for ((fid, flbl) in fonts) {
            fontRow.addView(theme.button(ctx, flbl, primary = curFont == fid) {
                patch("font" to fid)
                dlg?.dismiss()
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(2); marginEnd = theme.dp(2) })
        }
        col.addView(fontRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = theme.dp(4); bottomMargin = theme.dp(8)
        })

        val lowVis = Switch(ctx).apply {
            theme.rtl(this); text = "حالت کم‌بینایی (نوشته و دکمه‌های درشت‌تر)"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("lowVision", false)
            setOnCheckedChangeListener { _, v -> patch("lowVision" to v) }
        }
        val boldTextSw = Switch(ctx).apply {
            theme.rtl(this); text = "نوشته‌ی ضخیم‌تر (کمک به خوانایی و تمرکز)"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("boldText", false)
            setOnCheckedChangeListener { _, v -> patch("boldText" to v) }
        }
        col.addView(lowVis)
        col.addView(boldTextSw)

        val fontLbl = theme.label(ctx, "اندازه‌ی خط: ${Theme.faDigits(settings.optInt("fontSize", 19))}", 13f, muted = true)
        val fontSeek = SeekBar(ctx).apply {
            max = 26
            progress = (settings.optInt("fontSize", 19) - 14).coerceIn(0, 26)
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(s: SeekBar?, p: Int, u: Boolean) {
                    fontLbl.text = "اندازه‌ی خط: ${Theme.faDigits(p + 14)}"
                }
                override fun onStartTrackingTouch(s: SeekBar?) {}
                override fun onStopTrackingTouch(s: SeekBar?) {
                    patch("fontSize" to ((s?.progress ?: 5) + 14))
                }
            })
        }
        col.addView(fontLbl)
        col.addView(fontSeek)

        val curLh = settings.optDouble("lineHeight", 1.7).coerceIn(1.4, 2.8)
        val lhLbl = theme.label(ctx, "فاصله‌ی خطوط: ${formatSpeed(curLh)}×", 13f, muted = true)
        val lhSeek = SeekBar(ctx).apply {
            max = 14
            progress = ((curLh - 1.4) * 10.0).toInt().coerceIn(0, 14)
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(s: SeekBar?, p: Int, u: Boolean) {
                    lhLbl.text = "فاصله‌ی خطوط: ${formatSpeed(1.4 + p * 0.1)}×"
                }
                override fun onStartTrackingTouch(s: SeekBar?) {}
                override fun onStopTrackingTouch(s: SeekBar?) {
                    val v = 1.4 + (s?.progress ?: 3) * 0.1
                    patch("lineHeight" to (Math.round(v * 10.0) / 10.0))
                }
            })
        }
        col.addView(lhLbl)
        col.addView(lhSeek)

        // --- Reading & Voices ---
        col.addView(theme.divider(ctx))
        col.addView(theme.label(ctx, "خواندن، صداها و ترجمه", 16f, boldText = true))
        if (voices.length() > 0) {
            col.addView(theme.button(ctx, "انتخاب صدا و ساخت «صدای من»") {
                dlg?.dismiss()
                onOpenVoices()
            }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6); bottomMargin = theme.dp(6) })
        }
        val autoNext = Switch(ctx).apply {
            theme.rtl(this); text = "ادامه‌ی خودکار به صفحه‌ی بعد"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("autoNext", true)
            setOnCheckedChangeListener { _, v -> patch("autoNext" to v) }
        }
        val announceEnd = Switch(ctx).apply {
            theme.rtl(this); text = "گفتن «پایان متن» در آخر کتاب"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("announceEnd", true)
            setOnCheckedChangeListener { _, v -> patch("announceEnd" to v) }
        }
        val castSw = Switch(ctx).apply {
            theme.rtl(this); text = "شخصیت‌های داستان با صدای خودشان"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("castVoices", false)
            setOnCheckedChangeListener { _, v -> patch("castVoices" to v) }
        }
        val naturalSw = Switch(ctx).apply {
            theme.rtl(this); text = "لحن و آهنگ طبیعی گفتار"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("naturalTone", true)
            setOnCheckedChangeListener { _, v -> patch("naturalTone" to v) }
        }
        val poetryLiveSw = Switch(ctx).apply {
            theme.rtl(this); text = "آهنگ خوانش شعر (کمی آرام‌تر)"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("poetryMode", false)
            setOnCheckedChangeListener { _, v -> patch("poetryMode" to v) }
        }
        val skipNoiseSw = Switch(ctx).apply {
            theme.rtl(this); text = "رد کردن نشانی‌های وب و ارجاعات"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("skipNoise", true)
            setOnCheckedChangeListener { _, v -> patch("skipNoise" to v) }
        }
        val persianYehSw = Switch(ctx).apply {
            theme.rtl(this); text = "یکسان‌سازی «ی» و «ک» فارسی"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("persianYeh", true)
            setOnCheckedChangeListener { _, v -> patch("persianYeh" to v) }
        }
        val accurateTrSw = Switch(ctx).apply {
            theme.rtl(this); text = "ترجمه‌ی دقیق‌تر (کمی آهسته‌تر روی گوشی)"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optString("trQuality", "fast") == "accurate"
            setOnCheckedChangeListener { _, v -> patch("trQuality" to if (v) "accurate" else "fast") }
        }
        val recentCopiesSw = Switch(ctx).apply {
            theme.rtl(this); text = "نگه داشتن نسخه‌ی کتاب‌های اخیر در برنامه"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("recentCopies", false)
            setOnCheckedChangeListener { _, v ->
                patch("recentCopies" to v)
                if (!v) core.postJson("/api/recent_keep", JSONObject().put("keep", JSONArray())) {}
            }
        }
        val shakeSw = Switch(ctx).apply {
            theme.rtl(this); text = "تکان دادن گوشی برای تمدید تایمر خواب"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("shakeSleep", false)
            setOnCheckedChangeListener { _, v -> patch("shakeSleep" to v) }
        }
        col.addView(autoNext)
        col.addView(announceEnd)
        col.addView(castSw)
        col.addView(naturalSw)
        col.addView(poetryLiveSw)
        col.addView(skipNoiseSw)
        col.addView(persianYehSw)
        col.addView(accurateTrSw)
        col.addView(recentCopiesSw)
        col.addView(shakeSw)

        val aheadLbl = theme.label(ctx, "آماده‌سازی صدا: ${readAheadLabel(settings.optString("readAhead", "now"))}", 13f, muted = true)
        val aheadRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        for ((k, lbl) in listOf("now" to "سریع", "pages" to "روان", "page" to "صفحه‌ای", "all" to "کل کتاب")) {
            aheadRow.addView(theme.button(ctx, lbl) {
                aheadLbl.text = "آماده‌سازی صدا: $lbl"
                patch("readAhead" to k)
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(2) })
        }
        col.addView(aheadLbl)
        col.addView(aheadRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })

        val pauseLbl = theme.label(ctx, "مکث بین جمله‌ها", 13f, muted = true)
        val pauseRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        for ((k, lbl) in listOf("none" to "بی‌مکث", "short" to "کوتاه", "normal" to "عادی", "long" to "بلند", "xlong" to "خیلی بلند")) {
            pauseRow.addView(theme.button(ctx, lbl) {
                patch("sentencePause" to k)
                Toast.makeText(ctx, "مکث جمله‌ها: $lbl", Toast.LENGTH_SHORT).show()
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(2) })
        }
        col.addView(pauseLbl)
        col.addView(pauseRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })

        val repPauseLbl = theme.label(ctx, "مکث بعد از تکرار جمله (برای تمرین زبان)", 13f, muted = true)
        val repPauseRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        for ((v, lbl) in listOf(0.0 to "۰ث", 2.0 to "۲ث", 4.0 to "۴ث", -1.0 to "هم‌اندازه")) {
            repPauseRow.addView(theme.button(ctx, lbl) {
                patch("repeatPause" to v)
                Toast.makeText(ctx, "مکث تکرار جمله: $lbl", Toast.LENGTH_SHORT).show()
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(2) })
        }
        col.addView(repPauseLbl)
        col.addView(repPauseRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })

        // --- Lexicon & Encrypted Backup ---
        col.addView(theme.divider(ctx))
        col.addView(theme.label(ctx, "واژه‌نامه‌ی تلفظ و پشتیبان رمزنگاری‌شده", 16f, boldText = true))
        val lexCount = settings.optJSONObject("lexicon")?.length() ?: 0
        col.addView(theme.label(ctx, "تعداد اصلاحات تلفظ شما: ${Theme.faDigits(lexCount)}", 13f, muted = true))
        val lexRow1 = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        lexRow1.addView(theme.button(ctx, "مدیریت واژه‌ها") {
            showLexiconManagerDialog(ctx, theme, core, settings, onSettingsUpdated) { w ->
                dlg?.dismiss()
                onEditLexiconWord(w)
            }
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        lexRow1.addView(theme.button(ctx, "درون‌ریزی") {
            dlg?.dismiss()
            onImportLexiconPick()
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        lexRow1.addView(theme.button(ctx, "برون‌بری") {
            core.postJson("/api/lexicon_export", JSONObject()) {}
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        col.addView(lexRow1, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })

        val lexRow2 = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        lexRow2.addView(theme.button(ctx, "پشتیبان رمزنگاری") {
            showBackupExportDialog(ctx, theme, core)
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        lexRow2.addView(theme.button(ctx, "بازیابی پشتیبان") {
            dlg?.dismiss()
            onImportBackupPick()
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        col.addView(lexRow2, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })

        // --- Security & Privacy (GrapheneOS Hardening) ---
        col.addView(theme.divider(ctx))
        col.addView(theme.label(ctx, "امنیت و حریم خصوصی", 16f, boldText = true))
        val lockOn = lockStatus.optBoolean("enabled", false)
        val lockRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        lockRow.addView(theme.button(ctx, if (lockOn) "تغییر رمز قفل" else "فعال کردن قفل", primary = !lockOn) {
            LockScreen.showSetPasswordDialog(ctx, theme, core, lockOn) { msg ->
                Toast.makeText(ctx, msg, Toast.LENGTH_LONG).show()
                onLockChanged()
                dlg?.dismiss()
            }
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        if (lockOn) {
            lockRow.addView(theme.button(ctx, "قفل کن") {
                dlg?.dismiss()
                onLockNow()
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
            lockRow.addView(theme.button(ctx, "خاموش کردن", dangerBtn = true) {
                LockScreen.showDisableDialog(ctx, theme, core) { msg ->
                    Toast.makeText(ctx, msg, Toast.LENGTH_LONG).show()
                    onLockChanged()
                    dlg?.dismiss()
                }
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        }
        col.addView(lockRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })

        if (lockOn) {
            val curT = lockStatus.optInt("timeout", 300)
            col.addView(theme.label(ctx, "زمان قفل خودکار (فعلی: ${timeoutLabel(curT)})", 13f, muted = true).apply { setPadding(0, theme.dp(8), 0, theme.dp(4)) })
            val tRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
            for ((sec, lbl) in listOf(0 to "فوری", 60 to "۱د", 300 to "۵د", 1800 to "۳۰د", 3600 to "۱س", -1 to "ورود")) {
                tRow.addView(theme.button(ctx, lbl, primary = curT == sec) {
                    core.postJson("/api/lock_timeout", JSONObject().put("timeout", sec)) { res ->
                        if (res.ok && res.json?.optString("error").isNullOrEmpty()) {
                            Toast.makeText(ctx, "زمان قفل خودکار: $lbl", Toast.LENGTH_SHORT).show()
                            onLockChanged()
                            dlg?.dismiss()
                        } else {
                            Toast.makeText(ctx, res.error ?: "ذخیره‌ی زمان قفل ممکن نشد.", Toast.LENGTH_LONG).show()
                        }
                    }
                }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(2) })
            }
            col.addView(tRow)
        }

        val allowShot = Switch(ctx).apply {
            theme.rtl(this); text = "اجازه‌ی اسکرین‌شات (خاموش = امن‌تر)"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = settings.optBoolean("allowScreenshots", false)
            setOnCheckedChangeListener { _, v -> patch("allowScreenshots" to v) }
        }
        val openWithSw = Switch(ctx).apply {
            theme.rtl(this); text = "باز کردن فایل از برنامه‌های دیگر (Open With)"
            setTextColor(theme.ink); typeface = theme.regular
            isChecked = Opened.on(ctx)
            setOnCheckedChangeListener { _, v -> Opened.set(ctx, v) }
        }
        col.addView(allowShot)
        col.addView(openWithSw)

        val utilRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        utilRow.addView(theme.button(ctx, "تنظیمات باتری") {
            MainActivity.openBatterySettings()
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(6) })
        utilRow.addView(theme.button(ctx, "پاک کردن همه", dangerBtn = true) {
            DialogGuard.show(
                AlertDialog.Builder(ctx)
                    .setTitle("پاک کردن همه‌ی داده‌ها؟")
                    .setMessage("کتاب‌های اخیر، یادداشت‌ها، تنظیمات، صدای من، قفل برنامه و فایل‌های صوتی به‌طور امن پاک می‌شوند.")
                    .setPositiveButton("پاک شود") { _, _ ->
                        core.postJson("/api/forget", JSONObject()) {
                            dlg?.dismiss()
                            onForgotten()
                        }
                    }
                    .setNegativeButton("لغو", null),
                forceSecure = true,
            )
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        col.addView(utilRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(8) })

        col.addView(theme.divider(ctx))
        val infoRow = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        infoRow.addView(theme.button(ctx, "راهنما") {
            dlg?.dismiss()
            onOpenGuide()
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        infoRow.addView(theme.button(ctx, "درباره‌ی کتاب‌خوان") {
            dlg?.dismiss()
            onOpenAbout()
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(4) })
        col.addView(infoRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(10)
        })

        col.addView(theme.label(
            ctx,
            "کتاب‌خوان نسخه‌ی $version — هسته‌ی Rust + رابط بومی Kotlin + موتور ایزوله‌ی PDF.js (معماری GrapheneOS، بدون اینترنت، بدون ذخیره‌ی کلید یا گزارش).",
            12f,
            muted = true
        ))

        scroll.addView(col)
        dlg = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("تنظیمات")
                .setView(scroll)
                .setNegativeButton("بستن", null),
        )
    }

    private fun showLexiconManagerDialog(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        settings: JSONObject,
        onSettingsUpdated: (JSONObject) -> Unit,
        onEditWord: (String) -> Unit,
    ) {
        val lex = JSONObject(settings.optJSONObject("lexicon")?.toString() ?: "{}")
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this); orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(14), theme.dp(10), theme.dp(14), theme.dp(12))
        }
        var dlg: AlertDialog? = null
        fun rebuild() {
            col.removeAllViews()
            val keys = ArrayList<String>()
            val it = lex.keys()
            while (it.hasNext()) keys.add(it.next())
            keys.sort()
            if (keys.isEmpty()) {
                col.addView(theme.label(ctx, "هنوز واژه‌ای در واژه‌نامه‌ی شخصی شما ذخیره نشده است.", 14f, muted = true))
                return
            }
            for (k in keys) {
                val v = lex.optString(k)
                val card = theme.card(ctx)
                card.addView(theme.label(ctx, "$k ← $v", 14f, boldText = true))
                val row = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
                row.addView(theme.button(ctx, "ویرایش") {
                    dlg?.dismiss()
                    onEditWord(k)
                }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
                row.addView(theme.button(ctx, "حذف", dangerBtn = true) {
                    lex.remove(k)
                    core.postJson("/api/settings", JSONObject().put("lexicon", lex)) { res ->
                        if (res.ok && res.json != null) {
                            onSettingsUpdated(res.json)
                            rebuild()
                        }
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
                .setTitle("واژه‌نامه‌ی تلفظ من")
                .setView(scroll)
                .setNeutralButton("افزودن واژه‌ی جدید") { _, _ ->
                    val addBox = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.VERTICAL; setPadding(theme.dp(16), theme.dp(10), theme.dp(16), theme.dp(8)) }
                    val wIn = theme.secureInput(ctx, "واژه را بنویسید (مثل: دهی)")
                    addBox.addView(wIn)
                    DialogGuard.show(
                        AlertDialog.Builder(ctx)
                            .setTitle("افزودن واژه")
                            .setView(addBox)
                            .setPositiveButton("ادامه") { _, _ ->
                                val nw = wIn.text.toString().trim()
                                if (nw.isNotEmpty()) onEditWord(nw)
                            }
                            .setNegativeButton("لغو", null),
                    )
                }
                .setNegativeButton("بستن", null),
        )
    }

    private fun showBackupExportDialog(ctx: Context, theme: Theme, core: CoreClient) {
        val box = LinearLayout(ctx).apply {
            theme.rtl(this); orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(18), theme.dp(12), theme.dp(18), theme.dp(8))
        }
        val pw = theme.secureInput(ctx, "رمز پشتیبان (دست‌کم ۸ نویسه)", password = true)
        box.addView(theme.label(ctx, "فایل پشتیبان با XChaCha20-Poly1305 و Argon2id رمزنگاری می‌شود.", 13f, muted = true))
        box.addView(pw)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("ساخت پشتیبان رمزنگاری‌شده")
                .setView(box)
                .setPositiveButton("ساخت پشتیبان") { _, _ ->
                    val p = pw.text.toString()
                    pw.setText("")
                    if (p.length < 8) {
                        Toast.makeText(ctx, "رمز باید دست‌کم ۸ نویسه باشد.", Toast.LENGTH_LONG).show()
                        return@setPositiveButton
                    }
                    core.postJson("/api/backup_export", JSONObject().put("password", p)) { res ->
                        if (!res.ok) Toast.makeText(ctx, res.error ?: "ساخت پشتیبان ممکن نشد.", Toast.LENGTH_LONG).show()
                    }
                }
                .setNegativeButton("لغو", null),
            forceSecure = true,
            onDismiss = { pw.setText("") },
        )
    }

    fun showBackupImportPasswordDialog(ctx: Context, theme: Theme, core: CoreClient, base64Data: String, onRestored: (JSONObject) -> Unit) {
        val box = LinearLayout(ctx).apply {
            theme.rtl(this); orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(18), theme.dp(12), theme.dp(18), theme.dp(8))
        }
        val pw = theme.secureInput(ctx, "رمز فایل پشتیبان", password = true)
        box.addView(pw)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("بازیابی پشتیبان رمزنگاری‌شده")
                .setView(box)
                .setPositiveButton("بازیابی") { _, _ ->
                    val p = pw.text.toString()
                    pw.setText("")
                    core.postJson("/api/backup_import", JSONObject().put("password", p).put("dataBase64", base64Data)) { res ->
                        val s = res.json?.optJSONObject("settings")
                        if (res.ok && s != null) {
                            Toast.makeText(ctx, "پشتیبان با موفقیت بازیابی شد.", Toast.LENGTH_LONG).show()
                            onRestored(s)
                        } else {
                            Toast.makeText(ctx, res.error ?: "رمز نادرست است یا فایل معتبر نیست.", Toast.LENGTH_LONG).show()
                        }
                    }
                }
                .setNegativeButton("لغو", null),
            forceSecure = true,
            onDismiss = { pw.setText("") },
        )
    }

    private fun readAheadLabel(k: String): String = when (k) {
        "page" -> "صفحه‌به‌صفحه"
        "pages" -> "روان"
        "all" -> "کل کتاب"
        else -> "شروع سریع"
    }

    private fun timeoutLabel(sec: Int): String = when (sec) {
        0 -> "فوری"
        60 -> "۱ دقیقه"
        300 -> "۵ دقیقه"
        1800 -> "۳۰ دقیقه"
        3600 -> "۱ ساعت"
        -1 -> "فقط هنگام باز کردن"
        else -> "${Theme.faDigits(sec / 60)} دقیقه"
    }

    internal fun parseIntDigits(s: String): Int? {
        val sb = StringBuilder(s.length)
        for (ch in s.trim()) {
            when (ch) {
                in '0'..'9' -> sb.append(ch)
                in '۰'..'۹' -> sb.append(('0'.code + (ch.code - '۰'.code)).toChar())
                in '٠'..'٩' -> sb.append(('0'.code + (ch.code - '٠'.code)).toChar())
            }
        }
        return sb.toString().toIntOrNull()
    }

    internal fun formatSpeed(speed: Double): String {
        val raw = String.format(Locale.ROOT, "%.2f", speed).trimEnd('0').trimEnd('.')
        return Theme.faDigits(raw)
    }

    private fun formatTime(sec: Int): String {
        val m = sec / 60
        val s = sec % 60
        return Theme.faDigits(String.format(Locale.ROOT, "%d:%02d", m, s))
    }
}
