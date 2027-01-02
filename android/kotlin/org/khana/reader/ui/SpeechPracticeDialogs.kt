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
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Toast
import java.util.Random
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt
import org.json.JSONObject
import org.khana.reader.ReadService
import org.khana.reader.Server

/**
 * Native Android Speech Practice tools («تمرین گفتار»), matching Desktop web UI:
 *  1. Minimal Pairs («جفت‌واژه‌ها»): 10 Persian phoneme-contrast sets (Hear & Quiz modes)
 *  2. Delayed Auditory Feedback («تأخیر صدا / DAF»): real-time low-latency mic -> delay -> headphones
 *  3. Voice Loudness & Pitch Meter («بلندی و زیر و بمی صدا»): YIN F0 (60–500 Hz) + dB target tracker
 *  4. Guided Reading Practice («همخوانی آرام»): quick slow-speed + sentence-repeat presets
 * Zero network, zero external deps; all AudioRecord/AudioTrack handles stop & release immediately on dismiss or lock.
 */
internal object SpeechPracticeDialogs {
    private val ui = Handler(Looper.getMainLooper())
    private val activeAudioLock = Any()
    private var activeTrack: AudioTrack? = null
    private val activeGen = AtomicInteger(0)
    private val dafGen = AtomicInteger(0)
    private val meterGen = AtomicInteger(0)
    private val dafRunning = AtomicBoolean(false)
    private val meterRunning = AtomicBoolean(false)
    private val audioExec = Executors.newSingleThreadExecutor { r -> Thread(r, "khana-practice-audio").apply { isDaemon = true } }

    fun stopAll() {
        activeGen.incrementAndGet()
        dafGen.incrementAndGet()
        meterGen.incrementAndGet()
        dafRunning.set(false)
        meterRunning.set(false)
        synchronized(activeAudioLock) {
            val t = activeTrack
            if (t != null) {
                // Only pause/flush/stop here; the owning playback thread releases the AudioTrack in its finally block.
                try { t.pause() } catch (_: RuntimeException) { }
                try { t.flush() } catch (_: RuntimeException) { }
                try { t.stop() } catch (_: RuntimeException) { }
            }
        }
    }

