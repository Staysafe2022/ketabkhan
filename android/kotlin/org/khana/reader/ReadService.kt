package org.khana.reader

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.media.session.MediaSession
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.net.URLEncoder
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Collections
import java.util.Locale
import java.util.TreeSet
import java.util.UUID
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.Callable
import java.util.concurrent.CancellationException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedDeque
import java.util.concurrent.CountDownLatch
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.Future
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import org.json.JSONArray
import org.json.JSONObject

/** Offline native playback: the same player owns reading with the display on or off. Never exported. */
internal class ReadService : Service() {
    private val ui = Handler(Looper.getMainLooper())
    private val stateLock = Any()
    @Volatile private var run: Run? = null
    // (the number Android gave the last start received here)
    private var startReceived = 0
    private var wake: PowerManager.WakeLock? = null
    private lateinit var focus: AudioFocusRequest
    private lateinit var media: MediaSession
    private lateinit var manager: AudioManager
    private var noisy: BroadcastReceiver? = null
    private var resumeOnFocusGain = false

    private fun setDuck(scale: Float) {
        duckScale = scale
        applyVolume(run)
    }

    /** Where the chosen step leads from here (page, para, start and the step's unit), or null when there is nowhere to go. */
    private class Target(val page: Int, val para: Int, val start: Int, val unit: Int)

    private fun stepTarget(r: Run, dir: Int, page: Int, para: Int, start: Int, elapsed: Double, pages: Int): Target? {
        var unit = stepUnit()
        val early = start == 0 && elapsed <= 2.5
        if (unit == -3) {
            val list = json("/api/chapters", "doc=" + encoded(r.request.getString("doc"))).optJSONArray("chapters")
            val at = TreeSet<Int>()
            for (k in 0 until (list?.length() ?: 0)) {
                val n = list!!.getJSONObject(k).optInt("page")
                if (n in 1..pages) at.add(n)
            }
            if (at.size >= 2) {
                val to = if (dir > 0) at.higher(page) else {
                    val cur = at.floor(page)
                    if (cur != null && (cur < page || para > 0 || !early)) cur else at.lower(page)
                }
                return to?.let { Target(it, 0, 0, unit) }
            }
            unit = -2 // (no chapters found: a page)
        }
        if (unit == -2) {
            val to = if (dir > 0) page + 1 else if (para == 0 && early) page - 1 else page
            return if (to in 1..pages) Target(to, 0, 0, unit) else if (dir < 0) Target(1, 0, 0, unit) else null
        }
        if (unit == -1) {
            if (dir < 0 && !early) return Target(page, para, 0, unit)
            var n = page
            var p = para + dir
            var here = sentencesOf(r.request, n)
            var guard = 0
            while (guard < 40 && here != null) {
                guard++
                if (p < 0) {
                    if (n <= 1) return Target(1, 0, 0, unit)
                    here = sentencesOf(r.request, --n) ?: return null
                    p = here.size - 1
                    continue
                }
                if (p >= here.size) {
                    if (n >= pages) return null
                    here = sentencesOf(r.request, ++n)
                    p = 0
                    continue
                }
                if (here[p].any { letters(it.text) > 0 }) return Target(n, p, 0, unit)
                p += dir
            }
            return null
        }
        // seconds: reckoned from the length of the sentences at the reading's speed (about 13 letters a second)
        val rate = 13 * max(0.3, r.request.optDouble("speed", 1.0))
        val times = r.request.optInt("repeatTimes", 1).coerceIn(1, 5)
        val rest = r.request.optDouble("repeatPause", 2.0)
        fun seconds(text: String): Double {
            val once = letters(text) / rate
            return if (times == 1) once + 0.35 else times * (once + if (rest < 0) once else rest) + 0.35
        }
        var left = unit.toDouble()
        var n = page
        var here = sentencesOf(r.request, n) ?: return null
        if (para >= here.size) return null
        var p = para
        val own = here[p]
        var idx = sentenceAt(own, start)
        if (dir < 0) left -= elapsed else if (own.isNotEmpty()) left -= max(0.0, letters(own[idx].text) / rate - elapsed)
        repeat(4000) {
            idx += dir
            while (idx < 0 || idx >= here[p].size) {
                p += dir
                if (p < 0 || p >= here.size) {
                    // (the next page that has a paragraph)
                    do {
                        n += dir
                        if (n < 1) return Target(1, 0, 0, unit)
                        if (n > pages || abs(n - page) > 12) return null
                        here = sentencesOf(r.request, n) ?: return null
                    } while (here.isEmpty())
                    p = if (dir > 0) 0 else here.size - 1
                }
                idx = if (dir > 0) 0 else here[p].size - 1
            }
            val s = here[p][idx]
            if (letters(s.text) == 0) return@repeat
            if (dir > 0 && left <= 0) return Target(n, p, s.start, unit)
            left -= seconds(s.text)
            if (dir < 0 && left <= 0) return Target(n, p, s.start, unit)
        }
        return null
    }

    private fun skipTo(dir: Int, by: String) {
        if (Server.isLocked()) {
            ui.post { forget(this); end() }
            return
        }
        val r = run
        if (r == null || r.cancelled) return
        val at = JSONObject(status())
        // (the closing «پایان متن.» has no place in the text: nothing to move from)
        if (!at.optBoolean("active") || at.optInt("para", -1) < 0) return
        val page = at.getInt("page")
        val para = at.getInt("para")
        val start = at.getInt("start")
        val pages = r.request.getInt("pages")
        val elapsed = at.optDouble("elapsed", 0.0)
        val here = sentencesOf(r.request, page)
        if (here == null || para >= here.size) return
        val own = here[para]
        val idx = sentenceAt(own, start)
        // (in the pause after a sentence «again» is that sentence, and «next» the one to come)
        val between = at.optBoolean("between") && own.isNotEmpty() && start <= own[idx].start
        var toPage = page
        var toPara = para
        var toStart = if (own.isEmpty()) 0 else own[idx].start
        var reason = if (dir > 0) "رفتن به جمله‌ی بعد…" else if (dir < 0) "رفتن به جمله‌ی قبل…" else "تکرار جمله…"
        if (by == "again") {
            toStart = 0
            reason = "خواندن دوباره‌ی این بند…"
        } else if (by == "step" && dir != 0) {
            val to = stepTarget(r, dir, page, para, start, elapsed, pages) ?: return
            toPage = to.page
            toPara = to.para
            toStart = to.start
            val what = when (to.unit) { -1 -> "یک بند"; -2 -> "یک صفحه"; -3 -> "یک فصل"; else -> Widget.digits(to.unit) + " ثانیه" }
            reason = if (dir > 0) "رفتن $what به جلو…" else "برگشت $what به عقب…"
        } else if (dir > 0) {
            var found = between || idx + 1 < own.size
            if (found && !between) toStart = own[idx + 1].start
            // on to the next paragraph holding a sentence, then the following pages (a few: blank pages and pictures are passed over)
            for (p in para + 1 until here.size) if (!found && here[p].isNotEmpty()) {
                toPara = p
                toStart = here[p][0].start
                found = true
            }
            for (n in page + 1..min(pages, page + 4)) {
                if (found) break
                val next = sentencesOf(r.request, n) ?: return
                val p = next.indexOfFirst { it.isNotEmpty() }
                if (p >= 0) {
                    toPage = n
                    toPara = p
                    toStart = next[p][0].start
                    found = true
                }
            }
            if (!found) return
        } else if (between || (dir < 0 && own.isNotEmpty() && start <= own[idx].start && elapsed <= 2.0)) {
            // (like a music player: a press near the start of a sentence goes back one; later in it, it says this one again first)
            var found = idx > 0
            if (found) toStart = own[idx - 1].start
            for (p in para - 1 downTo 0) if (!found && here[p].isNotEmpty()) {
                toPara = p
                toStart = here[p].last().start
                found = true
            }
            for (n in page - 1 downTo max(1, page - 4)) {
                if (found) break
                val before = sentencesOf(r.request, n) ?: return
                val p = before.indexOfLast { it.isNotEmpty() }
                if (p >= 0) {
                    toPage = n
                    toPara = p
                    toStart = before[p].last().start
                    found = true
                }
            }
            // (at the very beginning of the book: says the first sentence again)
        }
        val readAhead = r.request.optString("readAhead", "now")
        val q = JSONObject(r.request.toString()).put("page", toPage).put("para", toPara).put("start", toStart)
            // (a step moves at once: it does not wait for the whole page again)
            .put("readAhead", if (readAhead == "page") "now" else readAhead)
            .put("exact", false).put("reason", reason)
        val done = CountDownLatch(1)
        ui.post {
            try {
                // (only if no other reading has taken over, or the book been closed, in the meantime)
                if (run === r && !r.cancelled) {
                    begin(q)
                    if (run != null) remember(q, toPage, toPara, toStart)
                }
            } finally {
                done.countDown()
            }
        }
        // (a quick second press starts from where the first one went, not from where the voice still was)
        done.await(3, TimeUnit.SECONDS)
    }

