package org.khana.reader

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.os.SystemClock
import android.webkit.WebResourceResponse
import java.io.ByteArrayInputStream
import org.json.JSONObject

/**
 * Shared Android security guards (GrapheneOS hardening):
 *  - Constant-time App Lock status queries (wiping IPC buffers in finally)
 *  - Sensitive clipboard handling (IS_SENSITIVE flag + 90-second auto-expiry + focus retry on lock)
 *  - Strict no-store / CSP / Permissions-Policy / COOP / CORP headers for the isolated pdf.js sandbox
 */
internal object Server {
    const val PDF_HOST = "khana-pdf.invalid"
    const val PDF_ORIGIN = "https://$PDF_HOST"

    private const val CLIP_LABEL = "Ketab Khan"
    private const val CLIP_LIFETIME_MS = 90_000L
    private val mainHandler = Handler(Looper.getMainLooper())
    private var clipboardExpiresAt = 0L
    private var clipboardGeneration = 0L

    private fun isLockedJson(body: ByteArray): Boolean = try {
        JSONObject(Native.text(body)).optBoolean("locked", true)
    } catch (_: Exception) {
        true
    }

    /** Whether App Lock is enabled and currently locked (fail-closed on any error). */
    fun isLocked(): Boolean = try {
        val r = Native.withToken { tok -> Native.ask("GET", "/api/lock_status", "", tok, null) }
        try {
            r.status != 200 || isLockedJson(r.body)
        } finally {
            r.body.fill(0)
        }
    } catch (_: Throwable) {
        true
    }

    fun clearClipboard(ctx: Context) {
        val app = ctx.applicationContext
        val wipe = {
            if (clipboardExpiresAt != 0L) clipboardExpiresAt = 1L
            tryClearClipboard(app)
        }
        if (Looper.myLooper() == Looper.getMainLooper()) wipe()
        else mainHandler.post(wipe)
    }

    fun clearExpiredClipboard(ctx: Context) {
        if (clipboardExpiresAt != 0L && SystemClock.elapsedRealtime() >= clipboardExpiresAt) {
            tryClearClipboard(ctx.applicationContext)
        }
    }

    private fun tryClearClipboard(ctx: Context) {
        val cm = ctx.getSystemService(ClipboardManager::class.java) ?: return
        try {
            val d = cm.primaryClipDescription ?: return
            if (d.label?.toString() == CLIP_LABEL) {
                if (Build.VERSION.SDK_INT >= 28) cm.clearPrimaryClip()
                else cm.setPrimaryClip(ClipData.newPlainText("", ""))
            }
            clipboardExpiresAt = 0
        } catch (_: Exception) {
            // Android 10+ hides clipboard when backgrounded; next focus retries because clipboardExpiresAt == 1L.
        }
    }

    /** Places text on the clipboard marked sensitive (hidden from previews on Android 13+) and auto-clears after 90s. */
    fun copySensitive(ctx: Context, text: String) {
        val app = ctx.applicationContext
        val cm = app.getSystemService(ClipboardManager::class.java) ?: return
        val clip = ClipData.newPlainText(CLIP_LABEL, text)
        clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
        mainHandler.post {
            try {
                if (isLocked()) return@post
                cm.setPrimaryClip(clip)
            } catch (_: Exception) {
                return@post
            }
            val generation = ++clipboardGeneration
            clipboardExpiresAt = SystemClock.elapsedRealtime() + CLIP_LIFETIME_MS
            mainHandler.postDelayed({ if (generation == clipboardGeneration) clearExpiredClipboard(app) }, CLIP_LIFETIME_MS)
        }
    }

    /** Stream wrapper that wipes its buffer when WebView finishes reading. */
    class WipingStream(b: ByteArray) : ByteArrayInputStream(b) {
        override fun close() = buf.fill(0)
    }

    fun refuse(): WebResourceResponse =
        WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", noStore(), ByteArrayInputStream(ByteArray(0)))

    fun noStore(): MutableMap<String, String> = hashMapOf(
        "Cache-Control" to "no-store",
        "X-Content-Type-Options" to "nosniff",
        "Referrer-Policy" to "no-referrer",
        "Cross-Origin-Opener-Policy" to "same-origin",
        "Cross-Origin-Resource-Policy" to "same-origin",
        "Origin-Agent-Cluster" to "?1",
        "Content-Security-Policy" to "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        "Permissions-Policy" to LOCKED_POWERS,
    )

    const val LOCKED_POWERS =
        "accelerometer=(), ambient-light-sensor=(), attribution-reporting=(), autoplay=(), battery=(), bluetooth=(), " +
            "browsing-topics=(), camera=(), clipboard-read=(), clipboard-write=(), compute-pressure=(), display-capture=(), " +
            "document-domain=(), encrypted-media=(), fullscreen=(), gamepad=(), geolocation=(), gyroscope=(), hid=(), " +
            "identity-credentials-get=(), idle-detection=(), interest-cohort=(), keyboard-map=(), local-fonts=(), " +
            "magnetometer=(), microphone=(), midi=(), otp-credentials=(), payment=(), picture-in-picture=(), " +
            "private-aggregation=(), publickey-credentials-get=(), screen-wake-lock=(), serial=(), speaker-selection=(), " +
            "storage-access=(), sync-xhr=(), usb=(), web-share=(), window-management=(), xr-spatial-tracking=()"
}
