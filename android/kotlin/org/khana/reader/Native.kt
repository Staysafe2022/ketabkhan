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

    /** Runs [block] with a fresh copy of the IPC token and wipes the token bytes before returning. */
    inline fun <T> withToken(block: (ByteArray?) -> T): T {
        val tok = token()
        return try {
            block(tok)
        } finally {
            tok?.fill(0)
        }
    }

    /** One request to the core, its raw reply left unread. */
    fun send(method: String, path: String, query: String, token: ByteArray?, body: ByteArray?): ByteArray? =
        handle(utf8(method), utf8(path), utf8(query), token, body)

    /** One request to the core and its reply. */
    fun ask(method: String, path: String, query: String, token: ByteArray?, body: ByteArray?): Reply =
        Reply(send(method, path, query, token, body))

    /** A reply of Native.handle: status and body (headers are skipped without extra allocation). */
    class Reply(r: ByteArray?) {
        val status: Int
        val body: ByteArray

        init {
            if (r == null || r.size < 8) {
                status = 500
                body = ByteArray(0)
                r?.fill(0)
            } else {
                var parsedStatus = 500
                var parsedBody = ByteArray(0)
                try {
                    val b = ByteBuffer.wrap(r).order(ByteOrder.LITTLE_ENDIAN)
                    parsedStatus = b.getInt()
                    val n = b.getInt()
                    if (n in 0..256) {
                        var valid = true
                        repeat(n) {
                            if (valid && (!skipField(b) || !skipField(b))) valid = false
                        }
                        if (valid) {
                            parsedBody = ByteArray(b.remaining())
                            b.get(parsedBody)
                        } else {
                            parsedStatus = 500
                        }
                    } else {
                        parsedStatus = 500
                    }
                } catch (_: RuntimeException) {
                    parsedStatus = 500
                    parsedBody.fill(0)
                    parsedBody = ByteArray(0)
                } finally {
                    r.fill(0) // (the reply as it came from the core: always wiped, even if truncated)
                }
                status = parsedStatus
                body = parsedBody
            }
        }

        private fun skipField(b: ByteBuffer): Boolean {
            if (b.remaining() < 4) return false
            val len = b.getInt()
            if (len < 0 || len > b.remaining()) return false
            b.position(b.position() + len)
            return true
        }
    }
}
