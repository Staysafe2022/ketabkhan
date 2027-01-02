package org.khana.reader.ui

import android.app.AlertDialog
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Toast
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import org.json.JSONArray
import org.json.JSONObject
import org.khana.reader.Server

/**
 * Native Voice Picker, «صدای من» AudioRecord/SAF importer,
 * Pronunciation Correction dialog (Harakat + Spelling + Voice Preview + Offline Vosk ASR Mic),
 * and Offline Dictionary / Word Lookup dialog.
 */
internal object VoiceAndPronunciationDialogs {
    private val ui = Handler(Looper.getMainLooper())
    private val previewGen = AtomicInteger(0)
    private val previewLock = Any()
    private var activePreviewTrack: AudioTrack? = null

    fun stopPreview() {
        previewGen.incrementAndGet()
        synchronized(previewLock) {
            val t = activePreviewTrack
            if (t != null) {
                // Only interrupt playback; owning thread releases the AudioTrack in its finally block.
                try { t.pause() } catch (_: RuntimeException) { }
                try { t.stop() } catch (_: RuntimeException) { }
            }
        }
    }

    fun showVoicePicker(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        voices: JSONArray,
        currentVoice: String,
        canRecordMic: Boolean,
        requestMic: (onGranted: () -> Unit) -> Unit,
        onPickAudioFile: () -> Unit,
        onVoiceChosen: (String) -> Unit,
        onMyVoiceChanged: () -> Unit,
    ) {
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(12))
        }
        var dlg: AlertDialog? = null
        var hasMine = false
        for (i in 0 until voices.length()) {
            val v = voices.optJSONObject(i) ?: continue
            val id = v.optString("id")
            if (id == "mine") hasMine = true
            val name = v.optString("name", id)
            val gender = v.optString("gender", "")
            val active = id == currentVoice
            val card = theme.card(ctx)
            val row = LinearLayout(ctx).apply {
                theme.rtl(this)
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val info = LinearLayout(ctx).apply {
                theme.rtl(this)
                orientation = LinearLayout.VERTICAL
            }
            info.addView(theme.label(ctx, if (active) "✓ $name" else name, 16f, boldText = true))
            if (gender.isNotEmpty()) info.addView(theme.label(ctx, gender, 12f, muted = true))
            row.addView(info, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            val testBtn = theme.button(ctx, "نمونه") {
                playPreview(ctx, core, "سلام، من آماده‌ام این کتاب را برای شما بخوانم.", id, null)
            }
            val pickBtn = theme.button(ctx, if (active) "انتخاب‌شده" else "انتخاب", primary = active) {
                core.postJson("/api/voice_warm", JSONObject().put("voice", id)) {}
                onVoiceChosen(id)
                dlg?.dismiss()
            }
            row.addView(testBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(6) })
            row.addView(pickBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = theme.dp(6) })
            card.addView(row)
            col.addView(card, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
        }

        col.addView(theme.divider(ctx))
        col.addView(theme.label(ctx, "صدای من (ساخت صدا با ۱۰ تا ۳۰ ثانیه نمونه)", 15f, boldText = true).apply {
            setPadding(0, theme.dp(4), 0, theme.dp(8))
        })
        val myRow = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        if (canRecordMic) {
            val recBtn = theme.button(ctx, "ضبط با میکروفون", primary = true) {
                requestMic {
                    dlg?.dismiss()
                    showMyVoiceRecorder(ctx, theme, core, onMyVoiceChanged)
                }
            }
            myRow.addView(recBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(6) })
        }
        val importBtn = theme.button(ctx, "انتخاب فایل صوتی") {
            dlg?.dismiss()
            onPickAudioFile()
        }
        myRow.addView(importBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        col.addView(myRow)

        if (hasMine) {
            val delBtn = theme.button(ctx, "حذف صدای من", dangerBtn = true) {
                core.postJson("/api/myvoice_delete", JSONObject()) {
                    Toast.makeText(ctx, "صدای من پاک شد.", Toast.LENGTH_SHORT).show()
                    onMyVoiceChanged()
                    dlg?.dismiss()
                }
            }
            col.addView(delBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(8) })
        }

        scroll.addView(col)
        dlg = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("انتخاب صدا")
                .setView(scroll)
                .setNegativeButton("بستن", null),
            onDismiss = { stopPreview() },
        )
    }

    private fun showMyVoiceRecorder(ctx: Context, theme: Theme, core: CoreClient, onDone: () -> Unit) {
        val box = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(18), theme.dp(14), theme.dp(18), theme.dp(10))
        }
        val status = theme.label(ctx, "متن نمونه را با صدای آرام و واضح (۱۰ تا ۳۰ ثانیه) بخوانید:", 14f, boldText = true)
        val sampleCard = theme.card(ctx).apply {
            addView(theme.label(
                ctx,
                "«امروز هوا آرام و روشن است. در کتاب‌خوان می‌توانید هر کتابی را با صدای دلخواه خود، بدون نیاز به اینترنت و با خیال آسوده بشنوید. پژوهش، اندیشه و گفتگو راه دانایی را هموار می‌کند.»",
                13f,
                muted = true,
            ))
        }
        val timerLbl = theme.label(ctx, "۰ ثانیه", 20f, boldText = true).apply {
            gravity = Gravity.CENTER
            setPadding(0, theme.dp(10), 0, theme.dp(10))
        }
        box.addView(status)
        box.addView(sampleCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })
        box.addView(timerLbl)

        val recording = AtomicBoolean(false)
        val cancelled = AtomicBoolean(false)
        val chunks = ArrayList<ByteArray>()
        val recRate = AtomicInteger(24_000)
        var recThread: Thread? = null
        var dlg: AlertDialog? = null

        fun wipeChunks() {
            synchronized(chunks) {
                for (c in chunks) c.fill(0)
                chunks.clear()
            }
        }

        fun stopAndSave() {
            if (!recording.getAndSet(false) || cancelled.get()) return
            status.text = "در حال ساختن صدای من…"
            Thread({
                try { recThread?.join(1500) } catch (_: InterruptedException) { }
                if (cancelled.get()) {
                    wipeChunks()
                    return@Thread
                }
                val wav: ByteArray
                val total: Int
                synchronized(chunks) {
                    total = chunks.sumOf { it.size }
                    wav = if (total > 0) pcmToWav(chunks, total, recRate.get()) else ByteArray(0)
                    for (c in chunks) c.fill(0)
                    chunks.clear()
                }
                if (total <= 0) {
                    ui.post { status.text = "صدایی ضبط نشد. دوباره تلاش کنید." }
                    return@Thread
                }
                val res = core.postBytesSync("/api/myvoice", wav, "name=voice.wav", wipeInput = true)
                ui.post {
                    if (cancelled.get()) return@post
                    if (res.ok) {
                        Toast.makeText(ctx, "صدای من ساخته و ذخیره شد.", Toast.LENGTH_SHORT).show()
                        onDone()
                        dlg?.dismiss()
                    } else {
                        status.text = res.error ?: "ذخیره‌ی صدای من ممکن نشد."
                    }
                }
            }, "khana-save-voice").apply { isDaemon = true }.start()
        }

        val btnRow = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.HORIZONTAL
        }
        val startBtn = theme.button(ctx, "شروع ضبط", primary = true) {
            if (recording.getAndSet(true)) return@button
            cancelled.set(false)
            wipeChunks()
            status.text = "در حال ضبط… پس از ۱۰ تا ۲۰ ثانیه «توقف و ذخیره» را بزنید."
            recThread = Thread({
                val usedRate = recordPcm(24_000, 30, recording, cancelled, chunks, fallbackRate = 16_000) { sec ->
                    ui.post { timerLbl.text = "${Theme.faDigits(sec)} ثانیه" }
                }
                if (usedRate <= 0) {
                    recording.set(false)
                    wipeChunks()
                    ui.post { status.text = "میکروفون آماده نشد. دسترسی میکروفون را بررسی کنید." }
                    return@Thread
                }
                recRate.set(usedRate)
                if (recording.get() && !cancelled.get()) ui.post { stopAndSave() }
            }, "khana-rec-voice").apply { isDaemon = true }.also { it.start() }
        }
        val stopBtn = theme.button(ctx, "توقف و ذخیره") { stopAndSave() }
        btnRow.addView(startBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(6) })
        btnRow.addView(stopBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(6) })
        box.addView(btnRow)

        dlg = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("ضبط صدای من")
                .setView(box)
                .setNegativeButton("لغو", null),
            onDismiss = {
                cancelled.set(true)
                recording.set(false)
                wipeChunks()
            },
        )
    }

    fun showPronunciationDialog(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        word: String,
        bookLang: String = "en",
        currentVoice: String,
        existingSpelling: String,
        canListen: Boolean,
        requestMic: (onGranted: () -> Unit) -> Unit,
        onSaveLexicon: (word: String, spelling: String?) -> Unit,
    ) {
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val box = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(12))
        }
        val header = theme.label(ctx, "کلمه: «$word»", 17f, boldText = true)
        val dictInfo = theme.label(ctx, "در حال بررسی لغت‌نامه…", 13f, muted = true).apply {
            setPadding(0, theme.dp(4), 0, theme.dp(10))
        }
        box.addView(header)
        box.addView(dictInfo)

        val input = theme.secureInput(ctx, "املای تلفظ (با حرکت یا فینگلیش مثل: dehi)")
        input.setText(existingSpelling.ifEmpty { word })
        input.setSelection(input.text.length)
        box.addView(input, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })

        // Interactive Persian Harakat & Ezafe strip
        val harakat = listOf(
            "زبر ـَ" to "\u064E",
            "زیر ـِ" to "\u0650",
            "پیش ـُ" to "\u064F",
            "ساکن ـْ" to "\u0652",
            "تشدید ـّ" to "\u0651",
            "تنوین ـً" to "\u064B",
            "همزه ـٔ" to "\u0654",
            "الف‌مقصوره ـٰ" to "\u0670",
            "نیم‌فاصله" to "\u200C",
        )
        val hRow1 = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        val hRow2 = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        val hRow3 = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        harakat.forEachIndexed { idx, (label, ch) ->
            val b = theme.button(ctx, label) {
                val s = input.selectionStart.coerceAtLeast(0)
                val e = input.selectionEnd.coerceAtLeast(0)
                val lo = minOf(s, e)
                val hi = maxOf(s, e)
                input.text.replace(lo, hi, ch)
                input.setSelection(lo + ch.length)
            }
            val target = when { idx < 3 -> hRow1; idx < 6 -> hRow2; else -> hRow3 }
            target.addView(b, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginStart = theme.dp(2)
                marginEnd = theme.dp(2)
            })
        }
        val ezafeBtn = theme.button(ctx, "اضافه (ـِ / ـه‌ی)") {
            val cur = input.text.toString().trim()
            if (cur.isEmpty()) return@button
            val next = when {
                cur.endsWith("\u0650") || cur.endsWith("\u0654") || cur.endsWith("\u200Cی") -> cur
                cur.endsWith("ۀ") -> cur
                cur.endsWith("ه") -> "$cur\u200Cی"
                cur.endsWith("ا") || cur.endsWith("و") -> "${cur}ی"
                cur.all { it.code < 128 } -> if (cur.endsWith("e", ignoreCase = true) || cur.endsWith("a", ignoreCase = true) || cur.endsWith("i", ignoreCase = true) || cur.endsWith("o", ignoreCase = true) || cur.endsWith("u", ignoreCase = true)) "${cur}ye" else "${cur}e"
                else -> "$cur\u0650"
            }
            input.setText(next)
            input.setSelection(next.length)
        }
        box.addView(hRow1, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(4) })
        box.addView(hRow2, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(4) })
        box.addView(hRow3, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(6) })
        box.addView(ezafeBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(10) })

        val testRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        val testBtn = theme.button(ctx, "شنیدن تلفظ") {
            val sp = input.text.toString().trim()
            // If user hasn't edited the word and no prior override exists, preview how the app currently reads it.
            val overrideSp = if (sp.isEmpty() || (sp == word && existingSpelling.isEmpty())) null else sp
            playPreview(ctx, core, word, currentVoice, overrideSp)
        }
        testRow.addView(testBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(6) })

        val micStatus = theme.label(ctx, "", 12f, muted = true).apply { setPadding(0, theme.dp(6), 0, theme.dp(4)) }
        val recording = AtomicBoolean(false)
        val cancelled = AtomicBoolean(false)
        if (canListen) {
            core.postJson("/api/vowel_prep", JSONObject().put("word", word)) {}
            lateinit var micBtn: android.widget.Button
            micBtn = theme.button(ctx, "تلفظ با میکروفون") {
                if (recording.get()) {
                    // Tapping again stops capture immediately instead of waiting out the full 3 seconds.
                    recording.set(false)
                    micBtn.text = "در حال بررسی…"
                    return@button
                }
                if (cancelled.get()) return@button
                requestMic {
                    if (cancelled.get()) return@requestMic
                    recording.set(true)
                    micBtn.text = "■ پایان ضبط"
                    micStatus.text = "در حال شنیدن… کلمه را بگویید و «پایان ضبط» را بزنید (تا ۳ ثانیه)."
                    Thread({
                        val chunks = ArrayList<ByteArray>()
                        try {
                            val used = recordPcm(16_000, 3, recording, cancelled, chunks) {}
                            if (cancelled.get() || Server.isLocked()) return@Thread
                            if (used <= 0) {
                                ui.post {
                                    recording.set(false)
                                    micBtn.text = "تلفظ با میکروفون"
                                    if (!cancelled.get()) micStatus.text = "میکروفون آماده نشد."
                                }
                                return@Thread
                            }
                            val total = chunks.sumOf { it.size }
                            val raw = ByteArray(total)
                            var off = 0
                            for (c in chunks) {
                                c.copyInto(raw, off)
                                off += c.size
                                c.fill(0)
                            }
                            chunks.clear()
                            if (cancelled.get() || Server.isLocked()) {
                                raw.fill(0)
                                return@Thread
                            }
                            val res = core.postBytesSync("/api/listen", raw, "mode=free&word=${core.enc(word)}", wipeInput = true)
                            ui.post {
                                recording.set(false)
                                micBtn.text = "تلفظ با میکروفون"
                                if (cancelled.get() || Server.isLocked()) return@post
                                val j = res.json
                                val v = j?.optJSONObject("vowels")
                                if (v != null && v.optBoolean("silent")) {
                                    micStatus.text = "صدایی شنیده نشد. نزدیک‌تر به میکروفون و واضح‌تر بگویید."
                                    return@post
                                }
                                if (v != null && v.optBoolean("only")) {
                                    micStatus.text = "این کلمه تنها یک خوانش کوتاه دارد؛ در صورت نیاز با حرکت یا فینگلیش بنویسید."
                                    return@post
                                }
                                val vSpell = v?.optString("spelling")?.takeIf { it.isNotEmpty() }
                                val level = v?.optString("level").orEmpty()
                                val same = v?.optBoolean("same") == true
                                if (vSpell != null) {
                                    if (level == "sure") {
                                        if (same) {
                                            micStatus.text = "صدای شما مثل تلفظ فعلی برنامه شنیده شد ($vSpell). در صورت نیاز با حرکت یا فینگلیش اصلاح کنید."
                                        } else {
                                            input.setText(vSpell)
                                            input.setSelection(vSpell.length)
                                            micStatus.text = "تلفظ تشخیص داده‌شده: $vSpell (با «شنیدن تلفظ» بررسی کنید)"
                                        }
                                    } else if (level == "guess") {
                                        input.setText(vSpell)
                                        input.setSelection(vSpell.length)
                                        micStatus.text = "حدس نزدیک: $vSpell — حتماً با «شنیدن تلفظ» بررسی کنید."
                                    } else {
                                        micStatus.text = "تفاوت حرکت‌ها واضح نبود. دوباره آرام‌تر بگویید یا با دکمه‌های حرکت بنویسید."
                                    }
                                    return@post
                                }
                                micStatus.text = "تلفظ دقیق تشخیص داده نشد. با دکمه‌های حرکت یا فینگلیش (مثل dehi) بنویسید."
                            }
                        } finally {
                            recording.set(false)
                            for (c in chunks) c.fill(0)
                            chunks.clear()
                        }
                    }, "khana-asr-rec").apply { isDaemon = true }.start()
                }
            }
            testRow.addView(micBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(6) })
        }
        box.addView(testRow)
        box.addView(micStatus)

        val lookupQ = "word=${core.enc(word)}" + if (bookLang.isNotEmpty() && bookLang != "fa") "&lang=${core.enc(bookLang)}" else ""
        core.getJson("/api/lookup", lookupQ) { res ->
            val j = res.json
            if (res.ok && j != null) {
                val read = j.optString("readable", "")
                val tr = j.optString("translation", "")
                val sb = StringBuilder()
                if (read.isNotEmpty()) sb.append("تلفظ فعلی: ").append(read)
                else sb.append("در واژه‌نامه‌ی پایه نبود (از الگوریتم خوانش استفاده می‌شود).")
                if (tr.isNotEmpty()) sb.append("\nمعنی/ترجمه: ").append(tr)
                dictInfo.text = sb.toString()
            } else {
                dictInfo.text = ""
            }
        }

        scroll.addView(box)
        val b = AlertDialog.Builder(ctx)
            .setTitle("اصلاح تلفظ و لغت‌نامه")
            .setView(scroll)
            .setPositiveButton("ذخیره‌ی تلفظ") { _, _ ->
                val sp = input.text.toString().trim()
                if (sp.isNotEmpty()) onSaveLexicon(word, sp)
            }
            .setNegativeButton("لغو", null)
        if (existingSpelling.isNotEmpty()) {
            b.setNeutralButton("حذف اصلاح") { _, _ -> onSaveLexicon(word, null) }
        }
        DialogGuard.show(b, onDismiss = {
            cancelled.set(true)
            recording.set(false)
            stopPreview()
            input.setText("")
            if (canListen) core.postJson("/api/vowel_prep", JSONObject().put("word", "")) {}
        })
    }

    fun playPreview(ctx: Context, core: CoreClient, text: String, voice: String, spelling: String?) {
        stopPreview()
        val gen = previewGen.incrementAndGet()
        Thread({
            if (previewGen.get() != gen || Server.isLocked()) return@Thread
            val req = JSONObject().put("text", text).put("voice", voice).put("speed", 1.0).put("quick", true)
            if (!spelling.isNullOrEmpty()) req.put("spelling", spelling)
            val res = core.postBytesForBytesSync("/api/tts", req)
            val wav = res.bytes
            if (!res.ok || wav == null || wav.size <= 44 || previewGen.get() != gen || Server.isLocked()) {
                wav?.fill(0)
                if (previewGen.get() == gen && !Server.isLocked()) {
                    ui.post { Toast.makeText(ctx, res.error ?: "پخش نمونه ممکن نشد.", Toast.LENGTH_SHORT).show() }
                }
                return@Thread
            }
            try {
                val h = ByteBuffer.wrap(wav).order(ByteOrder.LITTLE_ENDIAN)
                val rate = h.getInt(24).coerceIn(8000, 48000)
                val pcmLen = wav.size - 44
                val attrs = AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                    .apply { if (Build.VERSION.SDK_INT >= 29) setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_NONE) }
                    .build()
                val fmt = AudioFormat.Builder()
                    .setSampleRate(rate)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .build()
                val minBuf = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT).coerceAtLeast(4096)
                val track = AudioTrack.Builder()
                    .setAudioAttributes(attrs)
                    .setAudioFormat(fmt)
                    .setBufferSizeInBytes(maxOf(minBuf, pcmLen))
                    .setTransferMode(AudioTrack.MODE_STATIC)
                    .build()
                synchronized(previewLock) {
                    if (previewGen.get() != gen || Server.isLocked()) {
                        track.release()
                        return@Thread
                    }
                    activePreviewTrack = track
                }
                try {
                    track.write(wav, 44, pcmLen)
                    track.play()
                    val endAt = System.currentTimeMillis() + ((pcmLen / 2.0) / rate * 1000.0).toLong().coerceIn(200L, 12_000L) + 150L
                    while (System.currentTimeMillis() < endAt && previewGen.get() == gen && !Server.isLocked()) {
                        Thread.sleep(50L)
                    }
                } finally {
                    synchronized(previewLock) {
                        if (activePreviewTrack === track) activePreviewTrack = null
                    }
                    try { track.stop() } catch (_: RuntimeException) { }
                    try { track.release() } catch (_: RuntimeException) { }
                }
            } catch (_: Exception) {
            } finally {
                wav.fill(0)
            }
        }, "khana-preview").apply { isDaemon = true }.start()
    }

    @Suppress("MissingPermission")
    private fun recordPcm(
        sampleRate: Int,
        maxSeconds: Int,
        active: AtomicBoolean,
        cancelled: AtomicBoolean,
        outChunks: ArrayList<ByteArray>,
        fallbackRate: Int = 0,
        onSec: (Int) -> Unit,
    ): Int {
        val rates = if (fallbackRate > 0 && fallbackRate != sampleRate) intArrayOf(sampleRate, fallbackRate) else intArrayOf(sampleRate)
        var rec: AudioRecord? = null
        var chosenRate = 0
        var minBuf = 4096
        for (r in rates) {
            try {
                val mb = AudioRecord.getMinBufferSize(r, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT).coerceAtLeast(4096)
                val candidate = AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, r, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, mb * 2)
                if (candidate.state == AudioRecord.STATE_INITIALIZED) {
                    rec = candidate
                    chosenRate = r
                    minBuf = mb
                    break
                } else {
                    candidate.release()
                }
            } catch (_: Throwable) { }
        }
        val recorder = rec ?: return 0
        val buf = ByteArray(minBuf)
        var total = 0L
        val maxBytes = maxSeconds.toLong() * chosenRate * 2L
        var lastSec = -1
        try {
            recorder.startRecording()
            while (active.get() && !cancelled.get() && !Server.isLocked() && total < maxBytes) {
                val n = recorder.read(buf, 0, buf.size)
                if (n > 0) {
                    val copy = buf.copyOf(n)
                    val kept = synchronized(outChunks) {
                        if (cancelled.get() || Server.isLocked()) {
                            copy.fill(0)
                            false
                        } else {
                            outChunks.add(copy)
                            true
                        }
                    }
                    if (!kept) break
                    total += n
                    val sec = (total / (chosenRate * 2L)).toInt()
                    if (sec != lastSec) {
                        lastSec = sec
                        onSec(sec)
                    }
                } else if (n < 0) break
            }
            return chosenRate
        } catch (_: Throwable) {
            return 0
        } finally {
            buf.fill(0)
            try { recorder.stop() } catch (_: RuntimeException) { }
            recorder.release()
        }
    }

    private fun pcmToWav(chunks: List<ByteArray>, pcmSize: Int, rate: Int): ByteArray {
        val h = ByteBuffer.allocate(44 + pcmSize).order(ByteOrder.LITTLE_ENDIAN)
        h.put("RIFF".toByteArray()).putInt(36 + pcmSize).put("WAVE".toByteArray())
        h.put("fmt ".toByteArray()).putInt(16).putShort(1).putShort(1).putInt(rate)
            .putInt(rate * 2).putShort(2).putShort(16)
        h.put("data".toByteArray()).putInt(pcmSize)
        for (c in chunks) h.put(c)
        return h.array()
    }
}