    /** One sentence's place in the sound written to the speaker, in frames. */
    private class Span(val startFrame: Long, val endFrame: Long, val page: Int, val para: Int, val start: Int, val end: Int, val duration: Double, val gap: Double, val voice: String = "", val rest: Boolean = false)

    /** One piece's sound; or, without one, a mark: the end of a page or of the book. */
    private class Sound(val page: Int = 0, val para: Int = 0, val start: Int = 0, val end: Int = 0, val gap: Double = 0.0, val duration: Double = 0.0,
                        var pcm: ByteArray? = null, val endOfPage: Boolean = false, val endOfBook: Boolean = false, val voice: String = "", val rest: Boolean = false) {
        var cacheOffset = 0L
        var cacheLength = 0
        val seconds: Double get() = duration + gap

        fun wipe() {
            pcm?.fill(0)
            pcm = null
        }
    }

    private class Run(val request: JSONObject) {
        val id: String = UUID.randomUUID().toString()
        // 2 workers match the 2 mobile ONNX slots cleanly — avoids thrashing big/mid cores to 80C+
        val workers = Executors.newFixedThreadPool(2)!!
        // Buffer up to 96 upcoming clauses/sentences ahead (bounded to a few minutes of audio).
        // In rolling mode the feeder keeps synthesizing after the short starting runway while
        // audio plays, so upcoming clauses can be ready before playback reaches them.
        val queue = ArrayBlockingQueue<Future<Sound?>>(96)
        val spans = ConcurrentLinkedDeque<Span>()
        val pending: MutableList<Future<Sound?>> = Collections.synchronizedList(ArrayList())
        @Volatile var cancelled = false
        @Volatile var paused = false
        @Volatile var bufferPaused = false
        // (finishing: a new reading has taken over, but the sentence being heard is said to its end first; previous: that reading)
        @Volatile var finishing = false
        @Volatile var previous: Run? = null
        @Volatile var page = request.optInt("page", 1)
        @Volatile var para = request.optInt("para", -1)
        @Volatile var start = request.optInt("start")
        @Volatile var end = start
        @Volatile var duration = 0.0
        @Volatile var gap = 0.0
        @Volatile var baseFrame = 0L
        @Volatile var writtenFrames = 0L
        // (how often, and for how long in all, the voice had to wait for its next sentence: the measure of a smooth reading)
        val stalls = AtomicInteger()
        val stalled = AtomicLong()
        val startReason: String = request.optString("reason", "").trim().ifEmpty { "در حال آماده‌سازی صدا…" }
        @Volatile var phase = "starting"
        @Volatile var waitReason = startReason
        @Volatile var pauseReason = ""
        @Volatile var waitProgress = -1
        @Volatile var needPicturePage = 0
        @Volatile var cacheFile: File? = null
        // («اول کل صفحه آماده شود»: the page whose sound is being made before any of it is heard, 0 when none; how far, in %)
        @Volatile var gatherPage = 0
        @Volatile var gathered = 0
        // letters before each paragraph of a page, and in all: to say how much of it is ready
        val pageLetters = ConcurrentHashMap<Int, IntArray>()
        @Volatile var failureMessage: String? = null
        @Volatile var track: AudioTrack? = null
        var feeder: Thread? = null
        var player: Thread? = null
        // (this reading's number: the core drops a sentence of an older reading, so a new voice or place does not wait behind it)
        val gen = nextGen()

        /** The place of a sound that is being heard, or about to be. */
        fun at(s: Sound) {
            page = s.page
            para = s.para
            start = s.start
            end = s.end
        }

        // the last sounds: a speaker told to stop says them to their end, but answers 0 when asked how far it is
        @Volatile private var headAtStop = 0L
        @Volatile private var stopAt = 0L

        /** How far the speaker is, in frames (Android counts them in 32 bits without a sign); null: no speaker, or it is gone. */
        fun head(): Long? = try {
            if (stopAt > 0) min(writtenFrames, headAtStop + (SystemClock.elapsedRealtime() - stopAt) * RATE / 1000)
            else track?.let { Integer.toUnsignedLong(it.playbackHeadPosition) }
        } catch (_: RuntimeException) {
            null
        }

        /** Nothing more comes: what is written is said to its end. */
        fun stopTrack(t: AudioTrack) {
            headAtStop = head() ?: writtenFrames
            stopAt = SystemClock.elapsedRealtime()
            t.stop()
        }

        /** The sentence being heard, or the one to come while it is still quiet before it (those after it are written up to three seconds
         *  ahead); the ones already heard are let go. */
        @Synchronized
        fun heard(): Span {
            val head = head() ?: baseFrame
            while (spans.size > 1) {
                val first = spans.peekFirst()
                if (first == null || head < first.endFrame) break
                spans.pollFirst()
            }
            return spans.peekFirst() ?: Span(baseFrame, 0, page, para, start, end, duration, gap)
        }

        /** Seconds of sound written to the speaker and not heard yet. */
        fun trackSecondsAhead(): Double = head()?.let { max(0.0, (writtenFrames - it) / RATE.toDouble()) } ?: 0.0

        /** The same, with what is made and waits in the queue. */
        fun bufferedSeconds(): Double {
            var secs = trackSecondsAhead()
            for (f in queue) {
                if (!f.isDone || f.isCancelled) continue
                try {
                    f.get(0, TimeUnit.MILLISECONDS)?.let { secs += it.seconds }
                } catch (_: Exception) { }
            }
            return secs
        }

        /** What is ahead of the voice, as the feeder and the workers reckon it. */
        fun ahead(): Double = bufferedSeconds()

        fun pauseTrackBeforeUnderrun() {
            val t = track
            if (t == null || cancelled || paused || bufferPaused || trackSecondsAhead() > 0.12) return
            try {
                if (t.playState == AudioTrack.PLAYSTATE_PLAYING) {
                    t.pause()
                    bufferPaused = true
                }
            } catch (_: RuntimeException) { }
        }

        fun resumeTrackWithBuffer(endOfBook: Boolean) {
            val t = track
            if (t == null || !bufferPaused || paused || (!endOfBook && trackSecondsAhead() < 0.25)) return
            try {
                t.play()
                bufferPaused = false
            } catch (_: RuntimeException) { }
        }
    }

