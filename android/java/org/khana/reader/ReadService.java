package org.khana.reader;

import android.app.*;
import android.content.*;
import android.content.pm.ServiceInfo;
import android.graphics.drawable.Icon;
import android.media.*;
import android.media.session.*;
import android.os.*;
import org.json.*;
import java.nio.*;
import java.nio.charset.StandardCharsets;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;

/** Offline native playback: the same player owns reading with the display on or off. Never exported. */
public final class ReadService extends Service {
    private static final String CHANNEL = "reading";
    private static final int RATE = 24000;
    private static volatile ReadService live;
    private static volatile String lastError = "";
    private static volatile String lastStopReason = "";
    private final Handler ui = new Handler(Looper.getMainLooper());
    private volatile Run run;
    private PowerManager.WakeLock wake;
    private AudioFocusRequest focus;
    private MediaSession media;
    private AudioManager manager;
    private BroadcastReceiver noisy;
    private boolean resumeOnFocusGain;

    /** The last reading of the open book and where it got to, so the widget, the car and a headphone's play button can go on
     *  with it (only in this process: nothing of the book is written anywhere); forgotten when the book is closed or changed. */
    private static volatile JSONObject lastRequest;
    private static volatile int lastPage, lastPara, lastStart;
    /** Read-together: the reader reads aloud along with a quieter voice (1 = full). */
    private static volatile float guideVolume = 1f;
    /** The sleep timer: at sleepAt (elapsedRealtime; 0 = off) the voice has faded out and the reading pauses; or, with
     *  sleepUntilPage, it pauses where that page (the next chapter) begins. Kept here, not in the page: with the screen off
     *  the page's timers do not run. */
    private static volatile long sleepAt;
    private static volatile int sleepUntilPage;
    private static volatile float sleepFade = 1f;
    private static volatile float duckScale = 1f;
    private static final long FADE_MS = 20000;
    static final String SLEEP_REASON = "تایمر خواب: خواندن مکث شد.";
    private static final Handler SLEEP = new Handler(Looper.getMainLooper());
    private static final Runnable SLEEP_TICK = ReadService::sleepTick;
    static void setSleep(long seconds, int untilPage) {
        SLEEP.removeCallbacks(SLEEP_TICK);
        sleepAt = seconds > 0 ? SystemClock.elapsedRealtime() + Math.min(seconds, 24L * 3600) * 1000L : 0;
        sleepUntilPage = Math.max(0, untilPage);
        applyFade(1f);
        if (sleepAt > 0) SLEEP.post(SLEEP_TICK);
    }
    private static void applyFade(float fade) {
        sleepFade = fade;
        ReadService s = live; Run r = s == null ? null : s.run;
        AudioTrack t = r == null ? null : r.track;
        if (t != null) try { t.setVolume(guideVolume * sleepFade * duckScale); } catch (RuntimeException ignored) { }
    }
    private void setDuck(float scale) {
        duckScale = scale;
        Run r = run;
        AudioTrack t = r == null ? null : r.track;
        if (t != null) try { t.setVolume(guideVolume * sleepFade * duckScale); } catch (RuntimeException ignored) { }
    }
    private static void sleepTick() {
        if (sleepAt <= 0) return;
        long left = sleepAt - SystemClock.elapsedRealtime();
        ReadService s = live; Run r = s == null ? null : s.run;
        boolean playing = r != null && !r.cancelled && !r.paused;
        if (left <= 0) {
            sleepAt = 0; sleepUntilPage = 0;
            if (playing) s.setPaused(true, SLEEP_REASON);
            applyFade(1f);
            return;
        }
        if (left < FADE_MS) applyFade(Math.max(0.04f, left / (float) FADE_MS));
        SLEEP.postDelayed(SLEEP_TICK, left < FADE_MS + 1000 ? 250 : 1000);
    }

    static void start(Context context, JSONObject request) {
        lastError = "";
        lastStopReason = "";
        context.startForegroundService(new Intent(context, ReadService.class).setAction("start").putExtra("request", request.toString()));
    }
    static boolean canContinue() { return lastRequest != null; }
    static int lastPage() { ReadService s = live; Run r = s == null ? null : s.run; return r != null ? r.page : lastRequest != null ? lastPage : 0; }
    static boolean paused() { ReadService s = live; Run r = s == null ? null : s.run; return r != null && r.paused; }
    /** Play from the widget, the car or a headphone: un-pause, or go on from where the last reading stopped. */
    static void continueReading(Context context) {
        ReadService s = live;
        if (s != null && s.run != null && !s.run.cancelled) { if (s.run.paused) pause(false); return; }
        if (lastRequest == null || Server.isLocked()) return;
        try { context.startForegroundService(new Intent(context, ReadService.class).setAction("continue")); }
        catch (RuntimeException e) { android.util.Log.w("KhanaRead", "continue refused: " + e.getClass().getSimpleName()); }
    }
    /** The book was closed, changed or locked away: nothing is left to continue. */
    static void forget(Context context) {
        lastRequest = null;
        Media.show(false, false, 0);
        Widget.refresh(context);
    }
    static void stop(Context context) {
        lastStopReason = "";
        ReadService s = live;
        if (s != null) {
            s.cancel();
            context.stopService(new Intent(context, ReadService.class));
        }
    }
    static boolean reading() { ReadService s = live; return s != null && s.run != null && !s.run.cancelled; }
    static void setVolume(float value) {
        guideVolume = Math.max(0f, Math.min(1f, value));
        ReadService s = live; Run r = s == null ? null : s.run;
        AudioTrack t = r == null ? null : r.track;
        if (t != null) try { t.setVolume(guideVolume * sleepFade * duckScale); } catch (RuntimeException ignored) { }
    }
    static void pause(boolean value) { ReadService s = live; if (s != null) s.ui.post(() -> s.setPaused(value, value ? "خواندن با دستور شما مکث شد." : "")); }

