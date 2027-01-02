package org.khana.reader

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.widget.Toast
import java.io.File
import java.util.concurrent.atomic.AtomicInteger

/**
 * What the Rust core saved (Native.takeEvents) is put where the user chooses, with the system's own
 * «save as» screen (ACTION_CREATE_DOCUMENT), as GrapheneOS's PDF Viewer saves: the app has no
 * storage permission and sees no other file. An MP3 is copied; a translated PDF comes as its
 * layout's records and is made into the PDF here (FarsiPdf). The app's private copy is deleted once
 * it is saved; until then (cancelled, or the app was closed) it is offered again.
 */
internal object Exporter {
    /** 1.29 deep check: copies being written to a place the reader chose; closing the app waits for them (Closed). */
    val WRITING = AtomicInteger()

    /** a file the core made, and where it was saved (null: not yet) */
    class Saved(val file: File, val kind: String) {
        var uri: Uri? = null

        val mime: String get() = when (kind) {
            "mp3" -> "audio/mpeg"
            "wav" -> "audio/wav"
            "m4a" -> "audio/mp4"
            "json" -> "application/json"
            "md" -> "text/markdown"
            "epub" -> "application/epub+zip"
            "backup" -> "application/octet-stream"
            else -> "application/pdf"
        }

        /** The app's own copy goes once it is saved; a sound file stays in the app, in «فایل‌های من», until the reader deletes it there. */
        val leavesTheApp: Boolean get() = kind == "pdf" || kind == "epub" || kind == "json" || kind == "md" || kind == "backup"
    }

    /** the window, while it is in front: it shows the «save as» screen */
    interface Asker {
        fun ask(s: Saved)
    }

    private val byPath = HashMap<String, Saved>()
    private val waiting = ArrayDeque<Saved>()
    private val main = Handler(Looper.getMainLooper())
    private var asker: Asker? = null
    private var asking = false

    /** Files left from an earlier run (made, never saved): offered again. */
    @Synchronized
    fun unsaved(dir: File) {
        for (f in dir.listFiles() ?: return) {
            val n = f.name
            if (byPath.containsKey(f.path)) continue
            // (a sound file stays in the app, in «فایل‌های من»: only a PDF, which is made at the moment it is saved, is offered again)
            if (n.endsWith(".mp3") || n.endsWith(".wav") || n.endsWith(".m4a")) {
                val kind = if (n.endsWith(".mp3")) "mp3" else if (n.endsWith(".wav")) "wav" else "m4a"
                byPath[f.path] = Saved(f, kind)
            }
            else if (n.endsWith(".pdf")) add(Saved(f, "pdf"))
            else if (n.endsWith(".epub")) add(Saved(f, "epub"))
            else if (n.endsWith(".json") || n.endsWith(".khana-backup") || n.endsWith(".md")) AudioDecode.wipeAndDelete(f)
        }
    }

    private fun add(s: Saved) {
        byPath[s.file.path] = s
        waiting.addLast(s)
    }

    private fun underSaved(ctx: Context, f: File): File? = try {
        val dir = File(ctx.filesDir, "saved").canonicalFile
        val target = f.canonicalFile
        target.takeIf { it.path.startsWith(dir.path + File.separator) }
    } catch (_: Exception) {
        null
    }

    @Synchronized
    fun drain(ctx: Context) {
        if (Server.isLocked()) return
        val raw = Native.takeEvents()
        val lines = try { Native.text(raw).split('\n') } finally { raw?.fill(0) }
        for (line in lines) {
            val tab = line.indexOf('\t')
            if (tab < 0) continue
            val kind = line.substring(0, tab)
            val f = underSaved(ctx, File(line.substring(tab + 1))) ?: continue
            when (kind) {
                // (kept inside the app: no «save as» screen until the reader asks for a copy, «ذخیره در گوشی…»)
                "mp3", "wav", "m4a" -> byPath[f.path] = Saved(f, kind)
                "pdf", "epub" -> add(Saved(f, kind))
                "reveal" -> reveal(ctx, f)
            }
        }
        askNext()
    }

    private fun reveal(ctx: Context, f: File) {
        val safe = underSaved(ctx, f) ?: return
        var s = byPath[safe.path]
        if (s == null && safe.isFile) {
            val kind = mapOf(".mp3" to "mp3", ".wav" to "wav", ".m4a" to "m4a", ".json" to "json", ".md" to "md", ".khana-backup" to "backup").entries.firstOrNull { safe.name.endsWith(it.key) }?.value
            if (kind != null) s = Saved(safe, kind).also { byPath[safe.path] = it }
        }
        if (s == null) return
        if (s.kind != "pdf" && s.kind != "epub") {
            // (a sound file or one-shot export: may be saved again whenever the reader asks)
            if (s !in waiting) waiting.addFirst(s)
        } else if (s.uri != null) {
            // (saved already: not handed to another app; it is in the place chosen, for the Files app)
            main.post { Toast.makeText(ctx.applicationContext, "این فایل ذخیره شده است. آن را در برنامه‌ی «فایل‌ها» باز کنید.", Toast.LENGTH_LONG).show() }
        } else if (s !in waiting) waiting.addFirst(s) // (not saved yet: «save as» again)
    }

