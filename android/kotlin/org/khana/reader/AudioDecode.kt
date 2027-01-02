package org.khana.reader

import android.content.Context
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.SystemClock
import android.util.Log
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.max
import kotlin.math.min

/**
 * A voice sample in any format the phone can play (M4A, MP3, AAC, FLAC…) -> 16-bit PCM WAV at its
 * own rate and channels, for «صدای من» (the Mac does this with afconvert; the Rust core then makes it
 * mono 24 kHz). Decoded by Android's own MediaCodec, from a private temporary file.
 */
internal object AudioDecode {
    private const val MAX_SECONDS = 120L
    private const val MAX_PCM_BYTES = 24 * 1024 * 1024
    private const val DECODE_TIMEOUT_MS = 15_000L
    private const val MAX_ITERATIONS = 50_000

    /** Collects decoded PCM chunks without resizing/copying arrays, so every byte is wiped in finally. */
    private class WipingChunks {
        private val chunks = ArrayList<ByteArray>()
        var size = 0
            private set

        fun append(src: ByteBuffer, offset: Int, len: Int) {
            if (len <= 0) return
            val chunk = ByteArray(len)
            src.position(offset)
            src.get(chunk)
            chunks.add(chunk)
            size += len
        }

        fun toWav(rate: Int, channels: Int): ByteArray {
            val h = ByteBuffer.allocate(44 + size).order(ByteOrder.LITTLE_ENDIAN)
            h.put("RIFF".toByteArray()).putInt(36 + size).put("WAVE".toByteArray())
            h.put("fmt ".toByteArray()).putInt(16).putShort(1).putShort(channels.toShort()).putInt(rate)
                .putInt(rate * channels * 2).putShort((channels * 2).toShort()).putShort(16)
            h.put("data".toByteArray()).putInt(size)
            for (c in chunks) h.put(c)
            return h.array()
        }

        fun wipe() {
            for (c in chunks) c.fill(0)
            chunks.clear()
            size = 0
        }
    }

    internal fun wipeAndDelete(f: File?) {
        if (f == null || !f.isFile) return
        try {
            RandomAccessFile(f, "rw").use { raf ->
                val zeros = ByteArray(8192)
                var rem = raf.length()
                raf.seek(0)
                while (rem > 0) {
                    val w = min(zeros.size.toLong(), rem).toInt()
                    raf.write(zeros, 0, w)
                    rem -= w
                }
                raf.fd.sync()
            }
        } catch (_: Exception) {
        } finally {
            f.delete()
        }
    }

    private fun usable(rate: Int, channels: Int): Boolean = rate in 8000..192_000 && channels in 1..8

    fun toWav(ctx: Context, data: ByteArray): ByteArray? {
        var tmp: File? = null
        val ex = MediaExtractor()
        var codec: MediaCodec? = null
        val pcm = WipingChunks()
        try {
            // («khana-»: if the app is stopped by force while decoding, the core's sweep of the cache at the next start, and «forget
            // everything», remove this copy of the reader's voice too: app::sweep_temp takes every «khana-» file there)
            tmp = File.createTempFile("khana-voice", ".in", ctx.cacheDir)
            tmp.writeBytes(data)
            ex.setDataSource(tmp.path)
            val track = (0 until ex.trackCount).firstOrNull { ex.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true } ?: return null
            val fmt = ex.getTrackFormat(track)
            ex.selectTrack(track)
            val c = MediaCodec.createDecoderByType(fmt.getString(MediaFormat.KEY_MIME)!!)
            codec = c
            c.configure(fmt, null, null, 0)
            c.start()
            var rate = fmt.getInteger(MediaFormat.KEY_SAMPLE_RATE)
            var channels = fmt.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
            if (!usable(rate, channels)) return null
            val info = MediaCodec.BufferInfo()
            var inputDone = false
            var outputDone = false
            val deadline = SystemClock.elapsedRealtime() + DECODE_TIMEOUT_MS
            var iters = 0
            while (!outputDone) {
                if (++iters > MAX_ITERATIONS || SystemClock.elapsedRealtime() > deadline) return null
                if (!inputDone) {
                    val at = c.dequeueInputBuffer(10_000)
                    if (at >= 0) {
                        val n = c.getInputBuffer(at)?.let { ex.readSampleData(it, 0) } ?: -1
                        if (n < 0) {
                            c.queueInputBuffer(at, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            inputDone = true
                        } else {
                            c.queueInputBuffer(at, 0, n, ex.sampleTime, 0)
                            ex.advance()
                        }
                    }
                }
                val at = c.dequeueOutputBuffer(info, 10_000)
                if (at == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    rate = c.outputFormat.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                    channels = c.outputFormat.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                    if (!usable(rate, channels)) return null
                } else if (at >= 0) {
                    val b = c.getOutputBuffer(at)
                    if (b != null && info.size > 0) {
                        val take = min(info.size, max(0, MAX_PCM_BYTES - pcm.size))
                        if (take > 0) pcm.append(b, info.offset, take)
                    }
                    c.releaseOutputBuffer(at, false)
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) outputDone = true
                    val maxByTime = min(MAX_PCM_BYTES.toLong(), MAX_SECONDS * rate * channels * 2L)
                    if (pcm.size >= maxByTime) outputDone = true
                }
            }
            return pcm.toWav(rate, channels)
        } catch (e: Exception) {
            Log.w("Khana", "decoding the voice sample failed: " + e.javaClass.simpleName)
            return null
        } finally {
            pcm.wipe()
            codec?.let {
                try { it.stop() } catch (_: Exception) { }
                it.release()
            }
            ex.release()
            wipeAndDelete(tmp)
        }
    }
}
