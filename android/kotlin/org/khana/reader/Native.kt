package org.khana.reader

import java.nio.ByteBuffer
import java.nio.ByteOrder

/** The app's Rust core (libkhana.so, src/ffi/jni.rs): the same request handler as the Mac window's. */
internal object Native {
    init {
        System.loadLibrary("khana")
    }

    // (the core finds these by their names: static methods of this class, see proguard-rules.pro)
    @JvmStatic external fun init(dataDir: ByteArray, saveDir: ByteArray, webDir: ByteArray, modelsDir: ByteArray, onnxRuntime: ByteArray)
    @JvmStatic external fun token(): ByteArray?
    @JvmStatic external fun handle(method: ByteArray, path: ByteArray, query: ByteArray, token: ByteArray?, body: ByteArray?): ByteArray?
    @JvmStatic external fun takeEvents(): ByteArray?
    @JvmStatic external fun busy(): Boolean
    @JvmStatic external fun shutdown()

    fun utf8(s: String): ByteArray = s.toByteArray(Charsets.UTF_8)

    fun text(b: ByteArray?): String = if (b == null) "" else String(b, Charsets.UTF_8)

    /** One request to the core, its raw reply left unread. */
    fun send(method: String, path: String, query: String, token: ByteArray?, body: ByteArray?): ByteArray? =
        handle(utf8(method), utf8(path), utf8(query), token, body)

    /** One request to the core and its reply. */
    fun ask(method: String, path: String, query: String, token: ByteArray?, body: ByteArray?): Reply =
        Reply(send(method, path, query, token, body))

    /** A reply of Native.handle: status, headers (Content-Type first), body. */
    class Reply(r: ByteArray?) {
        val status: Int
        val headers: MutableMap<String, String> = LinkedHashMap()
        val body: ByteArray

        init {
            if (r == null || r.size < 8) {
                status = 500
                body = ByteArray(0)
            } else {
                val b = ByteBuffer.wrap(r).order(ByteOrder.LITTLE_ENDIAN)
                status = b.getInt()
                val n = b.getInt()
                if (n < 0 || n > 256) {
                    body = ByteArray(0)
                } else {
                    repeat(n) {
                        val k = string(b)
                        headers[k] = string(b)
                    }
                    body = ByteArray(b.remaining())
                    b.get(body)
                }
                r.fill(0) // (the reply as it came from the core: its text is in `body` now)
            }
        }

        private fun string(b: ByteBuffer): String {
            val s = ByteArray(b.getInt())
            b.get(s)
            return String(s, Charsets.UTF_8)
        }
    }
}