    @Synchronized
    fun setAsker(a: Asker?) {
        asker = a
        if (a == null) asking = false
        askNext()
    }

    @Synchronized
    fun onUnlocked() = askNext()

    @Synchronized
    fun clearAll(ctx: Context) {
        waiting.clear()
        byPath.clear()
        asking = false
        // (JobService sees within seconds that nothing is being made, and stops itself; see ReadService.stop)
        File(ctx.filesDir, "saved").listFiles()?.forEach { if (it.isFile) AudioDecode.wipeAndDelete(it) }
    }

    /** Wipes any unsaved one-shot plaintext/backup exports left in private staging when App Lock engages. */
    @Synchronized
    fun wipeOneShotExports(ctx: Context) {
        val it = waiting.iterator()
        while (it.hasNext()) {
            val s = it.next()
            if (s.kind == "json" || s.kind == "md" || s.kind == "backup") {
                it.remove()
                byPath.remove(s.file.path)
                AudioDecode.wipeAndDelete(s.file)
            }
        }
        File(ctx.filesDir, "saved").listFiles()?.forEach { f ->
            if (f.isFile && (f.name.endsWith(".json") || f.name.endsWith(".md") || f.name.endsWith(".khana-backup"))) {
                byPath.remove(f.path)
                AudioDecode.wipeAndDelete(f)
            }
        }
    }

    /** (called with the lock held) */
    private fun askNext() {
        val a = asker ?: return
        if (asking || waiting.isEmpty() || Server.isLocked()) return
        asking = true
        val s = waiting.first()
        main.post {
            val gone = synchronized(this) {
                (asker !== a || Server.isLocked()).also { if (it) asking = false }
            }
            if (!gone) a.ask(s)
        }
    }

    @Synchronized
    fun askAborted() {
        asking = false
    }

    /** The «save as» screen's answer: the place chosen, or null (cancelled: kept, offered again later). */
    fun chosen(ctx: Context, s: Saved, u: Uri?) {
        synchronized(this) {
            waiting.remove(s)
            asking = false
        }
        if (u == null) {
            if (s.kind == "json" || s.kind == "backup" || s.kind == "md") {
                AudioDecode.wipeAndDelete(s.file)
                synchronized(this) { byPath.remove(s.file.path) }
            }
            Toast.makeText(ctx, if (s.leavesTheApp) "فایل ذخیره نشد. با «ذخیره / باز کردن» دوباره امتحان کنید." else "رونوشت ذخیره نشد. فایل در «فایل‌های من» می‌ماند.", Toast.LENGTH_LONG).show()
            return
        }
        val app = ctx.applicationContext
        Thread({
            WRITING.incrementAndGet()
            val msg = try {
                write(app, s, u)
                if (s.leavesTheApp) {
                    synchronized(this) {
                        if (s.kind == "pdf" || s.kind == "epub") s.uri = u
                        else byPath.remove(s.file.path)
                    }
                    AudioDecode.wipeAndDelete(s.file)
                    "ذخیره شد."
                } else {
                    "یک رونوشت ذخیره شد. فایل در «فایل‌های من» هم می‌ماند."
                }
            } catch (e: Exception) {
                Log.w("Khana", "saving failed: " + e.javaClass.simpleName) // (not the message: it can hold the file's name)
                if (s.kind == "json" || s.kind == "backup" || s.kind == "md") {
                    AudioDecode.wipeAndDelete(s.file)
                    synchronized(this) { byPath.remove(s.file.path) }
                }
                "ذخیره نشد. دوباره امتحان کنید."
            } finally {
                WRITING.decrementAndGet()
            }
            main.post {
                Toast.makeText(app, msg, Toast.LENGTH_LONG).show()
                synchronized(this) { askNext() }
            }
        }, "khana-save").start()
    }

    private fun write(ctx: Context, s: Saved, u: Uri) {
        check(!Server.isLocked()) { "App Lock is active" }
        ctx.contentResolver.openOutputStream(u, "wt").use { out ->
            checkNotNull(out) { "the place cannot be written" }
            if (s.kind != "pdf") {
                val buf = ByteArray(1 shl 16)
                try {
                    s.file.inputStream().use { inp ->
                        while (true) {
                            check(!Server.isLocked()) { "App Lock is active" }
                            val n = inp.read(buf)
                            if (n <= 0) break
                            out.write(buf, 0, n)
                        }
                    }
                } finally {
                    buf.fill(0)
                }
            } else {
                val recs = s.file.readBytes()
                try {
                    FarsiPdf.write(ctx, recs, out)
                } finally {
                    recs.fill(0)
                }
            }
        }
    }
}
