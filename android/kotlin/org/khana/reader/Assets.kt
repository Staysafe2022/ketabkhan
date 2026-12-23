package org.khana.reader

import android.content.Context
import android.content.res.AssetManager
import java.io.File
import java.io.IOException

/**
 * The reader page and the models are in the APK (assets/app, listed in assets/app.files); the
 * speech, recognition and translation libraries read them as files, so they are copied once into
 * the app's private storage (again only after the app is updated). A copy is made beside the old
 * one and put in its place when complete, so an interrupted start leaves nothing half made.
 */
internal object Assets {
    @Throws(IOException::class)
    fun unpack(ctx: Context, dest: File, version: String) {
        val mark = File(dest, ".version")
        if (mark.isFile && mark.readText() == version) return
        val tmp = File(dest.path + ".new")
        delete(tmp)
        val am = ctx.assets
        val buf = ByteArray(1 shl 20)
        am.open("app.files").bufferedReader().use { list ->
            for (line in list.lineSequence()) {
                if (line.isEmpty()) continue
                val tab = line.indexOf('\t')
                val rel = if (tab < 0) line else line.substring(0, tab)
                if (rel.startsWith("/") || rel.contains("..")) throw IOException("bad asset name $rel")
                val out = File(tmp, rel)
                out.parentFile?.mkdirs()
                val want = if (tab < 0) -1L else line.substring(tab + 1).toLong()
                var got = 0L
                am.open("app/$rel", AssetManager.ACCESS_STREAMING).use { from ->
                    out.outputStream().use { o ->
                        while (true) {
                            val n = from.read(buf)
                            if (n <= 0) break
                            o.write(buf, 0, n)
                            got += n
                        }
                    }
                }
                if (want >= 0 && got != want) throw IOException("$rel: $got of $want bytes")
            }
        }
        File(tmp, ".version").writeText(version)
        delete(dest)
        if (!tmp.renameTo(dest)) throw IOException("cannot put the app's files in place")
    }

    private fun delete(f: File) {
        f.listFiles()?.forEach { delete(it) }
        f.delete()
    }
}