    /** Previous (-1), same (0) or next (+1) sentence: from the page's buttons, the lock screen or a headphone's next/previous.
     *  One at a time, in order, so quick presses each move one sentence on. Done here, not in the page, which sleeps with the screen off. */
    private static final ExecutorService NAV = Executors.newSingleThreadExecutor();
    static void skip(int dir) { skip(dir, "sentence"); }
    /** by: "sentence" (the sentence buttons), "step" (the chosen step of «back» and «forward»: seconds, a paragraph,
     *  a page or a chapter; also a headphone's and the lock screen's next / previous) or "again" (this paragraph again). */
    static void skip(int dir, String by) {
        ReadService s = live;
        if (s == null) return;
        int way = Integer.compare(dir, 0);
        NAV.execute(() -> {
            try { s.skipTo(way, by == null ? "sentence" : by); }
            catch (Exception e) { android.util.Log.w("KhanaRead", "skip: " + e.getClass().getSimpleName()); }
        });
    }
    /** The sentences of one page, as the reading itself sees them (offsets into each paragraph); null when the page is a picture still being read. */
    private static List<List<SpeechPieces.Piece>> sentencesOf(JSONObject q, int page) throws Exception {
        String doc = java.net.URLEncoder.encode(q.getString("doc"), StandardCharsets.UTF_8);
        boolean translating = q.optBoolean("tr");
        JSONObject result = json("/api/page", "doc=" + doc + "&rev=" + q.optBoolean("rev") + "&yeh=" + q.optBoolean("yeh", true) + "&tr=" + translating + "&n=" + page + (translating ? "&partial=1" : ""));
        if (result.optBoolean("needsPicture")) return null;
        JSONArray paras = result.getJSONArray("paragraphs");
        List<List<SpeechPieces.Piece>> out = new ArrayList<>();
        for (int p = 0; p < paras.length(); p++) out.add(SpeechPieces.split(paras.getString(p)));
        return out;
    }
    /** The step chosen in the settings: 5 to 60 seconds, or -1 a paragraph, -2 a page, -3 a chapter. */
    private static int stepUnit() {
        try {
            int u = json("/api/init", "").getJSONObject("settings").optInt("backStep", 15);
            for (int ok : new int[] { 5, 10, 15, 30, 60, -1, -2, -3 }) if (u == ok) return u;
        } catch (Exception ignored) { }
        return 15;
    }
    private static int letters(String s) {
        int n = 0;
        for (int k = 0; k < s.length(); k++) if (Character.isLetterOrDigit(s.charAt(k))) n++;
        return n;
    }
    private static boolean hasSentence(List<SpeechPieces.Piece> p) {
        for (SpeechPieces.Piece x : p) if (letters(x.text) > 0) return true;
        return false;
    }
    /** Where the chosen step leads from here: {page, para, start, unit}, or null when there is nowhere to go. */
    private int[] stepTarget(Run r, int dir, int page, int para, int start, double elapsed, int pages) throws Exception {
        int unit = stepUnit();
        boolean early = start == 0 && elapsed <= 2.5;
        if (unit == -3) {
            JSONArray list = json("/api/chapters", "doc=" + java.net.URLEncoder.encode(r.request.getString("doc"), StandardCharsets.UTF_8)).optJSONArray("chapters");
            java.util.TreeSet<Integer> at = new java.util.TreeSet<>();
            for (int k = 0; list != null && k < list.length(); k++) { int n = list.getJSONObject(k).optInt("page"); if (n >= 1 && n <= pages) at.add(n); }
            if (at.size() >= 2) {
                Integer to;
                if (dir > 0) to = at.higher(page);
                else { Integer cur = at.floor(page); to = cur != null && (cur < page || para > 0 || !early) ? cur : at.lower(page); }
                return to == null ? null : new int[] { to, 0, 0, unit };
            }
            unit = -2;  // (no chapters found: a page)
        }
        if (unit == -2) {
            int to = dir > 0 ? page + 1 : (para == 0 && early ? page - 1 : page);
            return to < 1 || to > pages ? (dir < 0 ? new int[] { 1, 0, 0, unit } : null) : new int[] { to, 0, 0, unit };
        }
        if (unit == -1) {
            if (dir < 0 && !early) return new int[] { page, para, 0, unit };
            int n = page, p = para + dir;
            List<List<SpeechPieces.Piece>> here = sentencesOf(r.request, n);
            for (int guard = 0; guard < 40 && here != null; guard++) {
                if (p < 0) { if (n <= 1) return new int[] { 1, 0, 0, unit }; here = sentencesOf(r.request, --n); if (here == null) return null; p = here.size() - 1; continue; }
                if (p >= here.size()) { if (n >= pages) return null; here = sentencesOf(r.request, ++n); p = 0; continue; }
                if (hasSentence(here.get(p))) return new int[] { n, p, 0, unit };
                p += dir;
            }
            return null;
        }
        // seconds: reckoned from the length of the sentences at the reading's speed (about 13 letters a second)
        double rate = 13 * Math.max(0.3, r.request.optDouble("speed", 1.0)), left = unit;
        int n = page;
        List<List<SpeechPieces.Piece>> here = sentencesOf(r.request, n);
        if (here == null || para >= here.size()) return null;
        int p = para, idx = 0;
        List<SpeechPieces.Piece> own = here.get(p);
        for (int k = 0; k < own.size(); k++) if (own.get(k).start <= start) idx = k;
        if (dir < 0) left -= elapsed; else if (!own.isEmpty()) left -= Math.max(0, letters(own.get(idx).text) / rate - elapsed);
        for (int guard = 0; guard < 4000; guard++) {
            idx += dir;
            while (idx < 0 || idx >= here.get(p).size()) {
                p += dir;
                if (p < 0 || p >= here.size()) {
                    n += dir;
                    if (n < 1) return new int[] { 1, 0, 0, unit };
                    if (n > pages || Math.abs(n - page) > 12) return null;
                    here = sentencesOf(r.request, n);
                    if (here == null) return null;
                    p = dir > 0 ? 0 : here.size() - 1;
                    if (p < 0) continue;
                }
                idx = dir > 0 ? 0 : here.get(p).size() - 1;
            }
            SpeechPieces.Piece s = here.get(p).get(idx);
            if (letters(s.text) == 0) continue;
            if (dir > 0 && left <= 0) return new int[] { n, p, s.start, unit };
            left -= letters(s.text) / rate + 0.35;
            if (dir < 0 && left <= 0) return new int[] { n, p, s.start, unit };
        }
        return null;
    }
    private void skipTo(int dir, String by) throws Exception {
        Run r = run;
        if (r == null || r.cancelled) return;
        JSONObject at = new JSONObject(status());
        // (the closing «پایان متن.» has no place in the text: nothing to move from)
        if (!at.optBoolean("active") || at.optInt("para", -1) < 0) return;
        int page = at.getInt("page"), para = at.getInt("para"), start = at.getInt("start"), pages = r.request.getInt("pages");
        double elapsed = at.optDouble("elapsed", 0);
        List<List<SpeechPieces.Piece>> here = sentencesOf(r.request, page);
        if (here == null || para >= here.size()) return;
        List<SpeechPieces.Piece> own = here.get(para);
        int idx = 0;
        for (int k = 0; k < own.size(); k++) if (own.get(k).start <= start) idx = k;
        int toPage = page, toPara = para, toStart = own.isEmpty() ? 0 : own.get(idx).start;
        String reason = null;
        if ("again".equals(by)) { toStart = 0; reason = "خواندن دوباره‌ی این بند…"; }
        else if ("step".equals(by) && dir != 0) {
            int[] to = stepTarget(r, dir, page, para, start, elapsed, pages);
            if (to == null) return;
            toPage = to[0]; toPara = to[1]; toStart = to[2];
            String what = to[3] > 0 ? Widget.digits(to[3]) + " ثانیه" : to[3] == -1 ? "یک بند" : to[3] == -2 ? "یک صفحه" : "یک فصل";
            reason = dir > 0 ? "رفتن " + what + " به جلو…" : "برگشت " + what + " به عقب…";
        } else if (dir > 0) {
            boolean found = idx + 1 < own.size();
            if (found) toStart = own.get(idx + 1).start;
            // on to the next paragraph holding a sentence, then the following pages (a few: blank pages and pictures are passed over)
            for (int p = para + 1; !found && p < here.size(); p++) if (!here.get(p).isEmpty()) { toPara = p; toStart = here.get(p).get(0).start; found = true; }
            for (int n = page + 1; !found && n <= pages && n <= page + 4; n++) {
                List<List<SpeechPieces.Piece>> next = sentencesOf(r.request, n);
                if (next == null) return;
                for (int p = 0; !found && p < next.size(); p++) if (!next.get(p).isEmpty()) { toPage = n; toPara = p; toStart = next.get(p).get(0).start; found = true; }
            }
            if (!found) return;
        } else if (dir < 0 && !own.isEmpty() && start <= own.get(idx).start && elapsed <= 2.0) {
            // (like a music player: a press near the start of a sentence goes back one; later in it, it says this one again first)
            boolean found = idx > 0;
            if (found) toStart = own.get(idx - 1).start;
            for (int p = para - 1; !found && p >= 0; p--) if (!here.get(p).isEmpty()) { toPara = p; toStart = here.get(p).get(here.get(p).size() - 1).start; found = true; }
            for (int n = page - 1; !found && n >= 1 && n >= page - 4; n--) {
                List<List<SpeechPieces.Piece>> before = sentencesOf(r.request, n);
                if (before == null) return;
                for (int p = before.size() - 1; !found && p >= 0; p--) if (!before.get(p).isEmpty()) { toPage = n; toPara = p; toStart = before.get(p).get(before.get(p).size() - 1).start; found = true; }
            }
            // (at the very beginning of the book: says the first sentence again)
        }
        JSONObject q = new JSONObject(r.request.toString()).put("page", toPage).put("para", toPara).put("start", toStart)
            // (a step moves at once: it does not wait for the whole page again)
            .put("readAhead", "page".equals(r.request.optString("readAhead")) ? "now" : r.request.optString("readAhead", "now"))
            .put("exact", false).put("reason", reason != null ? reason : dir > 0 ? "رفتن به جمله‌ی بعد…" : dir < 0 ? "رفتن به جمله‌ی قبل…" : "تکرار جمله…");
        final int newPage = toPage, newPara = toPara, newStart = toStart;
        CountDownLatch done = new CountDownLatch(1);
        ui.post(() -> {
            try {
                // (only if no other reading has taken over, or the book been closed, in the meantime)
                if (run != r || r.cancelled) return;
                begin(q);
                if (run != null) { lastRequest = q; lastPage = newPage; lastPara = newPara; lastStart = newStart; }
            } finally { done.countDown(); }
        });
        // (a quick second press starts from where the first one went, not from where the voice still was)
        done.await(3, TimeUnit.SECONDS);
    }
    static String status() {
        ReadService s = live;
        Run r = s == null ? null : s.run;
        JSONObject out = new JSONObject();
        try {
            out.put("active", r != null && !r.cancelled).put("error", lastError).put("stopReason", lastStopReason);
            long sleepLeft = sleepAt > 0 ? Math.max(0, sleepAt - SystemClock.elapsedRealtime()) : 0;
            out.put("sleepLeft", sleepLeft / 1000.0).put("sleepUntilPage", sleepUntilPage);
            if (r != null && !r.cancelled) {
                AudioTrack t = r.track;
                int underruns = 0;
                if (t != null) try { underruns = t.getUnderrunCount(); } catch (RuntimeException ignored) { }
                long head = r.baseFrame;
                if (t != null) {
                    try {
                        head = Integer.toUnsignedLong(t.getPlaybackHeadPosition());
                    } catch (RuntimeException ignored) {
                        head = r.baseFrame;
                    }
                }
                while (r.spans.size() > 1) {
                    Span first = r.spans.peekFirst();
                    if (first == null || head < first.endFrame) break;
                    r.spans.pollFirst();
                }
                Span cur = r.spans.peekFirst();
                int page = cur != null ? cur.page : r.page;
                int para = cur != null ? cur.para : r.para;
                int start = cur != null ? cur.start : r.start;
                int end = cur != null ? cur.end : r.end;
                double duration = cur != null ? cur.duration : r.duration;
                double gap = cur != null ? cur.gap : r.gap;
                long base = cur != null ? cur.startFrame : r.baseFrame;
                out.put("session", r.id).put("doc", r.request.getString("doc")).put("paused", r.paused)
                    .put("page", page).put("para", para).put("start", start).put("end", end)
                    .put("duration", duration).put("stalls", r.stalls.get()).put("stalled", r.stalled.get())
                    .put("underruns", underruns).put("bufferPaused", r.bufferPaused)
                    .put("bufferedAhead", bufferedSeconds(r) + trackSecondsAhead(r))
                    .put("phase", r.paused ? "paused" : r.phase)
                    .put("waitReason", r.paused ? "" : r.waitReason)
                    .put("pauseReason", r.paused ? r.pauseReason : "")
                    .put("progress", r.paused ? -1 : r.waitProgress)
                    .put("needPicturePage", r.needPicturePage)
                    .put("elapsed", Math.max(0, (head - base) / (double) RATE - gap));
            }
        } catch (Exception ignored) { }
        return out.toString();
    }
    private static final class Span {
        final long startFrame, endFrame;
        final int page, para, start, end;
        final double duration, gap;
        Span(long startFrame, long endFrame, int page, int para, int start, int end, double duration, double gap) {
            this.startFrame = startFrame; this.endFrame = endFrame;
            this.page = page; this.para = para; this.start = start; this.end = end;
            this.duration = duration; this.gap = gap;
        }
    }
    private static final class Sound {
        byte[] pcm;
        int page, para, start, end;
        double gap, duration;
        boolean endOfBook;
        boolean endOfPage;
        long cacheOffset;
        int cacheLength;
        void wipe() { if (pcm != null) Arrays.fill(pcm, (byte) 0); pcm = null; }
    }
    private static long lastGen;
    private static synchronized long nextGen() { lastGen = Math.max(lastGen + 1, System.currentTimeMillis()); return lastGen; }
    /** Tells the core synchronously (in-process JNI, <0.1ms) to abort older readings immediately. */
    private static void dropBefore(long gen) {
        try { call("POST", "/api/tts_gen", "", Native.utf8("{\"gen\":" + gen + "}")); } catch (Exception ignored) { }
    }
    private static double bufferedSeconds(Run r) {
        double secs = 0.0;
        AudioTrack t = r.track;
        if (t != null) {
            try {
                long head = Integer.toUnsignedLong(t.getPlaybackHeadPosition());
                if (r.writtenFrames > head) secs += (r.writtenFrames - head) / (double) RATE;
            } catch (RuntimeException ignored) { }
        }
        for (Future<Sound> f : r.queue) {
            if (f.isDone() && !f.isCancelled()) {
                try {
                    Sound s = f.get(0, TimeUnit.MILLISECONDS);
                    if (s != null) secs += s.duration + s.gap;
                } catch (Exception ignored) { }
            }
        }
        return secs;
    }
    private static double trackSecondsAhead(Run r) {
        AudioTrack t = r.track;
        if (t == null) return 0.0;
        try {
            long head = Integer.toUnsignedLong(t.getPlaybackHeadPosition());
            return Math.max(0.0, (r.writtenFrames - head) / (double) RATE);
        } catch (RuntimeException ignored) { return 0.0; }
    }
    private static void pauseTrackBeforeUnderrun(Run r) {
        AudioTrack t = r.track;
        if (t == null || r.cancelled || r.paused || r.bufferPaused || trackSecondsAhead(r) > 0.12) return;
        try {
            if (t.getPlayState() == AudioTrack.PLAYSTATE_PLAYING) {
                t.pause();
                r.bufferPaused = true;
            }
        } catch (RuntimeException ignored) { }
    }
    private static void resumeTrackWithBuffer(Run r, boolean endOfBook) {
        AudioTrack t = r.track;
        if (t == null || !r.bufferPaused || r.paused || (!endOfBook && trackSecondsAhead(r) < 0.25)) return;
        try { t.play(); r.bufferPaused = false; } catch (RuntimeException ignored) { }
    }
    private static final class Run {
        final String id = UUID.randomUUID().toString();
        final JSONObject request;
        // 2 workers match the 2 mobile ONNX slots cleanly — avoids thrashing big/mid cores to 80C+
        final ExecutorService workers = Executors.newFixedThreadPool(2);
        // Buffer up to 96 upcoming clauses/sentences ahead (bounded to a few minutes of audio).
        // In rolling mode the feeder keeps synthesizing after the short starting runway while
        // audio plays, so upcoming clauses can be ready before playback reaches them.
        final ArrayBlockingQueue<Future<Sound>> queue = new ArrayBlockingQueue<>(96);
        final ConcurrentLinkedDeque<Span> spans = new ConcurrentLinkedDeque<>();
        final List<Future<Sound>> pending = Collections.synchronizedList(new ArrayList<>());
        volatile boolean cancelled, paused, bufferPaused;
        // (finishing: a new reading has taken over, but the sentence being heard is said to its end first; previous: that reading)
        volatile boolean finishing;
        volatile Run previous;
        volatile int page, para, start, end;
        volatile double duration, gap;
        volatile long baseFrame, writtenFrames;
        // (how often, and for how long in all, the voice had to wait for its next sentence: the measure of a smooth reading)
        final java.util.concurrent.atomic.AtomicInteger stalls = new java.util.concurrent.atomic.AtomicInteger();
        final java.util.concurrent.atomic.AtomicLong stalled = new java.util.concurrent.atomic.AtomicLong();
        final String startReason;
        volatile String phase = "starting";
        volatile String waitReason;
        volatile String pauseReason = "";
        volatile int waitProgress = -1;
        volatile int needPicturePage = 0;
        volatile File cacheFile;
        // («اول کل صفحه آماده شود»: the page whose sound is being made before any of it is heard, 0 when none; how far, in %)
        volatile int gatherPage, gathered;
        // letters before each paragraph of a page, and in all: to say how much of it is ready
        final java.util.concurrent.ConcurrentHashMap<Integer, int[]> pageLetters = new java.util.concurrent.ConcurrentHashMap<>();
        volatile String failureMessage;
        volatile AudioTrack track;
        Thread feeder, player;
        // (this reading's number: the core drops a sentence of an older reading, so a new voice or place does not wait behind it)
        final long gen = nextGen();
        Run(JSONObject request) {
            this.request = request;
            page = request.optInt("page", 1); para = request.optInt("para", -1); start = request.optInt("start"); end = start;
            String custom = request.optString("reason", "").trim();
            startReason = custom.isEmpty() ? "در حال آماده‌سازی صدا…" : custom;
            waitReason = startReason;
        }
    }
    @Override public void onCreate() {
        super.onCreate(); live = this;
        File[] staleAudio = getCacheDir().listFiles((dir, name) -> name.startsWith("khana-read-") && name.endsWith(".pcm"));
        if (staleAudio != null) for (File f : staleAudio) try { f.delete(); } catch (RuntimeException ignored) { }
        NotificationManager notifications = getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(CHANNEL, "خواندن متن", NotificationManager.IMPORTANCE_LOW);
        channel.setLockscreenVisibility(Notification.VISIBILITY_PRIVATE); channel.setShowBadge(false);
        notifications.createNotificationChannel(channel);
        manager = getSystemService(AudioManager.class);
        AudioAttributes attributes = attributes();
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(attributes)
            .setWillPauseWhenDucked(false)
            .setOnAudioFocusChangeListener(change -> {
                if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK) {
                    setDuck(0.25f);
                } else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
                    Run cur = run;
                    if (cur != null && !cur.cancelled && !cur.paused) {
                        resumeOnFocusGain = true;
                        setPaused(true, "به‌علت تماس یا پیام کوتاه مکث شد؛ پس از پایان ادامه می‌یابد.", false);
                    }
                } else if (change == AudioManager.AUDIOFOCUS_GAIN) {
                    setDuck(1f);
                    if (resumeOnFocusGain) {
                        resumeOnFocusGain = false;
                        setPaused(false, "", true);
                    }
                } else if (change == AudioManager.AUDIOFOCUS_LOSS) {
                    resumeOnFocusGain = false;
                    setDuck(1f);
                    setPaused(true, "به‌علت پخش صدا از برنامه‌ی دیگر مکث شد.", true);
                }
            }, ui).build();
        media = Media.session(this);
        Notification notification = notification(false);
        if (Build.VERSION.SDK_INT >= 29) startForeground(2, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        else startForeground(2, notification);
        wake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "khana:reading");
        noisy = new BroadcastReceiver() { @Override public void onReceive(Context c, Intent i) { setPaused(true, "به‌علت قطع شدن هدفون یا بلندگو مکث شد."); } };
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(noisy, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY), Context.RECEIVER_NOT_EXPORTED);
        else registerReceiver(noisy, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
        ui.post(lease);
    }
    private AudioAttributes attributes() {
        AudioAttributes.Builder b = new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH);
        if (Build.VERSION.SDK_INT >= 29) b.setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_NONE);
        return b.build();
    }
    private final Runnable lease = new Runnable() { public void run() {
        Run r = run;
        if (wake != null && r != null && !r.cancelled && !r.paused) {
            if (wake.isHeld()) wake.release();
            wake.acquire(60L * 60 * 1000);
        }
        ui.postDelayed(this, 30L * 60 * 1000);
    }};
    private Notification notification(boolean paused) {
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent toggle = PendingIntent.getService(this, 10, new Intent(this, ReadService.class).setAction(paused ? "resume" : "pause"), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        PendingIntent stop = PendingIntent.getService(this, 11, new Intent(this, ReadService.class).setAction("stop"), PendingIntent.FLAG_IMMUTABLE);
        Notification publicVersion = new Notification.Builder(this, CHANNEL).setSmallIcon(android.R.drawable.ic_media_play).setContentTitle("کتاب‌خوان").setContentText(paused ? "خواندن مکث شده" : "در حال خواندن").build();
        return new Notification.Builder(this, CHANNEL).setSmallIcon(android.R.drawable.ic_media_play).setContentTitle("کتاب‌خوان")
            .setContentText(paused ? "خواندن مکث شده" : "در حال خواندن").setContentIntent(open).setOngoing(!paused)
            .setVisibility(Notification.VISIBILITY_PRIVATE).setPublicVersion(publicVersion)
            .addAction(new Notification.Action.Builder(Icon.createWithResource(this, paused ? android.R.drawable.ic_media_play : android.R.drawable.ic_media_pause), paused ? "ادامه" : "مکث", toggle).build())
            .addAction(new Notification.Action.Builder(Icon.createWithResource(this, android.R.drawable.ic_menu_close_clear_cancel), "توقف", stop).build())
            .setStyle(new Notification.MediaStyle().setMediaSession(media.getSessionToken()).setShowActionsInCompactView(0, 1)).build();
    }
    private boolean setPaused(boolean paused) { return setPaused(paused, paused ? "خواندن مکث شد." : "", true); }
    private boolean setPaused(boolean paused, String reason) { return setPaused(paused, reason, true); }
    private boolean setPaused(boolean paused, String reason, boolean abandonFocus) {
        Run r = run; if (r == null || r.cancelled) return false;
        if (abandonFocus) resumeOnFocusGain = false;
        if (!paused) {
            try { if (json("/api/lock_status", "").optBoolean("locked", true)) { lastStopReason = "برنامه قفل شد و خواندن متوقف گردید."; stopSelf(); return false; } }
            catch (Exception e) { stopSelf(); return false; }
        }
        if (!paused && manager.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return false;
        r.paused = paused;
        r.pauseReason = paused ? Objects.requireNonNullElse(reason, "") : "";
        try { if (r.track != null) { if (paused) r.track.pause(); else if (!r.bufferPaused) r.track.play(); } } catch (RuntimeException ignored) { }
        if (paused) { if (wake.isHeld()) wake.release(); if (abandonFocus) manager.abandonAudioFocusRequest(focus); }
        else if (!wake.isHeld()) wake.acquire(60L * 60 * 1000);
        Media.show(true, paused, r.page);
        Widget.refresh(this);
        getSystemService(NotificationManager.class).notify(2, notification(paused));
        return true;
    }
    private static Native.Reply call(String method, String path, String query, byte[] body) throws Exception {
        Native.Reply r = new Native.Reply(Native.handle(Native.utf8(method), Native.utf8(path), Native.utf8(query), Native.token(), body));
        if (r.status != 200) { Arrays.fill(r.body, (byte) 0); throw new Exception("Reading request refused"); }
        return r;
    }
    private static JSONObject json(String path, String query) throws Exception {
        Native.Reply r = call("GET", path, query, null);
        try { return new JSONObject(Native.text(r.body)); } finally { Arrays.fill(r.body, (byte) 0); }
    }
    /** 1.29: each sentence asked for gets the next number: the core makes the lowest first when the cores are busy. */
    private static final java.util.concurrent.atomic.AtomicLong ORDER = new java.util.concurrent.atomic.AtomicLong();
    private void submit(Run r, String text, int page, int para, SpeechPieces.Piece piece, double gap, boolean quick) throws Exception {
        if (r.cancelled) throw new InterruptedException();
        final long order = ORDER.incrementAndGet();
        Future<Sound> future = r.workers.submit(() -> {
            if (r.cancelled) throw new InterruptedException();
            double speed = r.request.optDouble("speed", 1.0);
            JSONObject body = new JSONObject().put("text", text).put("voice", r.request.getString("voice")).put("speed", speed).put("gen", r.gen).put("order", order);
            if (quick || (bufferedSeconds(r) + trackSecondsAhead(r)) < 18.0 * Math.max(1.0, speed)) body.put("quick", true);
            Exception firstFailure = null;
            for (int attempt = 0; attempt < 2 && !r.cancelled; attempt++) {
                byte[] request = Native.utf8(body.toString());
                Native.Reply reply = null;
                try {
                    try { reply = call("POST", "/api/tts", "", request); }
                    finally { Arrays.fill(request, (byte) 0); }
                    if (r.cancelled) throw new InterruptedException();
                    byte[] wav = reply.body;
                    if (wav.length == 44 && attempt == 0) continue;
                    if (wav.length < 44) throw new Exception("Invalid speech output");
                    if (wav.length == 44) return null;
                    ByteBuffer h = ByteBuffer.wrap(wav).order(ByteOrder.LITTLE_ENDIAN);
                    if (h.getInt(24) != RATE || h.getShort(22) != 1 || h.getShort(34) != 16 || (wav.length - 44) % 2 != 0) throw new Exception("Invalid speech format");
                    Sound sound = new Sound(); sound.page = page; sound.para = para; sound.start = piece == null ? 0 : piece.start; sound.end = piece == null ? 0 : piece.end;
                    sound.gap = gap; sound.duration = (wav.length - 44) / (2.0 * RATE);
                    int silence = (int) (RATE * gap) * 2;
                    sound.pcm = new byte[silence + wav.length - 44]; System.arraycopy(wav, 44, sound.pcm, silence, wav.length - 44);
                    return sound;
                } catch (InterruptedException e) {
                    throw e;
                } catch (Exception e) {
                    if (attempt == 1) {
                        if (firstFailure != null) e.addSuppressed(firstFailure);
                        throw e;
                    }
                    firstFailure = e;
                } finally {
                    if (reply != null) Arrays.fill(reply.body, (byte) 0);
                }
            }
            throw new InterruptedException();
        });
        r.pending.add(future);
        while (!r.cancelled && !r.queue.offer(future, 200, TimeUnit.MILLISECONDS)) { /* wait for space in queue */ }
        if (r.cancelled) { future.cancel(true); throw new InterruptedException(); }
    }
    private static boolean isTitleLine(String p) {
        String t = p == null ? "" : p.trim();
        if (t.isEmpty() || t.length() > 70) return false;
        if (t.split("\\s+").length > 10) return false;
        char last = t.charAt(t.length() - 1);
        return Character.isLetterOrDigit(last) || "»”)]".indexOf(last) >= 0;
    }

    private static double naturalPause(boolean beginning, boolean paragraphStart, boolean title, boolean afterTitle, boolean clauseCont, String prevText, double scale) {
        if (beginning) return 0.0;
        double base;
        if (title) base = 0.58;
        else if (afterTitle) base = 0.48;
        else if (paragraphStart) base = 0.52;
        else if (clauseCont) base = 0.14;
        else {
            String prev = prevText == null ? "" : prevText.trim();
            while (!prev.isEmpty() && "»”\"'’)]".indexOf(prev.charAt(prev.length() - 1)) >= 0) prev = prev.substring(0, prev.length() - 1).trim();
            if (prev.endsWith("...") || prev.endsWith("…")) base = 0.42;
            else if (prev.endsWith("؟") || prev.endsWith("?") || prev.endsWith("!")) base = 0.38;
            else base = 0.26;
        }
        return Math.max(0.05, base * scale);
    }

    private void feed(Run r) {
        android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND);
        try {
            JSONObject q = r.request;
            String doc = java.net.URLEncoder.encode(q.getString("doc"), StandardCharsets.UTF_8);
            String options = "doc=" + doc + "&rev=" + q.optBoolean("rev") + "&yeh=" + q.optBoolean("yeh", true) + "&tr=" + q.optBoolean("tr");
            int first = q.getInt("page"), pages = q.getInt("pages"), firstPara = q.optInt("para"), offset = q.optInt("start");
            boolean exact = q.optBoolean("exact");
            String pauseMode = q.optString("sentencePause", "normal");
            double pauseScale = "none".equals(pauseMode) ? 0.0 : "short".equals(pauseMode) ? 0.45 : "long".equals(pauseMode) ? 1.45 : "xlong".equals(pauseMode) ? 2.6 : 1.0;
            boolean beginning = true;
            int pieceIndex = 0;
            boolean afterTitle = false;
            String prevText = "";
            int lastPage = first - 1;
            boolean translating = q.optBoolean("tr");
            for (int page = first; page <= pages && !r.cancelled; page++) {
                if (page > first && translating) {
                    while (!r.cancelled && r.pending.size() > 4 && (bufferedSeconds(r) + trackSecondsAhead(r)) < 8.0) {
                        Thread.sleep(150);
                    }
                }
                int fedPara = page == first ? firstPara : 0;
                boolean pageDone = false;
                int scanWait = 0;
                while (!pageDone && !r.cancelled) {
                    if (beginning) {
                        r.phase = "loading_page";
                        r.waitReason = translating ? "در حال بارگذاری و ترجمه‌ی آفلاین بند اول…" : r.startReason;
                    }
                    String req = options + "&n=" + page + (translating ? "&partial=1" : "");
                    JSONObject result = json("/api/page", req);
                    if (result.optBoolean("needsPicture")) {
                        r.needPicturePage = page;
                        boolean caughtUp = beginning || r.page >= page || (bufferedSeconds(r) + trackSecondsAhead(r)) < 1.5;
                        if (caughtUp) {
                            if (++scanWait > 160) {
                                // Skip an unprepared scanned page instead of terminating the whole reading session.
                                r.needPicturePage = 0;
                                pageDone = true;
                                break;
                            }
                            r.phase = "loading_page";
                            r.waitReason = "در حال تشخیص متن صفحه‌ی اسکن‌شده…";
                        }
                        Thread.sleep(250);
                        continue;
                    }
                    r.needPicturePage = 0;
                    JSONArray paras = result.getJSONArray("paragraphs");
                    pageDone = !translating || result.optBoolean("done", true);
                    int totalParas = result.optInt("total", paras.length());
                    if (pageDone && q.optBoolean("eachPage")) {
                        int[] letters = new int[paras.length() + 1];
                        for (int p = 0; p < paras.length(); p++) letters[p + 1] = letters[p] + paras.getString(p).length();
                        r.pageLetters.put(page, letters);
                    }
                    if (translating && !pageDone && paras.length() <= fedPara) {
                        if (beginning || bufferedSeconds(r) < 1.0) {
                            r.phase = "loading_page";
                            if (totalParas > 0) {
                                int pct = Math.min(99, (paras.length() * 100) / totalParas);
                                r.waitProgress = pct;
                                r.waitReason = "در حال ترجمه‌ی آفلاین صفحه… (" + paras.length() + " از " + totalParas + " بند)";
                            } else {
                                r.waitProgress = -1;
                                r.waitReason = "در حال بارگذاری مدل و ترجمه‌ی آفلاین صفحه…";
                            }
                        }
                        Thread.sleep(120);
                        continue;
                    }
                    for (int p = fedPara; p < paras.length() && !r.cancelled; p++) {
                        boolean paragraphStart = true;
                        String text = paras.getString(p);
                        boolean title = isTitleLine(text);
                        for (SpeechPieces.Piece whole : SpeechPieces.split(text)) {
                            if (page == first && p == firstPara && whole.end <= offset) continue;
                            SpeechPieces.Piece target = (exact && page == first && p == firstPara && whole.start < offset) ? new SpeechPieces.Piece(text, offset, whole.end) : whole;
                            List<SpeechPieces.Piece> parts = SpeechPieces.clauses(text, target, beginning, pieceIndex < 4);
                            for (int k = 0; k < parts.size(); k++) {
                                SpeechPieces.Piece piece = parts.get(k);
                                double gap = naturalPause(beginning, paragraphStart, title, afterTitle, k > 0, prevText, pauseScale);
                                if (beginning) {
                                    r.phase = "synthesizing";
                                    r.waitProgress = -1;
                                    r.waitReason = "در حال آماده‌سازی صدا…".equals(r.startReason) ? "آماده‌سازی صدا…" : r.startReason;
                                }
                                submit(r, piece.text, page, p, piece, gap, pieceIndex < 4);
                                pieceIndex++;
                                prevText = piece.text;
                                beginning = false; paragraphStart = false; afterTitle = false;
                            }
                        }
                        afterTitle = title;
                        fedPara = p + 1;
                    }
                    if (!pageDone && !r.cancelled) Thread.sleep(120);
                }
                if (q.optBoolean("eachPage") || !"now".equals(q.optString("readAhead", "now"))) {
                    final int boundaryPage = page;
                    FutureTask<Sound> pageEnd = new FutureTask<>(() -> { Sound s = new Sound(); s.page = boundaryPage; s.endOfPage = true; return s; });
                    pageEnd.run();
                    while (!r.cancelled && !r.queue.offer(pageEnd, 200, TimeUnit.MILLISECONDS)) { }
                }
                lastPage = page;
                if (!q.optBoolean("autoNext", true)) break;
            }
            if (!r.cancelled) {
                if (lastPage == pages && q.optBoolean("announceEnd", true)) submit(r, "پایان متن.", pages, -1, null, 0.9, false);
                FutureTask<Sound> end = new FutureTask<>(() -> { Sound s = new Sound(); s.endOfBook = true; return s; }); end.run();
                while (!r.cancelled && !r.queue.offer(end, 200, TimeUnit.MILLISECONDS)) { }
            }
        } catch (InterruptedException ignored) { } catch (Exception e) { android.util.Log.w("KhanaRead", "feed error: " + e.getClass().getSimpleName()); fail(r); }
    }
    /** Says that a whole page is being prepared; not while the page before is still heard. */
    private static void showGather(Run r, boolean initial) {
        if (r.paused || r.needPicturePage > 0 || (!initial && trackSecondsAhead(r) > 0.3)) return;
        boolean known = r.pageLetters.containsKey(r.gatherPage);
        // (at the start a page still being translated or loaded has its own words for it, from the feeder)
        if (initial && !known) return;
        r.phase = "preparing_pages";
        r.waitProgress = known ? r.gathered : -1;
        r.waitReason = "در حال آماده‌سازی همه‌ی صفحه‌ی " + Widget.digits(r.gatherPage) + " پیش از خواندن…";
    }
    /** Takes the sounds of a whole page, up to its end or ten minutes of sound (about 30 MB), so that it is heard without waiting. */
    private void gatherPage(Run r, ArrayDeque<Sound> ready, int page, boolean initial) throws Exception {
        r.gatherPage = page; r.gathered = 0;
        try {
            double seconds = 0;
            int from = -1;
            while (!r.cancelled && seconds < 600) {
                Sound s = nextSound(r, initial);
                if (s == null) return;
                ready.addLast(s);
                if (s.endOfPage || s.endOfBook) return;
                seconds += s.duration + s.gap;
                int[] letters = r.pageLetters.get(s.page);
                if (letters != null && s.para >= 0 && s.para < letters.length - 1) {
                    if (from < 0) from = letters[s.para] + s.start;
                    r.gathered = Math.max(0, Math.min(99, (letters[s.para] + s.end - from) * 100 / Math.max(1, letters[letters.length - 1] - from)));
                }
                showGather(r, initial);
            }
        } finally { r.gatherPage = 0; }
    }
    private Sound nextSound(Run r, boolean initialBuffer) throws Exception {
        while (!r.cancelled) {
            Future<Sound> candidate = r.queue.poll(180, TimeUnit.MILLISECONDS);
            if (candidate == null) {
                if (!initialBuffer) pauseTrackBeforeUnderrun(r);
                if (r.gatherPage > 0) showGather(r, initialBuffer);
                else if (!r.paused) {
                    r.phase = initialBuffer ? "preparing_buffer" : "buffering";
                    if (!initialBuffer) r.waitProgress = -1;
                    if (r.waitReason == null || r.waitReason.isEmpty()) {
                        r.waitReason = r.request.optBoolean("tr")
                            ? "در حال آماده‌سازی ادامه‌ی متن…"
                            : initialBuffer ? "در حال آماده‌سازی صدای شروع…" : "در حال آماده‌سازی جمله‌ی بعدی روی دستگاه…";
                    }
                }
                continue;
            }
            Sound sound = null;
            boolean skipClause = false;
            while (!r.cancelled && sound == null && !skipClause) {
                try {
                    sound = candidate.get(180, TimeUnit.MILLISECONDS);
                    if (sound == null) skipClause = true;
                } catch (TimeoutException ignored) {
                    if (!initialBuffer) pauseTrackBeforeUnderrun(r);
                    if (r.gatherPage > 0) showGather(r, initialBuffer);
                    else if (!r.paused) {
                        r.phase = initialBuffer ? "preparing_buffer" : "buffering";
                        if (!initialBuffer) r.waitProgress = -1;
                        if (initialBuffer) r.waitReason = "در حال آماده‌سازی صدای شروع…";
                        else r.waitReason = "در حال آماده‌سازی جمله‌ی بعدی روی دستگاه…";
                    }
                } catch (ExecutionException | CancellationException ee) {
                    if (r.cancelled) break;
                    android.util.Log.w("KhanaRead", "skipping failed clause: " + ee.getClass().getSimpleName());
                    skipClause = true;
                }
            }
            r.pending.remove(candidate);
            if (r.cancelled) { if (sound != null) sound.wipe(); return null; }
            if (sound != null) return sound;
        }
        return null;
    }

    private void play(Run r) {
        android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_URGENT_AUDIO);
        long frames = 0;
        ArrayDeque<Sound> ready = new ArrayDeque<>();
        ArrayList<Sound> cachedSounds = new ArrayList<>();
        RandomAccessFile audioCache = null;
        File audioCacheFile = null;
        long cachedBytes = 0;
        int cacheIndex = 0;
        boolean cachedEndOfBook = false;
        double readySeconds = 0.0;
        try {
            Run before = r.previous;
            if (before != null && before.player != null) before.player.join(4500);
            r.previous = null;

            String readAhead = r.request.optString("readAhead", "now");
            // "pages" is the rolling mode: build a short starting runway, then keep
            // synthesizing ahead while audio plays. Only the legacy "all" value waits
            // for the entire document before playback.
            boolean preparePages = "all".equals(readAhead);
            if (preparePages) {
                long usable = getCacheDir().getUsableSpace();
                long cacheBudget = Math.min(4L * 1024 * 1024 * 1024, Math.max(0L, usable - 256L * 1024 * 1024));
                if (cacheBudget < 8L * 1024 * 1024) {
                    r.failureMessage = "فضای خالی کافی برای آماده‌سازی صدا وجود ندارد. فضای خالی بیشتری فراهم کنید یا «شروع سریع» را انتخاب کنید.";
                    throw new IOException("Insufficient private cache space");
                }
                audioCacheFile = File.createTempFile("khana-read-", ".pcm", getCacheDir());
                r.cacheFile = audioCacheFile;
                audioCache = new RandomAccessFile(audioCacheFile, "rw");
                int firstPage = r.request.getInt("page");
                int lastPage = r.request.getInt("pages");
                int targetPage = r.request.optBoolean("autoNext", true) ? lastPage : firstPage;
                int pagesToPrepare = Math.max(1, targetPage - firstPage + 1);
                r.phase = "preparing_pages";
                r.waitProgress = 0;
                r.waitReason = "در حال آماده‌سازی صدا روی دستگاه… صفحه‌ی " + firstPage + " از " + targetPage;
                while (!r.cancelled) {
                    Sound sound = nextSound(r, true);
                    if (sound == null) break;
                    if (sound.endOfPage) {
                        r.page = sound.page;
                        int donePages = Math.max(0, Math.min(pagesToPrepare, sound.page - firstPage + 1));
                        r.waitProgress = Math.min(99, Math.max(donePages > 0 ? 1 : 0, donePages * 100 / pagesToPrepare));
                        r.waitReason = "در حال آماده‌سازی صدا: صفحه‌ی " + sound.page + " از " + targetPage + "…";
                        sound.wipe();
                        continue;
                    }
                    if (sound.endOfBook) { cachedEndOfBook = true; sound.wipe(); break; }
                    int length = sound.pcm == null ? 0 : sound.pcm.length;
                    if (length > 0) {
                        if (cachedBytes + length > cacheBudget) {
                            r.failureMessage = "حجم صدای کل بخش از فضای موقت امن بیشتر شد. فضای آزاد بیشتری ایجاد کنید یا «شروع سریع» را انتخاب کنید.";
                            sound.wipe();
                            throw new IOException("Private audio cache limit reached");
                        }
                        Sound item = new Sound();
                        item.page = sound.page; item.para = sound.para; item.start = sound.start; item.end = sound.end;
                        item.gap = sound.gap; item.duration = sound.duration;
                        item.cacheOffset = cachedBytes; item.cacheLength = length;
                        audioCache.seek(cachedBytes);
                        audioCache.write(sound.pcm);
                        cachedBytes += length;
                        cachedSounds.add(item);
                    }
                    sound.wipe();
                }
                if (r.cancelled) return;
                audioCache.getFD().sync();
                r.waitProgress = 100;
                r.waitReason = "آماده‌سازی تمام شد؛ خواندن شروع می‌شود…";
            }

            // A short rolling runway gives synthesis time to catch up without making users wait
            // for the entire book. Once playback starts, the feeder keeps filling the bounded queue.
            if ("page".equals(readAhead)) {
                r.phase = "preparing_pages";
                r.waitProgress = -1;
                gatherPage(r, ready, r.request.getInt("page"), true);
            } else if (!preparePages) {
                final boolean longerRunway = "pages".equals(readAhead) || "extra".equals(r.request.optString("smoothBuffer"));
                final double targetSeconds = longerRunway ? 4.5 : 2.5;
                final int targetClauses = longerRunway ? 2 : 1;
                r.phase = "preparing_buffer";
                r.waitProgress = 0;
                r.waitReason = "در حال آماده‌سازی صدای شروع…";
                while (!r.cancelled && ready.size() < targetClauses && readySeconds < targetSeconds) {
                    Sound sound = nextSound(r, true);
                    if (sound == null) break;
                    if (sound.endOfBook) { ready.addLast(sound); break; }
                    if (sound.endOfPage) { sound.wipe(); continue; }
                    ready.addLast(sound);
                    readySeconds += sound.duration + sound.gap;
                    r.page = sound.page; r.para = sound.para; r.start = sound.start; r.end = sound.end;
                    r.waitProgress = Math.min(95, (int)Math.round(100.0 * readySeconds / targetSeconds));
                    r.waitReason = "در حال آماده‌سازی صدای شروع… " + String.format(java.util.Locale.ROOT, "%.0f", readySeconds) + " ثانیه صدا آماده است";
                    if (!longerRunway) break;
                }
            }
            if (r.cancelled) return;

            int min = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT);
            int bufferBytes = Math.max(min * 4, RATE * 2 * 3);
            r.track = new AudioTrack.Builder().setAudioAttributes(attributes()).setAudioFormat(new AudioFormat.Builder().setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
                .setBufferSizeInBytes(bufferBytes).setTransferMode(AudioTrack.MODE_STREAM).build();
            if (Build.VERSION.SDK_INT >= 31) {
                try { r.track.setStartThresholdInFrames(256); } catch (RuntimeException ignored) { }
            }
            try { r.track.setVolume(guideVolume * sleepFade * duckScale); } catch (RuntimeException ignored) { }
            if (r.cancelled) return;
            boolean trackStarted = false;
            boolean first = true;
            long waitFrom = SystemClock.elapsedRealtime();
            while (!r.cancelled) {
                Sound sound = null;
                if (cacheIndex < cachedSounds.size()) {
                    sound = cachedSounds.get(cacheIndex++);
                    sound.pcm = new byte[sound.cacheLength];
                    audioCache.seek(sound.cacheOffset);
                    audioCache.readFully(sound.pcm);
                } else if (cachedEndOfBook) {
                    sound = new Sound(); sound.endOfBook = true;
                    cachedEndOfBook = false;
                } else {
                    sound = ready.pollFirst();
                    if (sound != null) readySeconds = Math.max(0.0, readySeconds - sound.duration - sound.gap);
                    else sound = nextSound(r, false);
                }
                if (r.cancelled || sound == null) break;
                if (sound.endOfPage) {
                    sound.wipe();
                    // (not when the sleep timer stops at the next page)
                    if (r.request.optBoolean("eachPage") && !"all".equals(readAhead) && ready.isEmpty() && (sleepUntilPage == 0 || sound.page + 1 < sleepUntilPage)) {
                        gatherPage(r, ready, sound.page + 1, false);
                        waitFrom = SystemClock.elapsedRealtime();
                    }
                    continue;
                }
                long waited = SystemClock.elapsedRealtime() - waitFrom;
                // Resume with the next verified segment as soon as it is ready. Gathering
                // additional segments here prolongs silence after an underrun; the feeder
                // already generates ahead independently of playback.
                if (r.cancelled || sound == null) break;
                if (!first && !r.paused && waited > 300) { r.stalls.incrementAndGet(); r.stalled.addAndGet(waited); }
                first = false;
                r.phase = "playing";
                r.waitReason = "";
                r.waitProgress = -1;
                try {
                    if (Server.isLocked()) { ui.post(this::stopSelf); break; }
                    if (sound.endOfBook) {
                        while (r.paused && !r.cancelled) Thread.sleep(50);
                        if (r.cancelled) break;
                        resumeTrackWithBuffer(r, true);
                        if (frames > 0 && !r.paused) {
                            try {
                                if (!trackStarted) r.track.play();
                                r.track.stop();
                            } catch (RuntimeException ignored) { }
                            long head0 = Integer.toUnsignedLong(r.track.getPlaybackHeadPosition());
                            long remainMs = Math.max(0L, (frames - head0) * 1000L / RATE);
                            long deadline = SystemClock.elapsedRealtime() + Math.min(15000L, remainMs + 1200L);
                            while (!r.cancelled && !r.paused && SystemClock.elapsedRealtime() < deadline
                                    && Integer.toUnsignedLong(r.track.getPlaybackHeadPosition()) < frames) Thread.sleep(20);
                        }
                        if (r.request.optBoolean("autoNext", true)) lastRequest = null;
                        lastStopReason = r.request.optBoolean("autoNext", true)
                            ? "خواندن متن به پایان رسید."
                            : "خواندن این صفحه به پایان رسید (ادامه‌ی خودکار به صفحه‌ی بعد خاموش است).";
                        ui.post(() -> { if (run == r) stopSelf(); });
                        break;
                    }
                    int until = sleepUntilPage;
                    if (until > 0 && sound.page >= until && sound.para >= 0 && !r.paused) {
                        // the sleep timer's «پایان این فصل»: what is already written is heard to its end, then the reading
                        // pauses where the next chapter begins (and goes on from there)
                        if (trackStarted && frames > 0) {
                            resumeTrackWithBuffer(r, true);
                            long head0 = Integer.toUnsignedLong(r.track.getPlaybackHeadPosition());
                            long deadline = SystemClock.elapsedRealtime() + Math.max(0L, (frames - head0) * 1000L / RATE) + 2000L;
                            while (!r.cancelled && !r.paused && SystemClock.elapsedRealtime() < deadline
                                    && Integer.toUnsignedLong(r.track.getPlaybackHeadPosition()) < frames) Thread.sleep(30);
                        }
                        if (r.cancelled) break;
                        if (sleepUntilPage == until && !r.paused) {
                            sleepUntilPage = 0; sleepAt = 0;
                            ui.post(() -> { if (run == r) setPaused(true, SLEEP_REASON); });
                            long wait = SystemClock.elapsedRealtime() + 2000L;
                            while (!r.cancelled && !r.paused && SystemClock.elapsedRealtime() < wait) Thread.sleep(20);
                        }
                    }
                    if (!trackStarted && !r.paused) { r.track.play(); trackStarted = true; }
                    long startFrame = frames;
                    long endFrame = frames + (sound.pcm.length / 2L);
                    r.spans.addLast(new Span(startFrame, endFrame, sound.page, sound.para, sound.start, sound.end, sound.duration, sound.gap));
                    if (sound.page != r.page) { final int pg = sound.page; ui.post(() -> { if (run == r) { Media.show(true, r.paused, pg); Widget.refresh(this); } }); }
                    r.page = sound.page; r.para = sound.para; r.start = sound.start; r.end = sound.end;
                    r.duration = sound.duration; r.gap = sound.gap; r.baseFrame = startFrame;
                    for (int at = 0; at < sound.pcm.length && !(r.cancelled && !r.finishing);) {
                        if (r.paused) { Thread.sleep(50); continue; }
                        if (!trackStarted) { r.track.play(); trackStarted = true; }
                        int wrote = r.track.write(sound.pcm, at, Math.min(8192, sound.pcm.length - at), AudioTrack.WRITE_NON_BLOCKING);
                        if (wrote < 0) throw new Exception("Audio output stopped");
                        if (wrote == 0) Thread.sleep(10); else { at += wrote; frames += wrote / 2; r.writtenFrames = frames; resumeTrackWithBuffer(r, false); }
                    }
                    if (r.finishing) break;
                } finally { sound.wipe(); waitFrom = SystemClock.elapsedRealtime(); }
            }
            if (r.finishing && r.track != null && frames > 0) {
                long deadline = SystemClock.elapsedRealtime() + 4000L;
                while (r.finishing && SystemClock.elapsedRealtime() < deadline && Integer.toUnsignedLong(r.track.getPlaybackHeadPosition()) < frames) Thread.sleep(15);
            }
        } catch (InterruptedException ignored) { } catch (Exception e) { if (!r.cancelled) { android.util.Log.w("KhanaRead", "play error: " + e.getClass().getSimpleName()); fail(r); } }
        finally {
            for (Sound cached : ready) cached.wipe();
            ready.clear();
            for (Sound cached : cachedSounds) cached.wipe();
            if (audioCache != null) try { audioCache.close(); } catch (IOException ignored) { }
            if (audioCacheFile != null) audioCacheFile.delete();
            r.cacheFile = null;
            r.spans.clear(); AudioTrack track = r.track; r.track = null; if (track != null) try { track.release(); } catch (RuntimeException ignored) { }
        }
    }
    private void fail(Run r) { ui.post(() -> { if (run == r) { lastError = r.failureMessage == null ? "خواندن متوقف شد. صفحه را دوباره باز کنید و تلاش کنید." : r.failureMessage; stopSelf(); } }); }
    private void cancel() { cancel(false); }
    /** Ends the reading; finish: a new one takes over, and the sentence being heard is said to its end (not when paused). */
    private Run cancel(boolean finish) {
        Run r = run; run = null; if (r == null) return null;
        JSONObject last = lastRequest;
        if (last != null && last.optString("doc").equals(r.request.optString("doc"))) { lastPage = r.page; lastPara = Math.max(0, r.para); lastStart = r.para < 0 ? 0 : r.start; }
        boolean soft = finish && !r.paused && r.track != null && r.player != null;
        r.finishing = soft;
        r.cancelled = true;
        File audioCache = r.cacheFile;
        if (audioCache != null) audioCache.delete();
        dropBefore(nextGen());
        if (r.feeder != null) r.feeder.interrupt(); if (r.player != null && !soft) r.player.interrupt();
        r.workers.shutdownNow();
        synchronized (r.pending) {
            for (Future<Sound> f : r.pending) {
                if (f.isDone() && !f.isCancelled()) {
                    try {
                        Sound s = f.get();
                        if (s != null) s.wipe();
                    } catch (Exception ignored) { }
                }
                f.cancel(true);
            }
            r.pending.clear();
        }
        r.queue.clear();
        if (soft) return r;
        Run prev = r.previous;
        r.previous = null;
        while (prev != null) {
            prev.finishing = false;
            prev.cancelled = true;
            if (prev.player != null) prev.player.interrupt();
            AudioTrack pt = prev.track;
            if (pt != null) try { pt.pause(); pt.flush(); } catch (RuntimeException ignored) { }
            Run nextPrev = prev.previous;
            prev.previous = null;
            prev = nextPrev;
        }
        AudioTrack track = r.track; if (track != null) try { track.pause(); track.flush(); } catch (RuntimeException ignored) { }
        if (wake != null && wake.isHeld()) wake.release();
        manager.abandonAudioFocusRequest(focus);
        return null;
    }
    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? "stop" : intent.getAction();
        if ("pause".equals(action)) setPaused(true);
        else if ("resume".equals(action)) setPaused(false);
        else if ("continue".equals(action)) {
            Run now = run;
            if (now != null && !now.cancelled) { setPaused(false); return START_NOT_STICKY; }
            JSONObject last = lastRequest;
            if (last == null || Server.isLocked()) { stopSelf(); return START_NOT_STICKY; }
            JSONObject q = null;
            try {
                q = new JSONObject(last.toString()).put("page", Math.max(1, lastPage)).put("para", lastPara).put("start", lastStart)
                    .put("exact", false).put("reason", "ادامه‌ی خواندن…");
            } catch (Exception ignored) { }
            begin(q);
        }
        else if ("start".equals(action)) {
            JSONObject q = null;
            try {
                String req = intent.getStringExtra("request");
                if (req != null) q = new JSONObject(req);
            } catch (Exception ignored) { }
            begin(q);
            // (after begin: ending the reading before records where that one got to)
            if (q != null && run != null) { lastRequest = q; lastPage = q.optInt("page", 1); lastPara = q.optInt("para"); lastStart = q.optInt("start"); }
        } else stopSelf();
        return START_NOT_STICKY;
    }
    private void begin(JSONObject q) {
        duckScale = 1f; resumeOnFocusGain = false;
        Run finishing = cancel(q != null && q.optBoolean("exact")); lastError = "";
        try {
            if (q == null) throw new Exception("Invalid reading request");
            if (q.getString("doc").length() > 128 || q.getInt("page") < 1 || q.getInt("page") > q.getInt("pages") || q.getInt("pages") > 1000000 || q.optInt("para") < 0 || q.optInt("start") < 0 || !Double.isFinite(q.getDouble("speed")) || q.getDouble("speed") < 0.5 || q.getDouble("speed") > 2.0) throw new Exception("Invalid reading request");
            Run r = new Run(q); r.previous = finishing; run = r;
            if (manager.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) throw new Exception("Audio focus unavailable");
            if (!setPaused(false)) { cancel(false); return; }
            r.feeder = new Thread(() -> feed(r), "khana-read-feed"); r.player = new Thread(() -> play(r), "khana-read-play");
            r.feeder.start(); r.player.start();
        } catch (Exception e) { android.util.Log.w("KhanaRead", "start error: " + e.getClass().getSimpleName()); lastError = "خواندن شروع نشد. دوباره تلاش کنید."; stopSelf(); }
    }
    @Override public void onDestroy() {
        duckScale = 1f; resumeOnFocusGain = false;
        cancel(); if (live == this) live = null;
        ui.removeCallbacksAndMessages(null);
        if (noisy != null) {
            try { unregisterReceiver(noisy); } catch (Exception ignored) { }
            noisy = null;
        }
        // (the session stays, shared: it now says the reading stopped, and play continues it)
        Media.show(false, false, lastRequest != null ? lastPage : 0);
        Widget.refresh(this);
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }
    /** 1.29: Khana closed by the owner (swiped away in the app overview): the reading stops and nothing goes on in the background.
     *  Leaving the app (Home, screen off) keeps reading, as before. */
    @Override public void onTaskRemoved(Intent root) {
        stopSelf();
        Closed.endSoon();
    }
    @Override public IBinder onBind(Intent intent) { return null; }
}