    override fun onCreate() {
        super.onCreate()
        live = this
        val dir = cacheDir
        NAV.execute {
            dir.listFiles { _, name -> name.startsWith("khana-read-") && name.endsWith(".pcm") }?.forEach { AudioDecode.wipeAndDelete(it) }
        }
        val channel = NotificationChannel(CHANNEL, "خواندن متن", NotificationManager.IMPORTANCE_LOW)
        channel.lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        channel.setShowBadge(false)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        manager = getSystemService(AudioManager::class.java)
        focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(attributes())
            .setWillPauseWhenDucked(false)
            .setOnAudioFocusChangeListener({ change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> setDuck(0.25f)
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                        val cur = run
                        if (cur != null && !cur.cancelled && !cur.paused) {
                            resumeOnFocusGain = true
                            setPaused(true, "به‌علت تماس یا پیام کوتاه مکث شد؛ پس از پایان ادامه می‌یابد.", false)
                        }
                    }
                    AudioManager.AUDIOFOCUS_GAIN -> {
                        setDuck(1f)
                        if (resumeOnFocusGain) {
                            resumeOnFocusGain = false
                            setPaused(false)
                        }
                    }
                    AudioManager.AUDIOFOCUS_LOSS -> {
                        resumeOnFocusGain = false
                        setDuck(1f)
                        setPaused(true, "به‌علت پخش صدا از برنامه‌ی دیگر مکث شد.")
                    }
                }
            }, ui).build()
        media = Media.session(this)
        goForeground()
        wake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "khana:reading")
            .also { it.setReferenceCounted(false) } // (let go from two threads at once: once is enough)
        val unplugged = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                setPaused(true, "به‌علت قطع شدن هدفون یا بلندگو مکث شد.")
            }
        }
        noisy = unplugged
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY), RECEIVER_NOT_EXPORTED)
        else registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
        ui.post(lease)
        ui.postDelayed(guardTick, 2000L)
    }

    /** Enforces App Lock even while reading is paused so playback cannot resume or keep state after timeout. */
    private val guardTick = object : Runnable {
        override fun run() {
            if (live !== this@ReadService) return
            NAV.execute {
                if (live === this@ReadService && Server.isLocked()) {
                    ui.post {
                        if (live === this@ReadService) {
                            forget(this@ReadService)
                            end()
                        }
                    }
                }
            }
            ui.postDelayed(this, 2000L)
        }
    }

    private fun attributes(): AudioAttributes {
        val b = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        if (Build.VERSION.SDK_INT >= 29) b.setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_NONE)
        return b.build()
    }

    /** The wake lock ends by itself after an hour; renewed every half hour while the voice speaks. */
    private val lease = object : Runnable {
        override fun run() {
            val r = this@ReadService.run
            if (r != null && !r.cancelled && !r.paused) {
                letWake()
                wake?.acquire(WAKE_MS)
            }
            ui.postDelayed(this, WAKE_MS / 2)
        }
    }

    private fun letWake() {
        wake?.let { if (it.isHeld) it.release() }
    }

    private fun notification(paused: Boolean): Notification {
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE)
        val toggle = PendingIntent.getService(this, 10, Intent(this, ReadService::class.java).setAction(if (paused) "resume" else "pause"), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val stop = PendingIntent.getService(this, 11, Intent(this, ReadService::class.java).setAction("stop"), PendingIntent.FLAG_IMMUTABLE)
        val state = if (paused) "خواندن مکث شده" else "در حال خواندن"
        val publicVersion = Notification.Builder(this, CHANNEL).setSmallIcon(android.R.drawable.ic_media_play).setContentTitle("کتاب‌خوان").setContentText(state).build()
        return Notification.Builder(this, CHANNEL).setSmallIcon(android.R.drawable.ic_media_play).setContentTitle("کتاب‌خوان")
            .setContentText(state).setContentIntent(open).setOngoing(!paused)
            .setVisibility(Notification.VISIBILITY_PRIVATE).setPublicVersion(publicVersion)
            .addAction(Notification.Action.Builder(Icon.createWithResource(this, if (paused) android.R.drawable.ic_media_play else android.R.drawable.ic_media_pause), if (paused) "ادامه" else "مکث", toggle).build())
            .addAction(Notification.Action.Builder(Icon.createWithResource(this, android.R.drawable.ic_menu_close_clear_cancel), "توقف", stop).build())
            .setStyle(Notification.MediaStyle().setMediaSession(media.sessionToken).setShowActionsInCompactView(0, 1)).build()
    }

    private fun setPaused(paused: Boolean, reason: String = if (paused) "خواندن مکث شد." else "", abandonFocus: Boolean = true): Boolean {
        val r = run
        if (r == null || r.cancelled) return false
        if (abandonFocus) resumeOnFocusGain = false
        if (!paused) {
            try {
                if (json("/api/lock_status", "").optBoolean("locked", true)) {
                    lastStopReason = "برنامه قفل شد و خواندن متوقف گردید."
                    forget(this)
                    end()
                    return false
                }
            } catch (_: Exception) {
                forget(this)
                end()
                return false
            }
            if (manager.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return false
        }
        r.paused = paused
        r.pauseReason = if (paused) reason else ""
        try {
            r.track?.let { if (paused) it.pause() else if (!r.bufferPaused) it.play() }
        } catch (_: RuntimeException) { }
        if (paused) {
            letWake()
            if (abandonFocus) manager.abandonAudioFocusRequest(focus)
        } else wake?.let { if (!it.isHeld) it.acquire(WAKE_MS) }
        Media.show(true, paused, r.page)
        Widget.refresh(this)
        getSystemService(NotificationManager::class.java).notify(2, notification(paused))
        return true
    }

    /** Asks the core for one piece's sound, in the queue's order. */
    private fun submit(r: Run, text: String, page: Int, para: Int, piece: SpeechPieces.Piece?, gap: Double, quick: Boolean, near: Pair<String, String>? = null, voice: String? = null, again: Said? = null) {
        if (r.cancelled) throw InterruptedException()
        val order = ORDER.incrementAndGet()
        // (its sound, for the times after the first; null when it could not be made)
        val kept = again?.let { CompletableFuture<ByteArray?>() }
        val speaker = voice ?: r.request.getString("voice")
        if (again != null && kept != null) again.parts.add(Said.Part(piece, gap, speaker, kept))
        val make = Callable<Sound?> {
            if (r.cancelled) throw InterruptedException()
            val speed = r.request.optDouble("speed", 1.0)
            val body = JSONObject().put("text", text).put("voice", speaker).put("speed", speed).put("gen", r.gen).put("order", order)
            if (near != null) body.put("before", near.first).put("after", near.second)
            if (quick || r.ahead() < 18.0 * max(1.0, speed)) body.put("quick", true)
            var first: Exception? = null
            // (a failure, or an empty sound, is asked for once more; an empty sound twice: nothing to say in this piece)
            for (last in listOf(false, true)) {
                if (r.cancelled) break
                val request = Native.utf8(body.toString())
                var reply: Native.Reply? = null
                try {
                    reply = try { call("POST", "/api/tts", "", request) } finally { request.fill(0) }
                    if (r.cancelled) break
                    if (reply.body.size != 44) {
                        kept?.complete(reply.body.copyOf())
                        return@Callable sound(reply.body, page, para, piece, gap, speaker)
                    }
                    if (last) return@Callable null
                } catch (e: Exception) {
                    if (e is InterruptedException) throw e
                    if (last) {
                        first?.let { e.addSuppressed(it) }
                        throw e
                    }
                    first = e
                } finally {
                    reply?.body?.fill(0)
                }
            }
            throw InterruptedException()
        }
        val future: Future<Sound?> = r.workers.submit(if (kept == null) make else Callable { try { make.call() } finally { kept.complete(null) } })
        enqueue(r, future)
    }

    private fun enqueue(r: Run, future: Future<Sound?>) {
        r.pending.add(future)
        while (!r.cancelled && !r.queue.offer(future, 200, TimeUnit.MILLISECONDS)) { /* wait for space in queue */ }
        if (r.cancelled) {
            future.cancel(true)
            throw InterruptedException()
        }
    }

    /** The pieces of one sentence that is said several times. */
    private class Said {
        class Part(val piece: SpeechPieces.Piece?, val gap: Double, val voice: String, val wav: CompletableFuture<ByteArray?>)
        val parts = ArrayList<Part>()
    }

    /** The rest after a sentence and the times after the first, from the sound made for the first (the core is not asked again).
     *  rest: in seconds, or less than 0: as long as the sentence. */
    private fun repeatSentence(r: Run, said: Said, page: Int, para: Int, times: Int, rest: Double) {
        if (said.parts.isEmpty()) return
        val all = CompletableFuture.allOf(*said.parts.map { it.wav }.toTypedArray())
        val last = said.parts.last().piece
        val deps = ArrayList<CompletableFuture<*>>()
        deps.add(all)
        try {
            for (time in 1..times) {
                if (time > 1) said.parts.forEachIndexed { k, part ->
                    val f = part.wav.thenApply { wav -> wav?.let { sound(it, page, para, part.piece, if (k == 0) 0.05 else part.gap, part.voice) } }
                    deps.add(f)
                    enqueue(r, f)
                }
                val pause = all.thenApply {
                    val seconds = if (rest >= 0) rest else said.parts.sumOf { part -> part.gap + (part.wav.join()?.let { (it.size - 44) / (2.0 * RATE) } ?: 0.0) }
                    // (the sentence stays the one that is shown)
                    if (seconds <= 0) null else Sound(page, para, last?.start ?: 0, last?.end ?: 0, 0.0, seconds, ByteArray((RATE * seconds).toInt() * 2), voice = said.parts.last().voice, rest = true)
                }
                deps.add(pause)
                enqueue(r, pause)
            }
        } finally {
            CompletableFuture.allOf(*deps.toTypedArray()).whenComplete { _, _ ->
                said.parts.forEach { part -> part.wav.getNow(null)?.fill(0) }
            }
        }
    }

    /** The core's answer (a WAV) as a piece's sound, its silence before it. */
    private fun sound(wav: ByteArray, page: Int, para: Int, piece: SpeechPieces.Piece?, gap: Double, voice: String): Sound {
        if (wav.size < 44) throw Exception("Invalid speech output")
        val h = ByteBuffer.wrap(wav).order(ByteOrder.LITTLE_ENDIAN)
        if (h.getInt(24) != RATE || h.getShort(22).toInt() != 1 || h.getShort(34).toInt() != 16 || (wav.size - 44) % 2 != 0) throw Exception("Invalid speech format")
        val silence = (RATE * gap).toInt() * 2
        val pcm = ByteArray(silence + wav.size - 44)
        wav.copyInto(pcm, silence, 44)
        return Sound(page, para, piece?.start ?: 0, piece?.end ?: 0, gap, (wav.size - 44) / (2.0 * RATE), pcm, voice = voice)
    }

    /** Puts a mark (the end of a page or of the book) in the queue. */
    private fun mark(r: Run, s: Sound) {
        val f = FutureTask<Sound?> { s }
        f.run()
        while (!r.cancelled && !r.queue.offer(f, 200, TimeUnit.MILLISECONDS)) { /* wait for space in queue */ }
    }

    /** Who says what on a page (src/speakers.rs), for each paragraph. Where it cannot be had the narrator reads it all. */
    private fun speakers(q: JSONObject, page: Int, texts: List<String>): List<List<SpeechPieces.Line>>? = try {
        val body = Native.utf8(JSONObject().put("paras", JSONArray(texts)).put("voice", q.getString("voice")).toString())
        val reply = try { call("POST", "/api/speakers", pageQuery(q, page), body) } finally { body.fill(0) }
        val spans = try { JSONObject(Native.text(reply.body)) } finally { reply.body.fill(0) }.getJSONArray("spans")
        val lines = List(texts.size) { ArrayList<SpeechPieces.Line>() }
        for (i in 0 until spans.length()) {
            val s = spans.getJSONArray(i)
            lines[s.getInt(0)].add(SpeechPieces.Line(s.getInt(1), s.getInt(2), s.getString(3)))
        }
        lines
    } catch (e: InterruptedException) {
        throw e
    } catch (_: Exception) {
        null
    }

    private fun feed(r: Run) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND)
        try {
            val q = r.request
            val translating = q.optBoolean("tr")
            val first = q.getInt("page")
            val pages = q.getInt("pages")
            val firstPara = q.optInt("para")
            val offset = q.optInt("start")
            val exact = q.optBoolean("exact")
            val eachPage = q.optBoolean("eachPage")
            // (for someone learning Persian: each sentence several times, with a rest after each)
            val times = q.optInt("repeatTimes", 1).coerceIn(1, 5)
            val rest = q.optDouble("repeatPause", 2.0).coerceIn(-1.0, 30.0)
            val pauseScale = when (q.optString("sentencePause", "normal")) { "none" -> 0.0; "short" -> 0.45; "long" -> 1.45; "xlong" -> 2.6; else -> 1.0 }
            var beginning = true
            var pieceIndex = 0
            var afterTitle = false
            var prevText = ""
            var lastPage = first - 1
            for (page in first..pages) {
                if (r.cancelled) break
                if (page > first && translating) {
                    while (!r.cancelled && r.pending.size > 4 && r.ahead() < 8.0) Thread.sleep(150)
                }
                var fedPara = if (page == first) firstPara else 0
                var pageDone = false
                var scanWait = 0
                while (!pageDone && !r.cancelled) {
                    if (beginning) {
                        r.phase = "loading_page"
                        r.waitReason = if (translating) "در حال بارگذاری و ترجمه‌ی آفلاین بند اول…" else r.startReason
                    }
                    val result = json("/api/page", pageQuery(q, page))
                    if (result.optBoolean("needsPicture")) {
                        r.needPicturePage = page
                        MainActivity.drawPages(MainActivity.READING, true)
                        if (beginning || r.page >= page || r.ahead() < 1.5) {
                            if (++scanWait > 160) {
                                // Skip an unprepared scanned page instead of terminating the whole reading session.
                                r.needPicturePage = 0
                                break
                            }
                            r.phase = "loading_page"
                            r.waitReason = "در حال تشخیص متن صفحه‌ی اسکن‌شده…"
                        }
                        Thread.sleep(250)
                        continue
                    }
                    r.needPicturePage = 0
                    MainActivity.drawPages(MainActivity.READING, false)
                    val paras = result.getJSONArray("paragraphs")
                    val ready = paras.length()
                    val texts = List(ready) { paras.getString(it) }
                    pageDone = !translating || result.optBoolean("done", true)
                    if (pageDone && eachPage) {
                        val letters = IntArray(ready + 1)
                        for (p in 0 until ready) letters[p + 1] = letters[p] + paras.getString(p).length
                        r.pageLetters[page] = letters
                    }
                    if (!pageDone && ready <= fedPara) {
                        if (beginning || r.bufferedSeconds() < 1.0) {
                            val total = result.optInt("total", ready)
                            r.phase = "loading_page"
                            r.waitProgress = if (total > 0) min(99, ready * 100 / total) else -1
                            r.waitReason = if (total > 0) "در حال ترجمه‌ی آفلاین صفحه… ($ready از $total بند)" else "در حال بارگذاری مدل و ترجمه‌ی آفلاین صفحه…"
                        }
                        Thread.sleep(120)
                        continue
                    }
                    val cast = if (q.optBoolean("cast") && fedPara < ready) speakers(q, page, texts) else null
                    for (p in fedPara until ready) {
                        if (r.cancelled) break
                        var paragraphStart = true
                        val text = paras.getString(p)
                        val title = isTitleLine(text)
                        val here = page == first && p == firstPara
                        for (whole in SpeechPieces.split(text)) {
                            if (here && whole.end <= offset) continue
                            val target = if (exact && here && whole.start < offset) SpeechPieces.Piece(text, offset, whole.end) else whole
                            val parts = SpeechPieces.cast(text, target, cast?.get(p)).flatMap { s ->
                                SpeechPieces.clauses(text, s.piece, beginning, pieceIndex < 4).mapIndexed { k, c -> SpeechPieces.Said(c, s.voice, s.turn && k == 0) }
                            }
                            val said = if (times > 1) Said() else null
                            var repeated = false
                            try {
                                parts.forEachIndexed { k, s ->
                                    if (r.cancelled) return@forEachIndexed
                                    val piece = s.piece
                                    // (another one speaks inside the sentence: a little longer than at a comma)
                                    val gap = if (s.turn && !beginning && !paragraphStart) 0.3 * pauseScale else naturalPause(beginning, paragraphStart, title, afterTitle, k > 0, prevText, pauseScale)
                                    if (beginning) {
                                        r.phase = "synthesizing"
                                        r.waitProgress = -1
                                        r.waitReason = if (r.startReason == "در حال آماده‌سازی صدا…") "آماده‌سازی صدا…" else r.startReason
                                    }
                                    submit(r, piece.text, page, p, piece, gap, pieceIndex < 4, SpeechPieces.near(texts, p, piece.start, piece.end), s.voice, said)
                                    pieceIndex++
                                    prevText = piece.text
                                    beginning = false
                                    paragraphStart = false
                                    afterTitle = false
                                }
                                if (said != null && !r.cancelled) {
                                    repeated = true
                                    repeatSentence(r, said, page, p, times, rest)
                                }
                            } finally {
                                if (said != null && !repeated) {
                                    said.parts.forEach { part ->
                                        part.wav.whenComplete { wav, _ -> wav?.fill(0) }
                                    }
                                }
                            }
                        }
                        afterTitle = title
                        fedPara = p + 1
                    }
                    if (!pageDone && !r.cancelled) Thread.sleep(120)
                }
                if (eachPage || q.optString("readAhead", "now") != "now") mark(r, Sound(page = page, endOfPage = true))
                lastPage = page
                if (!q.optBoolean("autoNext", true)) break
            }
            if (!r.cancelled) {
                if (lastPage == pages && q.optBoolean("announceEnd", true)) submit(r, "پایان متن.", pages, -1, null, 0.9, false)
                mark(r, Sound(endOfBook = true))
            }
        } catch (_: InterruptedException) {
        } catch (_: Exception) {
            fail(r)
        } finally {
            MainActivity.drawPages(MainActivity.READING, false) // (a reading begun meanwhile asks again by itself)
        }
    }

    /** Takes the sounds of a whole page, up to its end or ten minutes of sound (about 30 MB), so that it is heard without waiting. */
    private fun gatherPage(r: Run, ready: ArrayDeque<Sound>, page: Int, initial: Boolean) {
        r.gatherPage = page
        r.gathered = 0
        try {
            var seconds = 0.0
            var from = -1
            while (!r.cancelled && seconds < 600) {
                val s = nextSound(r, initial) ?: return
                ready.addLast(s)
                if (s.endOfPage || s.endOfBook) return
                seconds += s.seconds
                val letters = r.pageLetters[s.page]
                if (letters != null && s.para >= 0 && s.para < letters.size - 1) {
                    if (from < 0) from = letters[s.para] + s.start
                    r.gathered = ((letters[s.para] + s.end - from) * 100 / max(1, letters.last() - from)).coerceIn(0, 99)
                }
                showGather(r, initial)
            }
        } finally {
            r.gatherPage = 0
        }
    }

    /** While the next sound is not there: the speaker is stopped before it runs dry, and the page is told why it waits. */
    private fun waiting(r: Run, initialBuffer: Boolean, reason: String?) {
        if (!initialBuffer) r.pauseTrackBeforeUnderrun()
        if (r.gatherPage > 0) showGather(r, initialBuffer)
        // (not while there is still something to be heard: a screen reader would say it into the voice)
        else if (!r.paused && (initialBuffer || r.trackSecondsAhead() < 0.4)) {
            r.phase = if (initialBuffer) "preparing_buffer" else "buffering"
            if (!initialBuffer) r.waitProgress = -1
            if (reason != null) r.waitReason = reason
        }
    }

    private fun nextSound(r: Run, initialBuffer: Boolean): Sound? {
        while (!r.cancelled) {
            val candidate = r.queue.poll(180, TimeUnit.MILLISECONDS)
            if (candidate == null) {
                waiting(r, initialBuffer, if (r.waitReason.isNotEmpty()) null
                    else if (r.request.optBoolean("tr")) "در حال آماده‌سازی ادامه‌ی متن…"
                    else if (initialBuffer) "در حال آماده‌سازی صدای شروع…" else "در حال آماده‌سازی جمله‌ی بعدی روی دستگاه…")
                continue
            }
            var sound: Sound? = null
            while (!r.cancelled) {
                try {
                    sound = candidate.get(180, TimeUnit.MILLISECONDS) // (null: nothing to say in this piece)
                    break
                } catch (_: TimeoutException) {
                    waiting(r, initialBuffer, if (initialBuffer) "در حال آماده‌سازی صدای شروع…" else "در حال آماده‌سازی جمله‌ی بعدی روی دستگاه…")
                } catch (e: Exception) {
                    if (e !is ExecutionException && e !is CancellationException) throw e
                    break
                }
            }
            r.pending.remove(candidate)
            if (r.cancelled) {
                sound?.wipe()
                return null
            }
            if (sound != null) return sound
        }
        return null
    }

    /** The sound of a whole reading, made before any of it is heard and kept in the app's private cache (the legacy «all»). */
    private inner class Prepared(val r: Run) {
        private val file: File
        private val data: RandomAccessFile
        private val sounds = ArrayList<Sound>()
        private var index = 0
        private var bytes = 0L
        private var endOfBook = false
        private val budget = min(4L * 1024 * 1024 * 1024, max(0L, cacheDir.usableSpace - 256L * 1024 * 1024))

        init {
            if (budget < 8L * 1024 * 1024) {
                r.failureMessage = "فضای خالی کافی برای آماده‌سازی صدا وجود ندارد. فضای خالی بیشتری فراهم کنید یا «شروع سریع» را انتخاب کنید."
                throw IOException("Insufficient private cache space")
            }
            file = File.createTempFile("khana-read-", ".pcm", cacheDir)
            r.cacheFile = file
            data = RandomAccessFile(file, "rw")
        }

        fun fill() {
            val firstPage = r.request.getInt("page")
            val targetPage = if (r.request.optBoolean("autoNext", true)) r.request.getInt("pages") else firstPage
            val pagesToPrepare = max(1, targetPage - firstPage + 1)
            r.phase = "preparing_pages"
            r.waitProgress = 0
            r.waitReason = "در حال آماده‌سازی صدا روی دستگاه… صفحه‌ی $firstPage از $targetPage"
            while (!r.cancelled) {
                val sound = nextSound(r, true) ?: break
                if (sound.endOfPage) {
                    r.page = sound.page
                    val donePages = (sound.page - firstPage + 1).coerceIn(0, pagesToPrepare)
                    r.waitProgress = min(99, max(if (donePages > 0) 1 else 0, donePages * 100 / pagesToPrepare))
                    r.waitReason = "در حال آماده‌سازی صدا: صفحه‌ی ${sound.page} از $targetPage…"
                    continue
                }
                if (sound.endOfBook) {
                    endOfBook = true
                    break
                }
                val pcm = sound.pcm
                if (pcm != null && pcm.isNotEmpty()) {
                    if (bytes + pcm.size > budget) {
                        r.failureMessage = "حجم صدای کل بخش از فضای موقت امن بیشتر شد. فضای آزاد بیشتری ایجاد کنید یا «شروع سریع» را انتخاب کنید."
                        sound.wipe()
                        throw IOException("Private audio cache limit reached")
                    }
                    data.seek(bytes)
                    data.write(pcm)
                    sound.cacheOffset = bytes
                    sound.cacheLength = pcm.size
                    bytes += pcm.size
                    sounds.add(sound)
                }
                sound.wipe()
            }
            if (r.cancelled) return
            data.fd.sync()
            r.waitProgress = 100
            r.waitReason = "آماده‌سازی تمام شد؛ خواندن شروع می‌شود…"
        }

        /** The next sound, read back; null: no more here. */
        fun next(): Sound? {
            if (index < sounds.size) {
                val s = sounds[index++]
                val pcm = ByteArray(s.cacheLength)
                s.pcm = pcm
                data.seek(s.cacheOffset)
                data.readFully(pcm)
                return s
            }
            if (!endOfBook) return null
            endOfBook = false
            return Sound(endOfBook = true)
        }

        fun close() {
            for (s in sounds) s.wipe()
            try { data.close() } catch (_: IOException) { }
            AudioDecode.wipeAndDelete(file)
        }
    }

    /** Waits until what is written has been heard, a pause meanwhile included; a speaker that stands still for two seconds is not
     *  waited for. last: nothing more comes. (A speaker told to stop can no longer be paused: a pause in a book's last three seconds
     *  ended the reading. So it is told only when it does not begin, because so little was written.) */
    private fun hearOut(r: Run, frames: Long, last: AudioTrack? = null) {
        var heard = -1L
        var moved = SystemClock.elapsedRealtime()
        var told = false
        while (!r.cancelled) {
            val head = r.head() ?: return
            if (head >= frames) return
            val now = SystemClock.elapsedRealtime()
            if (r.paused || head != heard) {
                heard = head
                moved = now
            } else if (now - moved > 2000) return
            else if (last != null && !told && now - moved > 500) {
                told = true
                try { r.stopTrack(last) } catch (_: RuntimeException) { return }
            }
            r.resumeTrackWithBuffer(true)
            Thread.sleep(30)
        }
    }

    /** The book was read to its end, and «فهرست شنیدن» has another after it. Only the reader page can open that one (its PDF reader is
     *  there), so the page is woken, also behind a dark screen, and this service stays meanwhile: from the background Android lets no
     *  new one begin. The page's start then takes over from this reading (see takeNext). */
    private fun awaitNext(r: Run) {
        if (!MainActivity.hasPage()) return
        r.waitProgress = -1
        r.waitReason = "در حال باز کردن کتاب بعدی فهرست…"
        r.phase = NEXT_BOOK
        var left = NEXT_WAIT_MS
        try {
            while (!r.cancelled && left > 0) {
                if (Server.isLocked()) break
                // (paused, by the sleep timer or a call: the next book waits as well)
                MainActivity.drawPages(MainActivity.NEXT_BOOK, !r.paused)
                Thread.sleep(200)
                if (!r.paused) left -= 200
            }
        } finally {
            MainActivity.drawPages(MainActivity.NEXT_BOOK, false)
        }
    }

    /** The next book is open: read on with it, in this same service. Paused meanwhile: it begins paused. */
    private fun takeNext(q: JSONObject) {
        val before = run
        if (before == null || before.cancelled) return
        val paused = before.paused
        val reason = before.pauseReason
        sleepUntilPage = 0 // (a chapter of the book before)
        begin(q)
        if (run == null) return
        remember(q, q.optInt("page", 1), q.optInt("para"), q.optInt("start"))
        if (paused) setPaused(true, reason)
    }

    private fun play(r: Run) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        var frames = 0L
        val ready = ArrayDeque<Sound>()
        var prepared: Prepared? = null
        try {
            r.previous?.player?.join(4500)
            r.previous = null

            val readAhead = r.request.optString("readAhead", "now")
            // "pages" is the rolling mode: build a short starting runway, then keep
            // synthesizing ahead while audio plays. Only the legacy "all" value waits
            // for the entire document before playback.
            if (readAhead == "all") {
                prepared = Prepared(r)
                prepared.fill()
            } else if (readAhead == "page") {
                r.phase = "preparing_pages"
                r.waitProgress = -1
                gatherPage(r, ready, r.request.getInt("page"), true)
            } else {
                // A short rolling runway gives synthesis time to catch up without making users wait
                // for the entire book. Once playback starts, the feeder keeps filling the bounded queue.
                val longerRunway = readAhead == "pages" || r.request.optString("smoothBuffer") == "extra"
                val targetSeconds = if (longerRunway) 4.5 else 2.5
                val targetClauses = if (longerRunway) 2 else 1
                var readySeconds = 0.0
                r.phase = "preparing_buffer"
                r.waitProgress = 0
                r.waitReason = "در حال آماده‌سازی صدای شروع…"
                while (!r.cancelled && ready.size < targetClauses && readySeconds < targetSeconds) {
                    val sound = nextSound(r, true) ?: break
                    if (sound.endOfPage) continue
                    ready.addLast(sound)
                    if (sound.endOfBook) break
                    readySeconds += sound.seconds
                    r.at(sound)
                    r.waitProgress = min(95, Math.round(100.0 * readySeconds / targetSeconds).toInt())
                    r.waitReason = "در حال آماده‌سازی صدای شروع… " + String.format(Locale.ROOT, "%.0f", readySeconds) + " ثانیه صدا آماده است"
                }
            }
            if (r.cancelled) return

            val least = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT)
            val track = AudioTrack.Builder().setAudioAttributes(attributes())
                .setAudioFormat(AudioFormat.Builder().setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
                .setBufferSizeInBytes(max(least * 4, RATE * 2 * 3)).setTransferMode(AudioTrack.MODE_STREAM).build()
            r.track = track
            if (Build.VERSION.SDK_INT >= 31) try { track.setStartThresholdInFrames(256) } catch (_: RuntimeException) { }
            applyVolume(r)
            var trackStarted = false
            var first = true
            var waitFrom = SystemClock.elapsedRealtime()
            while (!r.cancelled) {
                // Resume with the next verified segment as soon as it is ready. Gathering
                // additional segments here prolongs silence after an underrun; the feeder
                // already generates ahead independently of playback.
                val sound = prepared?.next() ?: ready.removeFirstOrNull() ?: nextSound(r, false) ?: break
                if (r.cancelled) {
                    sound.wipe()
                    break
                }
                if (sound.endOfPage) {
                    // (not when the sleep timer stops at the next page)
                    if (r.request.optBoolean("eachPage") && readAhead != "all" && ready.isEmpty() && (sleepUntilPage == 0 || sound.page + 1 < sleepUntilPage)) {
                        gatherPage(r, ready, sound.page + 1, false)
                        waitFrom = SystemClock.elapsedRealtime()
                    }
                    continue
                }
                val waited = SystemClock.elapsedRealtime() - waitFrom
                if (!first && !r.paused && waited > 300) {
                    r.stalls.incrementAndGet()
                    r.stalled.addAndGet(waited)
                }
                first = false
                r.phase = "playing"
                r.waitReason = ""
                r.waitProgress = -1
                try {
                    if (Server.isLocked()) {
                        ui.post { forget(this); end() }
                        break
                    }
                    if (sound.endOfBook) {
                        while (r.paused && !r.cancelled) Thread.sleep(50)
                        if (r.cancelled) break
                        if (frames > 0) {
                            if (!trackStarted) try { track.play() } catch (_: RuntimeException) { }
                            hearOut(r, frames, track)
                            if (!r.cancelled) Thread.sleep(700) // (the way to the headphones)
                        }
                        val goesOn = r.request.optBoolean("autoNext", true)
                        if (goesOn && hasNext(r.request.optString("key"))) awaitNext(r)
                        if (r.cancelled) break
                        if (goesOn) lastRequest = null
                        lastStopReason = if (goesOn) "خواندن متن به پایان رسید." else "خواندن این صفحه به پایان رسید (ادامه‌ی خودکار به صفحه‌ی بعد خاموش است)."
                        ui.post { if (run === r) end() }
                        break
                    }
                    val until = sleepUntilPage
                    if (until > 0 && sound.page >= until && sound.para >= 0 && !r.paused) {
                        // the sleep timer's «پایان این فصل»: what is already written is heard to its end, then the reading
                        // pauses where the next chapter begins (and goes on from there)
                        if (trackStarted && frames > 0) hearOut(r, frames)
                        if (r.cancelled) break
                        if (sleepUntilPage == until && !r.paused) {
                            sleepUntilPage = 0
                            sleepAt = 0
                            ui.post { if (run === r) setPaused(true, SLEEP_REASON) }
                            val wait = SystemClock.elapsedRealtime() + 2000L
                            while (!r.cancelled && !r.paused && SystemClock.elapsedRealtime() < wait) Thread.sleep(20)
                        }
                    }
                    if (!trackStarted && !r.paused) {
                        track.play()
                        trackStarted = true
                    }
                    val pcm = sound.pcm ?: ByteArray(0)
                    r.spans.addLast(Span(frames, frames + pcm.size / 2, sound.page, sound.para, sound.start, sound.end, sound.duration, sound.gap, sound.voice, sound.rest))
                    if (sound.page != r.page) ui.post {
                        if (run === r) {
                            Media.show(true, r.paused, sound.page)
                            Widget.refresh(this)
                        }
                    }
                    r.at(sound)
                    r.duration = sound.duration
                    r.gap = sound.gap
                    r.baseFrame = frames
                    var at = 0
                    while (at < pcm.size && !(r.cancelled && !r.finishing)) {
                        if (r.paused) {
                            Thread.sleep(50)
                            continue
                        }
                        if (!trackStarted) {
                            track.play()
                            trackStarted = true
                        }
                        val wrote = track.write(pcm, at, min(8192, pcm.size - at), AudioTrack.WRITE_NON_BLOCKING)
                        if (wrote < 0) throw Exception("Audio output stopped")
                        if (wrote == 0) Thread.sleep(10)
                        else {
                            at += wrote
                            frames += wrote / 2
                            r.writtenFrames = frames
                            r.resumeTrackWithBuffer(false)
                        }
                    }
                    if (r.finishing) break
                } finally {
                    sound.wipe()
                    waitFrom = SystemClock.elapsedRealtime()
                }
            }
            if (r.finishing && frames > 0) {
                val deadline = SystemClock.elapsedRealtime() + 4000L
                while (r.finishing && SystemClock.elapsedRealtime() < deadline && (r.head() ?: frames) < frames) Thread.sleep(15)
            }
        } catch (_: InterruptedException) {
        } catch (_: Exception) {
            if (!r.cancelled) {
                fail(r)
            }
        } finally {
            for (s in ready) s.wipe()
            ready.clear()
            prepared?.close()
            AudioDecode.wipeAndDelete(r.cacheFile)
            r.cacheFile = null
            r.spans.clear()
            val track = r.track
            r.track = null
            try { track?.release() } catch (_: RuntimeException) { }
        }
    }

    private fun fail(r: Run) {
        ui.post {
            if (run === r) {
                lastError = r.failureMessage ?: "خواندن متوقف شد. صفحه را دوباره باز کنید و تلاش کنید."
                end()
            }
        }
    }

    /** Ends the reading; finish: a new one takes over, and the sentence being heard is said to its end (not when paused). */
    private fun cancel(finish: Boolean = false): Run? {
        val r = synchronized(stateLock) {
            val cur = run ?: return null
            run = null
            cur
        }
        if (lastRequest?.optString("doc") == r.request.optString("doc")) {
            val at = r.heard()
            lastPage = at.page
            lastPara = max(0, at.para)
            lastStart = if (at.para < 0) 0 else at.start
        }
        val soft = finish && !r.paused && r.track != null && r.player != null
        r.finishing = soft
        r.cancelled = true
        dropBefore(nextGen())
        r.feeder?.interrupt()
        if (!soft) r.player?.interrupt()
        r.workers.shutdownNow()
        synchronized(r.pending) {
            for (f in r.pending) {
                if (f.isDone && !f.isCancelled) try { f.get()?.wipe() } catch (_: Exception) { }
                f.cancel(true)
            }
            r.pending.clear()
        }
        r.queue.clear()
        if (soft) return r
        var prev = r.previous
        r.previous = null
        while (prev != null) {
            prev.finishing = false
            prev.cancelled = true
            prev.player?.interrupt()
            silence(prev.track)
            val before = prev.previous
            prev.previous = null
            prev = before
        }
        silence(r.track)
        // Wait briefly for player thread to close RandomAccessFile before fallback cache wipe.
        if (r.cacheFile != null && r.player != null && Thread.currentThread() !== r.player) {
            try { r.player?.join(250) } catch (_: InterruptedException) { Thread.currentThread().interrupt() }
        }
        AudioDecode.wipeAndDelete(r.cacheFile)
        r.cacheFile = null
        letWake()
        manager.abandonAudioFocusRequest(focus)
        return null
    }

    private fun silence(t: AudioTrack?) {
        try {
            t?.pause()
            t?.flush()
        } catch (_: RuntimeException) { }
    }

    /** The foreground notification: every start that came with startForegroundService must get this call. */
    private fun goForeground() {
        val n = notification(false)
        if (Build.VERSION.SDK_INT >= 29) startForeground(2, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        else startForeground(2, n)
    }

    /** Ends the reading, and the service with it, unless another start is on its way to it: Android refuses then, and that start
     *  reads, or ends the service itself. (A service stopped while it still owes a startForeground takes the whole app down.) */
    private fun end() {
        cancel()
        stopSelf(startReceived)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startReceived = startId
        // (a start sent with startForegroundService gets startForeground, even one that ends at once)
        if (intent?.action == "start" || intent?.action == "continue") goForeground()
        // (a reading asked for, and stopped again before it got here, is not begun)
        if (intent != null && intent.getIntExtra("turn", turn.get()) != turn.get()) {
            end()
            return START_NOT_STICKY
        }
        when (intent?.action) {
            "stop" -> end()
            "pause" -> setPaused(true)
            "resume" -> setPaused(false)
            "continue" -> {
                val now = run
                val last = lastRequest
                if (now != null && !now.cancelled) setPaused(false)
                else if (last != null && !Server.isLocked()) begin(JSONObject(last.toString()).put("page", max(1, lastPage)).put("para", lastPara).put("start", lastStart)
                    .put("exact", false).put("reason", "ادامه‌ی خواندن…"))
            }
            "start" -> {
                val expectedTurn = intent.getIntExtra("turn", -1)
                val q = takePendingRequest(expectedTurn)
                begin(q)
                // (after begin: ending the reading before records where that one got to)
                if (q != null && run != null) remember(q, q.optInt("page", 1), q.optInt("para"), q.optInt("start"))
            }
        }
        // (a button of the notification or the widget, pressed just as the reading ended)
        if (run == null) end()
        return START_NOT_STICKY
    }

    private fun begin(q: JSONObject?) {
        duckScale = 1f
        resumeOnFocusGain = false
        SLEEP.removeCallbacks(SLEEP_TICK)
        noShake()
        sleepFade = 1f
        // (between two readings there is none: the page, which may ask just then, is told that the next one is on its way)
        changing = true
        try {
            val finishing = cancel(q != null && q.optBoolean("exact"))
            lastError = ""
            if (q == null || q.getString("doc").length > 128 || q.getInt("page") < 1 || q.getInt("page") > q.getInt("pages") || q.getInt("pages") > 1000000 ||
                q.optInt("para") < 0 || q.optInt("start") < 0 || q.getDouble("speed") !in 0.5..2.5) throw Exception("Invalid reading request")
            val r = Run(q)
            r.previous = finishing
            synchronized(stateLock) { run = r }
            if (!setPaused(false)) {
                cancel()
                return
            }
            r.feeder = Thread({ feed(r) }, "khana-read-feed")
            r.player = Thread({ play(r) }, "khana-read-play")
            r.feeder?.start()
            r.player?.start()
        } catch (_: Exception) {
            lastError = "خواندن شروع نشد. دوباره تلاش کنید."
            end()
        } finally {
            changing = false
        }
    }

    override fun onDestroy() {
        duckScale = 1f
        resumeOnFocusGain = false
        cancel()
        // (also when the reading was ended from the server's thread, just as it began here)
        letWake()
        manager.abandonAudioFocusRequest(focus)
        if (live === this) live = null
        noShake()
        ui.removeCallbacksAndMessages(null)
        noisy?.let { try { unregisterReceiver(it) } catch (_: Exception) { } }
        noisy = null
        // (the session stays, shared: it now says the reading stopped, and play continues it)
        Media.show(false, false, if (lastRequest != null) lastPage else 0)
        Widget.refresh(this)
        stopForeground(STOP_FOREGROUND_REMOVE)
        super.onDestroy()
    }

    /** 1.29: Khana closed by the owner (swiped away in the app overview): the reading stops and nothing goes on in the background.
     *  Leaving the app (Home, screen off) keeps reading, as before. */
    override fun onTaskRemoved(root: Intent?) {
        end()
        Closed.endSoon()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        private const val CHANNEL = "reading"
        private const val RATE = 24000
        private const val WAKE_MS = 60L * 60 * 1000
        private const val FADE_MS = 20000L
        private const val NEXT_BOOK = "next_book"
        private const val NEXT_WAIT_MS = 180000L
        private const val SLEEP_REASON = "تایمر خواب: خواندن مکث شد."

        @Volatile private var live: ReadService? = null
        @Volatile private var changing = false
        // (goes up with each stop: a start asked for before it is void)
        private val turn = AtomicInteger()
        @Volatile private var lastError = ""
        @Volatile private var lastStopReason = ""

        /** The last reading of the open book and where it got to, so the widget, the car and a headphone's play button can go on
         *  with it (only in this process: nothing of the book is written anywhere); forgotten when the book is closed or changed. */
        @Volatile private var lastRequest: JSONObject? = null
        @Volatile private var lastPage = 0
        @Volatile private var lastPara = 0
        @Volatile private var lastStart = 0

        private fun remember(q: JSONObject, page: Int, para: Int, start: Int) {
            lastRequest = q
            lastPage = page
            lastPara = para
            lastStart = start
        }

        /** The sleep timer: at sleepAt (elapsedRealtime; 0 = off) the voice has faded out and the reading pauses; or, with
         *  sleepUntilPage, it pauses where that page (the next chapter) begins. Kept here, not in the page: with the screen off
         *  the page's timers do not run. */
        @Volatile private var sleepAt = 0L
        @Volatile private var sleepUntilPage = 0
        @Volatile private var sleepFade = 1f
        @Volatile private var duckScale = 1f
        private val SLEEP = Handler(Looper.getMainLooper())
        private val SLEEP_TICK = Runnable { sleepTick() }

        /** The reading that goes on now, if one does. */
        private fun current(): Run? = live?.run

        /** The time chosen for the timer, in seconds. */
        @Volatile private var sleepSeconds = 0L
        // (asked once in each fading: is the shake switched on?)
        @Volatile private var shakeAsked = false
        private val SHAKE = Shake {
            val r = current()
            if (sleepAt > 0 && r != null && !r.cancelled && !r.paused) setSleep(sleepSeconds, 0)
        }

        /** The voice has begun to fade out: a shake is waited for, if the reader wants that. */
        private fun awaitShake() {
            if (shakeAsked) return
            shakeAsked = true
            val s = live ?: return
            NAV.execute {
                val on = try { json("/api/init", "").getJSONObject("settings").optBoolean("shakeSleep") } catch (_: Exception) { false }
                if (on) SLEEP.post { if (shakeAsked && sleepAt > 0 && live === s) SHAKE.listen(s) }
            }
        }

        private fun noShake() {
            shakeAsked = false
            SLEEP.post { if (!shakeAsked) SHAKE.stop() }
        }

        fun setSleep(seconds: Long, untilPage: Int) {
            SLEEP.removeCallbacks(SLEEP_TICK)
            noShake()
            sleepSeconds = seconds
            sleepAt = if (seconds > 0) SystemClock.elapsedRealtime() + min(seconds, 24L * 3600) * 1000L else 0
            sleepUntilPage = max(0, untilPage)
            applyFade(1f)
            if (sleepAt > 0) SLEEP.post(SLEEP_TICK)
        }

        private fun applyFade(fade: Float) {
            sleepFade = fade
            applyVolume(current())
        }

        private fun applyVolume(r: Run?) {
            try { r?.track?.setVolume(sleepFade * duckScale) } catch (_: RuntimeException) { }
        }

        private fun sleepTick() {
            if (sleepAt <= 0) return
            val left = sleepAt - SystemClock.elapsedRealtime()
            if (left <= 0) {
                noShake()
                sleepAt = 0
                sleepUntilPage = 0
                val r = current()
                if (r != null && !r.cancelled && !r.paused) live?.setPaused(true, SLEEP_REASON)
                applyFade(1f)
                return
            }
            if (left < FADE_MS) {
                applyFade(max(0.04f, left / FADE_MS.toFloat()))
                awaitShake()
            }
            SLEEP.postDelayed(SLEEP_TICK, if (left < FADE_MS + 1000) 250 else 1000)
        }

        /** The reading waits for the page to open the next book of the list. */
        fun awaitsNext(): Boolean = current()?.let { !it.cancelled && it.phase == NEXT_BOOK } == true

        /** Is there a book after this one in «فهرست شنیدن»? (k: see web/listening.js) */
        private fun hasNext(key: String): Boolean {
            if (key.isEmpty()) return false
            return try {
                val list = json("/api/init", "").getJSONObject("settings").optJSONArray("playlist") ?: return false
                val at = (0 until list.length()).indexOfFirst { list.optJSONObject(it)?.optString("k") == key }
                at >= 0 && at + 1 < list.length()
            } catch (_: Exception) {
                false
            }
        }

        // In-process handoff so reading parameters never cross Binder IPC to system_server.
        private val pendingLock = Any()
        private var pendingTurn = -1
        private var pendingRequest: JSONObject? = null

        private fun takePendingRequest(expectedTurn: Int): JSONObject? = synchronized(pendingLock) {
            if (pendingTurn != expectedTurn) null
            else pendingRequest.also { pendingRequest = null; pendingTurn = -1 }
        }

        fun start(context: Context, request: JSONObject) {
            lastError = ""
            lastStopReason = ""
            val s = live
            if (s != null && awaitsNext()) {
                val asked = turn.get()
                s.ui.post { if (turn.get() == asked) s.takeNext(request) }
                return
            }
            val t = turn.incrementAndGet()
            synchronized(pendingLock) {
                pendingTurn = t
                pendingRequest = request
            }
            context.startForegroundService(Intent(context, ReadService::class.java).setAction("start").putExtra("turn", t))
        }

        fun canContinue(): Boolean = lastRequest != null

        fun lastPage(): Int = current()?.page ?: if (lastRequest != null) lastPage else 0

        fun paused(): Boolean = current()?.paused == true

        fun reading(): Boolean = current()?.cancelled == false

        /** Play from the widget, the car or a headphone: un-pause, or go on from where the last reading stopped. */
        fun continueReading(context: Context) {
            val r = current()
            if (r != null && !r.cancelled) {
                if (r.paused) pause(false)
                return
            }
            if (lastRequest == null || Server.isLocked()) return
            try {
                context.startForegroundService(Intent(context, ReadService::class.java).setAction("continue").putExtra("turn", turn.get()))
            } catch (_: RuntimeException) {
            }
        }

        /** The book was closed, changed or locked away: nothing is left to continue. */
        fun forget(context: Context) {
            SLEEP.removeCallbacks(SLEEP_TICK)
            noShake()
            lastRequest = null
            sleepUntilPage = 0
            sleepAt = 0
            sleepFade = 1f
            Media.show(false, false, 0)
            Widget.refresh(context)
        }

        /** Stops the reading, at once; its service then ends itself on the main thread (see end). */
        fun stop() {
            lastStopReason = ""
            val stoppedTurn = turn.incrementAndGet()
            synchronized(pendingLock) {
                pendingRequest = null
                pendingTurn = -1
            }
            val s = live ?: return
            s.cancel()
            s.ui.post { if (turn.get() == stoppedTurn) s.end() }
        }

        fun pause(value: Boolean) {
            val s = live ?: return
            s.ui.post { s.setPaused(value, if (value) "خواندن با دستور شما مکث شد." else "") }
        }

        /** Previous (-1), same (0) or next (+1) sentence: from the page's buttons, the lock screen or a headphone's next/previous.
         *  One at a time, in order, so quick presses each move one sentence on. Done here, not in the page, which sleeps with the screen off. */
        private val NAV = Executors.newSingleThreadExecutor()

        /** by: "sentence" (the sentence buttons), "step" (the chosen step of «back» and «forward»: seconds, a paragraph,
         *  a page or a chapter; also a headphone's and the lock screen's next / previous) or "again" (this paragraph again). */
        fun skip(dir: Int, by: String) {
            val s = live ?: return
            NAV.execute {
                try {
                    s.skipTo(dir.coerceIn(-1, 1), by)
                } catch (_: Exception) {
                }
            }
        }

        private fun encoded(s: String): String = URLEncoder.encode(s, "UTF-8")

        /** /api/page's query for one page of a reading (a translated page is given while it is still being translated). */
        private fun pageQuery(q: JSONObject, page: Int): String {
            val translating = q.optBoolean("tr")
            return "doc=${encoded(q.getString("doc"))}&rev=${q.optBoolean("rev")}&yeh=${q.optBoolean("yeh", true)}&tr=$translating&n=$page" + if (translating) "&partial=1" else ""
        }

        /** The sentences of one page, as the reading itself sees them (offsets into each paragraph); null when the page is a picture still being read. */
        private fun sentencesOf(q: JSONObject, page: Int): List<List<SpeechPieces.Piece>>? {
            val result = json("/api/page", pageQuery(q, page))
            if (result.optBoolean("needsPicture")) return null
            val paras = result.getJSONArray("paragraphs")
            return List(paras.length()) { SpeechPieces.split(paras.getString(it)) }
        }

        /** The sentence that holds this place of its paragraph (the first when none does). */
        private fun sentenceAt(own: List<SpeechPieces.Piece>, start: Int): Int = max(0, own.indexOfLast { it.start <= start })

        /** The step chosen in the settings: 5 to 60 seconds, or -1 a paragraph, -2 a page, -3 a chapter. */
        private fun stepUnit(): Int = try {
            json("/api/init", "").getJSONObject("settings").optInt("backStep", 15).takeIf { it in setOf(5, 10, 15, 30, 60, -1, -2, -3) } ?: 15
        } catch (_: Exception) {
            15
        }

        private fun letters(s: String): Int = s.count { Character.isLetterOrDigit(it) }

        fun status(): String {
            val r = current()
            val out = JSONObject()
            try {
                val active = r != null && !r.cancelled
                out.put("active", active).put("changing", changing).put("error", lastError).put("stopReason", lastStopReason)
                val sleepLeft = if (sleepAt > 0) max(0, sleepAt - SystemClock.elapsedRealtime()) else 0
                out.put("sleepLeft", sleepLeft / 1000.0).put("sleepUntilPage", sleepUntilPage)
                if (r != null && active) {
                    val underruns = try { r.track?.underrunCount ?: 0 } catch (_: RuntimeException) { 0 }
                    val head = r.head() ?: r.baseFrame
                    val cur = r.heard()
                    out.put("session", r.id).put("doc", r.request.getString("doc")).put("paused", r.paused)
                        .put("page", cur.page).put("para", cur.para).put("start", cur.start).put("end", cur.end).put("voice", cur.voice)
                        .put("duration", cur.duration).put("stalls", r.stalls.get()).put("stalled", r.stalled.get())
                        .put("underruns", underruns).put("bufferPaused", r.bufferPaused)
                        .put("bufferedAhead", r.ahead())
                        .put("phase", if (r.paused) "paused" else r.phase)
                        .put("waitReason", if (r.paused) "" else r.waitReason)
                        .put("pauseReason", if (r.paused) r.pauseReason else "")
                        .put("progress", if (r.paused) -1 else r.waitProgress)
                        .put("needPicturePage", r.needPicturePage)
                        // (in the rest after a repeated sentence its words have all been said)
                        .put("rest", cur.rest)
                        .put("elapsed", if (cur.rest) cur.duration else max(0.0, (head - cur.startFrame) / RATE.toDouble() - cur.gap))
                        // (in the pause before this sentence, after another one of this reading)
                        .put("between", cur.startFrame > 0 && head < cur.startFrame + (cur.gap * RATE).toLong())
                }
            } catch (_: Exception) { }
            return out.toString()
        }

        private var lastGen = 0L

        @Synchronized
        private fun nextGen(): Long {
            lastGen = max(lastGen + 1, System.currentTimeMillis())
            return lastGen
        }

        /** Tells the core synchronously (in-process JNI, <0.1ms) to abort older readings immediately. */
        private fun dropBefore(gen: Long) {
            val body = Native.utf8("{\"gen\":$gen}")
            try { call("POST", "/api/tts_gen", "", body).body.fill(0) } catch (_: Exception) { } finally { body.fill(0) }
        }

        private fun call(method: String, path: String, query: String, body: ByteArray?): Native.Reply {
            val r = Native.withToken { tok -> Native.ask(method, path, query, tok, body) }
            if (r.status != 200) {
                r.body.fill(0)
                throw Exception("Reading request refused")
            }
            return r
        }

        private fun json(path: String, query: String): JSONObject {
            val r = call("GET", path, query, null)
            try { return JSONObject(Native.text(r.body)) } finally { r.body.fill(0) }
        }

        /** 1.29: each sentence asked for gets the next number: the core makes the lowest first when the cores are busy. */
        private val ORDER = AtomicLong()

        private fun isTitleLine(p: String): Boolean {
            val t = p.trim { it <= ' ' }
            if (t.isEmpty() || t.length > 70 || t.split(SPACES).size > 10) return false
            return Character.isLetterOrDigit(t.last()) || t.last() in "»”)]"
        }
        private val SPACES = Regex("\\s+")

        private fun naturalPause(beginning: Boolean, paragraphStart: Boolean, title: Boolean, afterTitle: Boolean, clauseCont: Boolean, prevText: String, scale: Double): Double {
            if (beginning) return 0.0
            val base = if (title) 0.58
                else if (afterTitle) 0.48
                else if (paragraphStart) 0.52
                else if (clauseCont) 0.14
                else {
                    val prev = prevText.trimEnd { it <= ' ' || it in "»”\"'’)]" }
                    if (prev.endsWith("...") || prev.endsWith("…")) 0.42
                    else if (prev.endsWith("؟") || prev.endsWith("?") || prev.endsWith("!")) 0.38
                    else 0.26
                }
            return max(0.05, base * scale)
        }

        /** Says that a whole page is being prepared; not while the page before is still heard. */
        private fun showGather(r: Run, initial: Boolean) {
            if (r.paused || r.needPicturePage > 0 || (!initial && r.trackSecondsAhead() > 0.3)) return
            val known = r.pageLetters.containsKey(r.gatherPage)
            // (at the start a page still being translated or loaded has its own words for it, from the feeder)
            if (initial && !known) return
            r.phase = "preparing_pages"
            r.waitProgress = if (known) r.gathered else -1
            r.waitReason = "در حال آماده‌سازی همه‌ی صفحه‌ی " + Widget.digits(r.gatherPage) + " پیش از خواندن…"
        }
    }
}