    private fun speechAttrs(): AudioAttributes {
        val b = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        if (Build.VERSION.SDK_INT >= 29) b.setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_NONE)
        return b.build()
    }

    fun showHub(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        settingsProvider: () -> JSONObject,
        canRecordMic: Boolean,
        requestMic: (onGranted: () -> Unit) -> Unit,
        onSettingsUpdated: (JSONObject) -> Unit,
    ) {
        val items = ArrayList<Pair<String, () -> Unit>>()
        items.add("جفت‌واژه‌ها (شنیدن، آزمون و گفتن س/ش، ک/گ، ر/ل…)" to {
            showMinimalPairs(ctx, theme, core, settingsProvider, canRecordMic, requestMic)
        })
        items.add("تنظیم سریع همخوانی آرام (سرعت و تکرار جمله)" to {
            showGuidedPresets(ctx, theme, core, settingsProvider, onSettingsUpdated)
        })
        if (canRecordMic) {
            items.add("شنیدن صدای خود با تأخیر (DAF — با هدفون)" to {
                requestMic { showDafDialog(ctx, theme) }
            })
            items.add("سنجش بلندی و زیر و بمی صدا (Voice Meter)" to {
                requestMic { showVoiceMeterDialog(ctx, theme, settingsProvider) }
            })
        }
        theme.showThemedList(ctx, "تمرین گفتار و شنیدار", items.map { it.first }) { i ->
            items[i].second()
        }
    }

    private data class PairWord(val show: String, val say: String)
    private data class PairSet(val name: String, val pairs: List<Pair<PairWord, PairWord>>)

    private val PAIR_SETS: List<PairSet> = listOf(
        "س / ش" to "سیر=sir شیر|سال شال|سیب شیب|سور شور|سِن شِن",
        "ک / گ" to "کُل گُل|کوش گوش|کَنج گَنج|کام گام|بانک بانگ",
        "ک / ت" to "کار تار|کاج تاج|کُند تُند|کَرِه تَرِه|کور=kur تور",
        "گ / د" to "گِل دِل|گوش دوش|گام دام|سَگ سَد|گور دور",
        "ر / ل" to "بار بال|پُر پُل|رَنگ لَنگ|کار کال",
        "ب / پ" to "بَر پَر|باک پاک|بَند پَند|بار پار",
        "ز / س" to "زَر=zar سَر|زیر سیر=sir|زود سود|زال سال|زار سار|روز روس",
        "ج / چ" to "جای چای|جاه چاه|جَنگ چَنگ|جیره چیره",
        "ت / د" to "تار دار|تو دو|تیر دیر|تور دور|تَرد دَرد",
        "ق / گ" to "غاز گاز|قَند گَند",
    ).map { (name, raw) ->
        val list = raw.split("|").map { pairStr ->
            val parts = pairStr.split(" ")
            fun parse(s: String): PairWord {
                val eq = s.indexOf('=')
                return if (eq >= 0) PairWord(s.substring(0, eq), s.substring(eq + 1)) else PairWord(s, "")
            }
            parse(parts[0]) to parse(parts[1])
        }
        PairSet(name, list)
    }

    private fun playPairWord(ctx: Context, core: CoreClient, settings: JSONObject, w: PairWord, onStatus: (String) -> Unit) {
        stopAll()
        ReadService.stop()
        val gen = activeGen.incrementAndGet()
        val req = JSONObject()
            .put("text", w.show)
            .put("voice", settings.optString("voice", "seda14"))
            .put("speed", settings.optDouble("speed", 1.0).coerceIn(0.65, 1.5))
            .put("quick", true)
        if (w.say.isNotEmpty()) req.put("spelling", w.say)
        onStatus("در حال پخش «${w.show}»…")
        core.runBg {
            val res = core.postBytesForBytesSync("/api/tts", req)
            val wav = res.bytes
            if (activeGen.get() != gen || Server.isLocked()) {
                wav?.fill(0)
                return@runBg
            }
            if (!res.ok || wav == null || wav.size <= 44) {
                wav?.fill(0)
                ui.post {
                    if (activeGen.get() == gen) {
                        onStatus("صدایی ساخته نشد.")
                        Toast.makeText(ctx, "پخش ممکن نشد.", Toast.LENGTH_SHORT).show()
                    }
                }
                return@runBg
            }
            val pcmLen = wav.size - 44
            val pcm = wav.copyOfRange(44, wav.size)
            wav.fill(0)
            val sr = 24_000
            val minBuf = AudioTrack.getMinBufferSize(sr, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT).coerceAtLeast(4096)
            val track = try {
                AudioTrack.Builder()
                    .setAudioAttributes(speechAttrs())
                    .setAudioFormat(
                        AudioFormat.Builder()
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setSampleRate(sr)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                            .build(),
                    )
                    .setBufferSizeInBytes(max(minBuf, min(pcmLen, 96_000)))
                    .setTransferMode(AudioTrack.MODE_STREAM)
                    .build()
            } catch (_: Throwable) {
                pcm.fill(0)
                return@runBg
            }
            synchronized(activeAudioLock) {
                if (activeGen.get() != gen || Server.isLocked()) {
                    try { track.release() } catch (_: RuntimeException) { }
                    pcm.fill(0)
                    return@runBg
                }
                activeTrack = track
            }
            try {
                track.play()
                var off = 0
                while (off < pcm.size && activeGen.get() == gen && !Server.isLocked()) {
                    val n = min(4096, pcm.size - off)
                    val wRes = track.write(pcm, off, n)
                    if (wRes <= 0) break
                    off += wRes
                }
                if (activeGen.get() == gen) {
                    try { Thread.sleep(120L) } catch (_: InterruptedException) { }
                }
            } catch (_: Throwable) {
            } finally {
                pcm.fill(0)
                synchronized(activeAudioLock) {
                    if (activeTrack === track) activeTrack = null
                }
                try { track.stop() } catch (_: RuntimeException) { }
                try { track.release() } catch (_: RuntimeException) { }
                ui.post { if (activeGen.get() == gen) onStatus("") }
            }
        }
    }

    private fun showMinimalPairs(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        settingsProvider: () -> JSONObject,
        canRecordMic: Boolean,
        requestMic: (onGranted: () -> Unit) -> Unit,
    ) {
        val scroll = ScrollView(ctx).apply { theme.rtl(this) }
        val col = LinearLayout(ctx).apply {
            theme.rtl(this); orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(12))
        }
        val rng = Random()
        var setIdx = 0
        var pairIdx = 0
        var quizMode = false
        var quizTarget = -1
        var right = 0
        var total = 0

        val setLbl = theme.label(ctx, "", 15f, boldText = true)
        val statusLbl = theme.label(ctx, "روی هر واژه بزنید تا تفاوت آوایی آن را بشنوید.", 13f, muted = true).apply {
            setPadding(0, theme.dp(4), 0, theme.dp(10))
        }
        val wordRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        lateinit var btnA: android.widget.Button
        lateinit var btnB: android.widget.Button
        lateinit var modeBtn: android.widget.Button
        lateinit var playQuizBtn: android.widget.Button

        fun curPair(): Pair<PairWord, PairWord> {
            val ps = PAIR_SETS[setIdx].pairs
            return ps[pairIdx.coerceIn(0, ps.size - 1)]
        }

        fun refresh() {
            val ps = PAIR_SETS[setIdx]
            val (a, b) = curPair()
            setLbl.text = "دسته‌ی ${ps.name} (${Theme.faDigits(pairIdx + 1)} از ${Theme.faDigits(ps.pairs.size)})"
            btnA.text = a.show
            btnB.text = b.show
            modeBtn.text = if (quizMode) "حالت شنیدن" else "حالت آزمون"
            playQuizBtn.visibility = if (quizMode) View.VISIBLE else View.GONE
            if (!quizMode) {
                quizTarget = -1
                statusLbl.text = "روی هر واژه بزنید تا بشنوید."
            } else {
                val score = if (total > 0) " · امتیاز: ${Theme.faDigits(right)} از ${Theme.faDigits(total)}" else ""
                statusLbl.text = "دکمه‌ی «پخش آزمون» را بزنید و واژه‌ای که شنیدید انتخاب کنید.$score"
            }
        }

        fun handleWordTap(choice: Int) {
            val (a, b) = curPair()
            val picked = if (choice == 0) a else b
            if (!quizMode) {
                playPairWord(ctx, core, settingsProvider(), picked) { if (it.isNotEmpty()) statusLbl.text = it }
                return
            }
            if (quizTarget < 0) {
                statusLbl.text = "اول «پخش آزمون» را بزنید."
                return
            }
            total++
            val ok = choice == quizTarget
            if (ok) right++
            val answerWord = if (quizTarget == 0) a.show else b.show
            quizTarget = -1
            statusLbl.text = (if (ok) "آفرین! درست بود: «$answerWord»" else "واژه‌ی خوانده‌شده «$answerWord» بود.") +
                " · امتیاز: ${Theme.faDigits(right)} از ${Theme.faDigits(total)}"
        }

        btnA = theme.button(ctx, "", primary = true) { handleWordTap(0) }
        btnB = theme.button(ctx, "", primary = true) { handleWordTap(1) }
        wordRow.addView(btnA, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(6) })
        wordRow.addView(btnB, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(6) })

        playQuizBtn = theme.button(ctx, "🔊 پخش آزمون") {
            val (a, b) = curPair()
            quizTarget = rng.nextInt(2)
            playPairWord(ctx, core, settingsProvider(), if (quizTarget == 0) a else b) {
                if (it.isNotEmpty()) statusLbl.text = "گوش دهید و یکی از دو واژه را بزنید…"
            }
        }.apply { visibility = View.GONE }

        val navRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        navRow.addView(theme.button(ctx, "جفت بعد") {
            val ps = PAIR_SETS[setIdx].pairs
            pairIdx = (pairIdx + 1) % ps.size
            quizTarget = -1
            refresh()
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        navRow.addView(theme.button(ctx, "دسته‌ی بعد") {
            setIdx = (setIdx + 1) % PAIR_SETS.size
            pairIdx = 0
            quizTarget = -1
            refresh()
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = theme.dp(4) })
        modeBtn = theme.button(ctx, "حالت آزمون") {
            quizMode = !quizMode
            quizTarget = -1
            refresh()
        }
        navRow.addView(modeBtn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))

        val sayBtn = theme.button(ctx, "🎤 گفتن و بررسی با میکروفون") {
            val (a, b) = curPair()
            val expected = if (quizTarget == 1) b else a
            requestMic {
                statusLbl.text = "در حال شنیدن (۲ ثانیه)… یکی از دو واژه را بگویید."
                val gen = activeGen.incrementAndGet()
                audioExec.execute {
                    val sr = 16_000
                    val frames = sr * 2
                    val minRec = AudioRecord.getMinBufferSize(sr, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT).coerceAtLeast(4096)
                    var rec: AudioRecord? = null
                    val raw = ByteArray(frames * 2)
                    try {
                        rec = AudioRecord.Builder()
                            .setAudioSource(MediaRecorder.AudioSource.MIC)
                            .setAudioFormat(AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(sr).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build())
                            .setBufferSizeInBytes(minRec * 2)
                            .build()
                        if (rec.state != AudioRecord.STATE_INITIALIZED) {
                            ui.post { statusLbl.text = "میکروفون آماده نشد." }
                            return@execute
                        }
                        rec.startRecording()
                        var off = 0
                        while (off < raw.size && activeGen.get() == gen && !Server.isLocked()) {
                            val n = rec.read(raw, off, min(4096, raw.size - off))
                            if (n <= 0) break
                            off += n
                        }
                        if (activeGen.get() != gen || Server.isLocked() || off < 3200) return@execute
                        val pcm = raw.copyOf(off)
                        val wordsParam = "${a.show}|${b.show}"
                        val res = core.postBytesSync("/api/listen", pcm, "mode=pair&words=${core.enc(wordsParam)}", wipeInput = true)
                        ui.post {
                            if (activeGen.get() != gen || Server.isLocked()) return@post
                            val heard = res.json?.optString("text")?.replace("[unk]", "")?.trim().orEmpty()
                            if (heard.isEmpty()) {
                                statusLbl.text = "واضح شنیده نشد. نزدیک‌تر به میکروفون بگویید: «${a.show}» یا «${b.show}»."
                            } else {
                                val note = if (quizTarget >= 0 && heard.contains(expected.show.replace(Regex("[\u064B-\u0652]"), ""))) " (درست!)" else ""
                                statusLbl.text = "شنیده شد: «$heard»$note"
                            }
                        }
                    } catch (_: Throwable) {
                        ui.post { statusLbl.text = "خطا در ضبط صدا." }
                    } finally {
                        raw.fill(0)
                        try { rec?.stop() } catch (_: RuntimeException) { }
                        try { rec?.release() } catch (_: RuntimeException) { }
                    }
                }
            }
        }.apply { visibility = if (canRecordMic) View.VISIBLE else View.GONE }

        col.addView(setLbl)
        col.addView(statusLbl)
        col.addView(wordRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
        col.addView(playQuizBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(6) })
        col.addView(sayBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
        col.addView(navRow)
        scroll.addView(col)
        refresh()

        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("جفت‌واژه‌ها")
                .setView(scroll)
                .setNegativeButton("بستن") { _, _ -> stopAll() },
            onDismiss = { stopAll() },
        )
    }

    private fun showGuidedPresets(
        ctx: Context,
        theme: Theme,
        core: CoreClient,
        settingsProvider: () -> JSONObject,
        onSettingsUpdated: (JSONObject) -> Unit,
    ) {
        val box = LinearLayout(ctx).apply {
            theme.rtl(this); orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(12))
        }
        val curSpd = settingsProvider().optDouble("speed", 1.0)
        val curRep = settingsProvider().optInt("repeatTimes", 1)
        box.addView(theme.label(ctx, "برای تمرین همخوانی و یادگیری فارسی، سرعت آرام‌تر و تکرار هر جمله را انتخاب کنید:", 13f, muted = true).apply {
            setPadding(0, 0, 0, theme.dp(10))
        })
        val spdLbl = theme.label(ctx, "سرعت خواندن: ${ToolsAndSettingsDialogs.formatSpeed(curSpd)}×", 14f, boldText = true)
        box.addView(spdLbl)
        val spdRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        for (sp in doubleArrayOf(0.75, 0.85, 1.0)) {
            spdRow.addView(theme.button(ctx, "${ToolsAndSettingsDialogs.formatSpeed(sp)}×") {
                core.postJson("/api/settings", JSONObject().put("speed", sp)) { res ->
                    if (res.ok && res.json != null) {
                        onSettingsUpdated(res.json)
                        spdLbl.text = "سرعت خواندن: ${ToolsAndSettingsDialogs.formatSpeed(sp)}×"
                    }
                }
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(3) })
        }
        box.addView(spdRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = theme.dp(6); bottomMargin = theme.dp(12)
        })

        val repLbl = theme.label(ctx, "تکرار هر جمله: ${Theme.faDigits(curRep)}×", 14f, boldText = true)
        box.addView(repLbl)
        val repRow = LinearLayout(ctx).apply { theme.rtl(this); orientation = LinearLayout.HORIZONTAL }
        for (r in intArrayOf(1, 2, 3)) {
            repRow.addView(theme.button(ctx, "${Theme.faDigits(r)}×") {
                core.postJson("/api/settings", JSONObject().put("repeatTimes", r)) { res ->
                    if (res.ok && res.json != null) {
                        onSettingsUpdated(res.json)
                        repLbl.text = "تکرار هر جمله: ${Theme.faDigits(r)}×"
                    }
                }
            }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = theme.dp(3) })
        }
        box.addView(repRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6) })

        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("تنظیم همخوانی آرام")
                .setView(box)
                .setNegativeButton("بستن", null),
        )
    }

    private fun showDafDialog(ctx: Context, theme: Theme) {
        stopAll()
        ReadService.stop()
        val box = LinearLayout(ctx).apply {
            theme.rtl(this); orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(12))
        }
        val delayMs = AtomicInteger(85)
        box.addView(theme.label(ctx, "هدفون بزنید. صدای شما با تأخیر کوتاه در گوش پخش می‌شود تا روانی گفتار تمرین شود.", 13f, muted = true).apply {
            setPadding(0, 0, 0, theme.dp(8))
        })
        val delayLbl = theme.label(ctx, "تأخیر: ${Theme.faDigits(delayMs.get())} میلی‌ثانیه", 14f, boldText = true)
        val seek = SeekBar(ctx).apply {
            max = 200
            progress = 35
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(s: SeekBar?, p: Int, u: Boolean) {
                    val v = 50 + p
                    delayMs.set(v)
                    delayLbl.text = "تأخیر: ${Theme.faDigits(v)} میلی‌ثانیه"
                }
                override fun onStartTrackingTouch(s: SeekBar?) {}
                override fun onStopTrackingTouch(s: SeekBar?) {}
            })
        }
        val statusLbl = theme.label(ctx, "آماده برای شروع.", 13f, muted = true).apply { setPadding(0, theme.dp(8), 0, theme.dp(8)) }
        lateinit var toggleBtn: android.widget.Button
        toggleBtn = theme.button(ctx, "🎧 شروع شنیدن صدای خودم", primary = true) {
            if (dafRunning.get()) {
                dafGen.incrementAndGet()
                dafRunning.set(false)
                toggleBtn.text = "🎧 شروع شنیدن صدای خودم"
                statusLbl.text = "متوقف شد."
            } else {
                startDafLoop(delayMs, statusLbl, toggleBtn)
            }
        }
        box.addView(delayLbl)
        box.addView(seek)
        box.addView(statusLbl)
        box.addView(toggleBtn)

        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("تأخیر صدا (DAF)")
                .setView(box)
                .setNegativeButton("بستن") { _, _ -> stopAll() },
            onDismiss = { stopAll() },
        )
    }

    private fun startDafLoop(delayMs: AtomicInteger, statusLbl: android.widget.TextView, toggleBtn: android.widget.Button) {
        val myGen = dafGen.incrementAndGet()
        dafRunning.set(true)
        toggleBtn.text = "■ پایان شنیدن صدای خودم"
        statusLbl.text = "در حال پخش صدای شما با تأخیر در هدفون…"
        audioExec.execute {
            if (dafGen.get() != myGen || !dafRunning.get()) return@execute
            val sr = 16_000
            val minRec = AudioRecord.getMinBufferSize(sr, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT).coerceAtLeast(2048)
            val minPlay = AudioTrack.getMinBufferSize(sr, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT).coerceAtLeast(2048)
            var rec: AudioRecord? = null
            var trk: AudioTrack? = null
            val ring = ShortArray(sr) // up to 1.0 s delay ring buffer
            val chunk = ShortArray(320) // 20 ms frame
            val out = ShortArray(320)
            try {
                rec = AudioRecord.Builder()
                    .setAudioSource(MediaRecorder.AudioSource.MIC)
                    .setAudioFormat(AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(sr).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build())
                    .setBufferSizeInBytes(minRec * 2)
                    .build()
                trk = AudioTrack.Builder()
                    .setAudioAttributes(speechAttrs())
                    .setAudioFormat(AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(sr).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                    .setBufferSizeInBytes(minPlay * 2)
                    .setTransferMode(AudioTrack.MODE_STREAM)
                    .build()
                if (rec.state != AudioRecord.STATE_INITIALIZED || trk.state != AudioTrack.STATE_INITIALIZED) {
                    ui.post {
                        statusLbl.text = "میکروفون یا خروجی صدا در دسترس نیست."
                        toggleBtn.text = "🎧 شروع شنیدن صدای خودم"
                    }
                    return@execute
                }
                rec.startRecording()
                trk.play()
                var writePos = 0
                while (dafGen.get() == myGen && dafRunning.get() && !Server.isLocked()) {
                    val n = rec.read(chunk, 0, chunk.size)
                    if (n <= 0) break
                    val dSamples = ((delayMs.get().coerceIn(50, 250) * sr) / 1000).coerceIn(1, ring.size - 1)
                    for (i in 0 until n) {
                        ring[writePos] = chunk[i]
                        var rPos = writePos - dSamples
                        if (rPos < 0) rPos += ring.size
                        out[i] = ring[rPos]
                        writePos = (writePos + 1) % ring.size
                    }
                    trk.write(out, 0, n)
                }
            } catch (_: Throwable) {
                ui.post { if (dafGen.get() == myGen) statusLbl.text = "خطا در دسترسی به میکروفون." }
            } finally {
                if (dafGen.get() == myGen) dafRunning.set(false)
                ring.fill(0); chunk.fill(0); out.fill(0)
                try { rec?.stop() } catch (_: RuntimeException) { }
                try { rec?.release() } catch (_: RuntimeException) { }
                try { trk?.stop() } catch (_: RuntimeException) { }
                try { trk?.release() } catch (_: RuntimeException) { }
                ui.post { if (dafGen.get() == myGen) toggleBtn.text = "🎧 شروع شنیدن صدای خودم" }
            }
        }
    }

    private fun showVoiceMeterDialog(ctx: Context, theme: Theme, settingsProvider: () -> JSONObject) {
        stopAll()
        ReadService.stop()
        val box = LinearLayout(ctx).apply {
            theme.rtl(this); orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(16), theme.dp(12), theme.dp(16), theme.dp(12))
        }
        val targetDb = settingsProvider().optDouble("voiceTarget", -26.0).coerceIn(-55.0, -5.0)
        val loudBar = ProgressBar(ctx, null, android.R.attr.progressBarStyleHorizontal).apply { max = 100; progress = 0 }
        val loudLbl = theme.label(ctx, "بلندی صدا: —", 15f, boldText = true).apply { gravity = Gravity.CENTER }
        val pitchLbl = theme.label(ctx, "زیر و بمی (فرکانس): —", 15f, boldText = true).apply {
            gravity = Gravity.CENTER
            setPadding(0, theme.dp(6), 0, theme.dp(6))
        }
        val summaryLbl = theme.label(ctx, "دکمه‌ی شروع را بزنید و با صدای عادی یک جمله بخوانید.", 13f, muted = true).apply {
            setPadding(0, theme.dp(6), 0, theme.dp(10))
        }
        lateinit var startBtn: android.widget.Button
        startBtn = theme.button(ctx, "▶ شروع سنجش صدا", primary = true) {
            if (meterRunning.get()) {
                meterGen.incrementAndGet()
                meterRunning.set(false)
            } else {
                startVoiceMeterLoop(targetDb, loudBar, loudLbl, pitchLbl, summaryLbl, startBtn)
            }
        }
        box.addView(loudLbl)
        box.addView(loudBar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = theme.dp(6); bottomMargin = theme.dp(8) })
        box.addView(pitchLbl)
        box.addView(summaryLbl)
        box.addView(startBtn)

        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("بلندی و زیر و بمی صدا")
                .setView(box)
                .setNegativeButton("بستن") { _, _ -> stopAll() },
            onDismiss = { stopAll() },
        )
    }

    private fun yinPitch(x: FloatArray, sr: Int): Double {
        val half = x.size / 2
        val minTau = sr / 500
        val maxTau = min(half - 1, sr / 60)
        if (maxTau <= minTau + 2) return 0.0
        val d = FloatArray(maxTau + 2)
        for (tau in 1..maxTau + 1) {
            var s = 0f
            for (i in 0 until half) {
                val v = x[i] - x[i + tau]
                s += v * v
            }
            d[tau] = s
        }
        var run = 0f
        d[0] = 1f
        for (tau in 1..maxTau + 1) {
            run += d[tau]
            d[tau] = if (run > 0f) d[tau] * tau / run else 1f
        }
        var tau = minTau
        while (tau <= maxTau) {
            if (d[tau] < 0.15f) {
                while (tau < maxTau && d[tau + 1] < d[tau]) tau++
                val a = d[tau - 1]
                val b = d[tau]
                val c = d[tau + 1]
                val den = a - 2f * b + c
                val refined = if (den != 0f) tau + 0.5 * (a - c) / den else tau.toDouble()
                return if (refined > 0.0) sr / refined else 0.0
            }
            tau++
        }
        return 0.0
    }

    private fun startVoiceMeterLoop(
        targetDb: Double,
        loudBar: ProgressBar,
        loudLbl: android.widget.TextView,
        pitchLbl: android.widget.TextView,
        summaryLbl: android.widget.TextView,
        startBtn: android.widget.Button,
    ) {
        val myGen = meterGen.incrementAndGet()
        meterRunning.set(true)
        startBtn.text = "■ توقف"
        summaryLbl.text = "در حال گوش دادن…"
        audioExec.execute {
            if (meterGen.get() != myGen || !meterRunning.get()) return@execute
            val sr = 16_000
            val frameLen = 1024 // 64 ms
            val minRec = AudioRecord.getMinBufferSize(sr, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT).coerceAtLeast(frameLen * 4)
            var rec: AudioRecord? = null
            val raw = ShortArray(frameLen)
            val flt = FloatArray(frameLen)
            val f0s = ArrayList<Double>()
            var voicedCount = 0
            var inGoal = 0
            var louder = 0
            var floor = -60.0
            try {
                rec = AudioRecord.Builder()
                    .setAudioSource(MediaRecorder.AudioSource.MIC)
                    .setAudioFormat(AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(sr).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build())
                    .setBufferSizeInBytes(minRec)
                    .build()
                if (rec.state != AudioRecord.STATE_INITIALIZED) {
                    ui.post { if (meterGen.get() == myGen) summaryLbl.text = "میکروفون در دسترس نیست." }
                    return@execute
                }
                rec.startRecording()
                while (meterGen.get() == myGen && meterRunning.get() && !Server.isLocked()) {
                    val n = rec.read(raw, 0, raw.size)
                    if (n <= 0) break
                    var e = 0.0
                    for (i in 0 until n) {
                        val v = raw[i] / 32768f
                        flt[i] = v
                        e += v * v
                    }
                    val rms = sqrt(e / max(1, n))
                    val db = max(-80.0, 20.0 * log10(rms + 1e-6))
                    floor = if (db < floor) db else floor + 0.03
                    val voiced = db > max(floor + 10.0, -56.0)
                    val f0 = if (voiced) yinPitch(flt, sr) else 0.0
                    if (voiced) {
                        voicedCount++
                        if (f0 in 60.0..500.0) f0s.add(f0)
                        if (db > targetDb + 6.0) louder++
                        else if (db >= targetDb - 6.0) inGoal++
                    }
                    val pct = (((db + 60.0) / 60.0) * 100.0).roundToInt().coerceIn(0, 100)
                    val zone = when {
                        !voiced -> "ساکت"
                        db < targetDb - 6.0 -> "آهسته‌تر از هدف — کمی بلندتر"
                        db > targetDb + 6.0 -> "بلندتر از هدف"
                        else -> "خوب، در اندازه‌ی هدف"
                    }
                    ui.post {
                        if (meterGen.get() == myGen) {
                            loudBar.progress = pct
                            loudLbl.text = "بلندی: $zone"
                            pitchLbl.text = if (f0 >= 60.0) "زیر و بمی: ${Theme.faDigits(f0.roundToInt())} هرتز" else "زیر و بمی: —"
                        }
                    }
                }
            } catch (_: Throwable) {
                ui.post { if (meterGen.get() == myGen) summaryLbl.text = "خطا در دسترسی به میکروفون." }
            } finally {
                if (meterGen.get() == myGen) meterRunning.set(false)
                raw.fill(0); flt.fill(0f)
                try { rec?.stop() } catch (_: RuntimeException) { }
                try { rec?.release() } catch (_: RuntimeException) { }
                val secs = (voicedCount * frameLen) / sr.toDouble()
                val summary = if (secs < 0.8) {
                    "صدایی شنیده نشد. نزدیک‌تر به گوشی صحبت کنید."
                } else {
                    val sb = StringBuilder()
                    sb.append("${Theme.faDigits(secs.roundToInt().coerceAtLeast(1))} ثانیه صدا. ")
                    if (f0s.size >= 8) {
                        f0s.sort()
                        val med = f0s[f0s.size / 2].roundToInt()
                        val lo = f0s[(f0s.size * 0.1).toInt()].roundToInt()
                        val hi = f0s[((f0s.size - 1) * 0.9).toInt()].roundToInt()
                        sb.append("زیر و بمی میانه ${Theme.faDigits(med)} هرتز (بین ${Theme.faDigits(lo)} و ${Theme.faDigits(hi)}). ")
                    }
                    val pctGoal = ((inGoal * 100.0) / max(1, voicedCount)).roundToInt()
                    val pctLoud = ((louder * 100.0) / max(1, voicedCount)).roundToInt()
                    sb.append("${Theme.faDigits(pctGoal)}٪ در اندازه‌ی هدف، ${Theme.faDigits(pctLoud)}٪ بلندتر.")
                    sb.toString()
                }
                ui.post {
                    if (meterGen.get() == myGen) {
                        startBtn.text = "▶ شروع سنجش صدا"
                        loudBar.progress = 0
                        summaryLbl.text = summary
                    }
                }
            }
        }
    }
}
