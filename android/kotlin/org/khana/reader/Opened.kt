package org.khana.reader

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import java.io.ByteArrayInputStream
import java.io.IOException
import java.io.InputStream
import java.util.Locale
import kotlin.math.max
import org.json.JSONArray
import org.json.JSONObject

/**
 * A file from another app: «باز کردن با» (ACTION_VIEW) and «هم‌رسانی» (ACTION_SEND).
 *
 * Off as installed: the manifest's entry for it ([ENTRY]) is switched off there, so the phone does not tell other apps that
 * this one opens files. The reader switches it on in Settings › امنیت; the phone keeps that switch, and «پاک کردن همه» puts it back.
 *
 * Everything another app sends is untrusted. Only a content:// address is taken (the other app lends this one file with it, so
 * no storage permission is needed), never file:// or a web address. Only that address is kept, one at a time and in memory; the
 * file itself, its name too, is read when the page asks for it (Server, /api/opened), and the app lock refuses that until the
 * reader has unlocked. The Mac and Windows apps do the same in src/opened.rs, with the same reply.
 */
internal object Opened {
    /** the manifest's entry (an activity-alias of the window) */
    private const val ENTRY = "org.khana.reader.OpenWith"
    /** as the page's own limit for a document (web/app.js, MAX_UPLOAD_BYTES) */
    private const val MAX_BYTES = 300L * 1024 * 1024
    /** the entry's types, each with the ending of its files: for a file whose name does not say what it is */
    private val TYPES = mapOf(
        "application/pdf" to ".pdf", "application/epub+zip" to ".epub",
        "application/x-fictionbook+xml" to ".fb2", "application/x-fictionbook" to ".fb2", "application/fb2" to ".fb2", "text/fb2+xml" to ".fb2",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" to ".docx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" to ".pptx",
        "text/plain" to ".txt", "text/markdown" to ".md",
        "image/png" to ".png", "image/jpeg" to ".jpg", "image/webp" to ".webp", "image/gif" to ".gif", "image/bmp" to ".bmp", "image/x-ms-bmp" to ".bmp",
    )
    private val ENDINGS = setOf(".pdf", ".epub", ".fb2", ".docx", ".pptx", ".txt", ".text", ".md", ".odt", ".html", ".htm",
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp")
    private val UNSHOWN = Regex("[\\u0000-\\u001F\\u007F-\\u009F\\u2028-\\u202E\\u2066-\\u2069]")

    /** something waits for the page: the file at this address, or (null) a thing that is not a file */
    private var waiting = false
    private var file: Uri? = null
    private var type: String? = null

    private fun entry(c: Context) = ComponentName(c.packageName, ENTRY)

    /** Whether the reader has switched the entry on. */
    fun on(c: Context): Boolean = c.packageManager.getComponentEnabledSetting(entry(c)) == PackageManager.COMPONENT_ENABLED_STATE_ENABLED

    fun set(c: Context, on: Boolean) {
        // (off is «as installed», which leaves no trace of the switch having been on)
        c.packageManager.setComponentEnabledSetting(entry(c),
            if (on) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DEFAULT, PackageManager.DONT_KILL_APP)
        if (!on) clear()
    }

    /** The window was opened with this intent: true when it brought something for the page. A later file takes the place of one that still waits. */
    @Synchronized
    fun receive(c: Context, i: Intent?): Boolean {
        // (from the list of recent apps the same intent comes again: its file was read, or refused, long ago)
        if (i == null || i.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return false
        // (the window is open to the launcher, so any app can send it an intent past the entry: that is not taken)
        if (i.component?.className != ENTRY || !on(c)) return false
        val view = i.action == Intent.ACTION_VIEW
        if (!view && i.action != Intent.ACTION_SEND) return false
        val u = try {
            if (view) i.data else stream(i)
        } catch (_: RuntimeException) {
            null // (another app's intent can hold anything, also what cannot be unpacked)
        }
        waiting = true
        file = u?.takeIf {
            val auth = it.authority?.substringAfterLast('@')
            it.scheme == "content" &&
                !auth.isNullOrEmpty() &&
                !auth.equals(c.packageName, ignoreCase = true) &&
                !auth.startsWith(c.packageName + ".", ignoreCase = true)
        }
        type = i.type
        return true
    }

    @Suppress("DEPRECATION")
    private fun stream(i: Intent): Uri? =
        if (Build.VERSION.SDK_INT >= 34) i.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        else i.getParcelableExtra<android.os.Parcelable>(Intent.EXTRA_STREAM) as? Uri

    @Synchronized
    fun clear() {
        waiting = false
        file = null
        type = null
    }

    /** What waits, for the page and once; null: nothing. */
    @Synchronized
    fun take(c: Context): InputStream? {
        if (!waiting) return null
        val reply = Reply(c.applicationContext, file, type)
        clear()
        return reply
    }

    /**
     * One line of JSON, then the file: {"files":[{"name":…}]}, or {"problem":…} and no file («nofile», «read», «size»: the page says
     * it in words). The other app is asked only as the WebView reads this, on a thread of the WebView's own: an app that answers slowly, or never,
     * holds up nothing but this one file.
     */
    private class Reply(private val ctx: Context, private val uri: Uri?, private val type: String?) : InputStream() {
        private var line: InputStream? = null
        private var data: InputStream? = null
        private var left = MAX_BYTES

        override fun read(): Int {
            val one = ByteArray(1)
            return if (read(one, 0, 1) < 1) -1 else one[0].toInt() and 0xFF
        }

        override fun read(b: ByteArray, off: Int, len: Int): Int {
            if (len == 0) return 0
            try {
                val head = line ?: ByteArrayInputStream(Native.utf8(open().toString() + "\n")).also { line = it }
                val told = head.read(b, off, len)
                val d = data
                if (told > 0 || d == null) return told
                val n = d.read(b, off, len)
                left -= max(0, n)
                if (left < 0) throw IOException()
                return n
            } catch (_: Exception) {
                closeData()
                // (the WebView writes this to the phone's log: nothing in it about the file, its name or where it came from)
                throw IOException("the file could not be read")
            }
        }

        private fun closeData() {
            val d = data ?: return
            data = null
            try {
                d.close()
            } catch (_: Exception) { }
        }

        override fun close() = closeData()

        private fun open(): JSONObject {
            if (uri == null) return JSONObject().put("problem", "nofile")
            var name: String? = null
            var size = -1L
            try {
                ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null).use { c ->
                    if (c != null && c.moveToFirst()) {
                        val n = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                        val s = c.getColumnIndex(OpenableColumns.SIZE)
                        if (n >= 0 && !c.isNull(n)) name = c.getString(n)
                        if (s >= 0 && !c.isNull(s)) size = c.getLong(s)
                    }
                }
            } catch (_: Exception) {
                // (an app that does not tell the name, or throws unexpectedly: the file may still open)
            }
            if (size > MAX_BYTES) return JSONObject().put("problem", "size")
            var kind = type
            try {
                if (ending(kind) == null) kind = ctx.contentResolver.getType(uri)
                data = ctx.contentResolver.openInputStream(uri)
            } catch (_: Exception) {
                // (gone, no longer lent to this app, or buggy provider — GrapheneOS PdfViewer 8a599a15)
            }
            if (data == null) return JSONObject().put("problem", "read")
            return JSONObject().put("files", JSONArray().put(JSONObject().put("name", clean(name, ending(kind)))))
        }
    }

    private fun ending(type: String?): String? = TYPES.entries.firstOrNull { it.key.equals(type, ignoreCase = true) }?.value

    /** A name to show and to tell the kind of file by: no folder, no control or direction-changing characters, not endless; with the
     *  ending of its type when it has none that says what it is. */
    private fun clean(name: String?, ending: String?): String {
        var n = name ?: ""
        n = n.substring(max(n.lastIndexOf('/'), n.lastIndexOf('\\')) + 1).replace(UNSHOWN, "").trim { it <= ' ' }
        if (n.length > 200) n = n.substring(n.length - 200)
        if (n.isEmpty()) n = "فایل"
        val dot = n.lastIndexOf('.')
        val told = dot > 0 && n.substring(dot).lowercase(Locale.ROOT) in ENDINGS
        return if (told || ending == null) n else n + ending
    }
}
