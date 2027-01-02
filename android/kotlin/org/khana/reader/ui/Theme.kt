package org.khana.reader.ui

import android.app.AlertDialog
import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.roundToInt

/**
 * Central tracker and window-security guard for every native AlertDialog:
 *  - Applies FLAG_SECURE + tapjacking + Android 14+ accessibility protection to dialog Windows
 *    (Android AlertDialogs create separate Windows and do not inherit Activity FLAG_SECURE).
 *  - Dismisses every open dialog immediately on App Lock or Activity destroy.
 */
internal object DialogGuard {
    @Volatile var screenSecure: Boolean = true
    private val active = ArrayList<AlertDialog>()

    fun show(builder: AlertDialog.Builder, forceSecure: Boolean = false, onDismiss: (() -> Unit)? = null): AlertDialog {
        val dlg = builder.create()
        val secure = forceSecure || screenSecure
        dlg.setOnDismissListener {
            active.remove(dlg)
            onDismiss?.invoke()
        }
        dlg.show()
        dlg.window?.let { w ->
            if (secure) w.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            else w.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            w.decorView.filterTouchesWhenObscured = true
            if (Build.VERSION.SDK_INT >= 34) {
                w.decorView.setAccessibilityDataSensitive(
                    if (secure) View.ACCESSIBILITY_DATA_SENSITIVE_YES else View.ACCESSIBILITY_DATA_SENSITIVE_AUTO
                )
            }
        }
        active.add(dlg)
        return dlg
    }

    fun dismissAll() {
        val copy = ArrayList(active)
        active.clear()
        for (d in copy) {
            try { if (d.isShowing) d.dismiss() } catch (_: Throwable) { }
        }
    }
}

/**
 * Pure-Android RTL Persian design system for Ketab Khan:
 * 5 accessible themes (light, sepia, dark, black, high-contrast black-yellow),
 * Low-Vision mode, dynamic font size & line height, Vazirmatn typeface,
 * and GrapheneOS View-level privacy/tapjacking defaults on every control.
 */
internal class Theme(ctx: Context) {
    val regular: Typeface = try {
        Typeface.createFromAsset(ctx.assets, "fonts/Vazirmatn.ttf")
    } catch (_: RuntimeException) {
        Typeface.DEFAULT
    }
    val bold: Typeface = Typeface.create(regular, Typeface.BOLD)
    val density: Float = ctx.resources.displayMetrics.density

    var name: String = "dark"
    var lowVision: Boolean = false
    var fontSizeSp: Float = 19f
    var lineMult: Float = 1.7f

    var bg: Int = Color.rgb(18, 22, 29)
    var surface: Int = Color.rgb(27, 33, 43)
    var surfaceAlt: Int = Color.rgb(36, 44, 58)
    var ink: Int = Color.rgb(236, 240, 246)
    var inkMuted: Int = Color.rgb(160, 172, 190)
    var accent: Int = Color.rgb(79, 163, 255)
    var accentInk: Int = Color.rgb(12, 18, 28)
    var border: Int = Color.rgb(52, 62, 80)
    var highlightBg: Int = Color.argb(72, 79, 163, 255)
    var highlightWordBg: Int = Color.argb(140, 255, 200, 64)
    var danger: Int = Color.rgb(239, 98, 98)
    var ok: Int = Color.rgb(76, 196, 128)

    fun apply(themeName: String, lowVis: Boolean, fontSp: Float, lineH: Float) {
        name = themeName
        lowVision = lowVis
        fontSizeSp = fontSp.coerceIn(14f, 38f)
        lineMult = lineH.coerceIn(1.25f, 2.3f)
        when (themeName) {
            "light" -> {
                bg = Color.rgb(248, 248, 246)
                surface = Color.WHITE
                surfaceAlt = Color.rgb(236, 239, 244)
                ink = Color.rgb(24, 28, 34)
                inkMuted = Color.rgb(94, 102, 114)
                accent = Color.rgb(26, 108, 208)
                accentInk = Color.WHITE
                border = Color.rgb(212, 218, 226)
                highlightBg = Color.argb(56, 26, 108, 208)
                highlightWordBg = Color.argb(130, 255, 215, 70)
                danger = Color.rgb(198, 40, 40)
                ok = Color.rgb(34, 134, 72)
            }
            "sepia" -> {
                bg = Color.rgb(244, 236, 220)
                surface = Color.rgb(250, 244, 232)
                surfaceAlt = Color.rgb(233, 222, 202)
                ink = Color.rgb(46, 36, 24)
                inkMuted = Color.rgb(112, 95, 72)
                accent = Color.rgb(146, 86, 34)
                accentInk = Color.WHITE
                border = Color.rgb(212, 197, 173)
                highlightBg = Color.argb(54, 146, 86, 34)
                highlightWordBg = Color.argb(130, 242, 192, 68)
                danger = Color.rgb(184, 48, 40)
                ok = Color.rgb(52, 126, 68)
            }
            "black" -> {
                bg = Color.BLACK
                surface = Color.rgb(16, 16, 18)
                surfaceAlt = Color.rgb(28, 28, 32)
                ink = Color.rgb(235, 235, 235)
                inkMuted = Color.rgb(156, 156, 164)
                accent = Color.rgb(96, 176, 255)
                accentInk = Color.BLACK
                border = Color.rgb(48, 48, 56)
                highlightBg = Color.argb(72, 96, 176, 255)
                highlightWordBg = Color.argb(148, 255, 206, 64)
                danger = Color.rgb(242, 102, 102)
                ok = Color.rgb(86, 206, 134)
            }
            "hc", "highContrast", "blackYellow" -> {
                bg = Color.BLACK
                surface = Color.rgb(14, 14, 14)
                surfaceAlt = Color.rgb(28, 28, 0)
                ink = Color.rgb(255, 234, 48)
                inkMuted = Color.rgb(236, 212, 110)
                accent = Color.rgb(255, 234, 48)
                accentInk = Color.BLACK
                border = Color.rgb(255, 234, 48)
                highlightBg = Color.argb(90, 255, 234, 48)
                highlightWordBg = Color.argb(190, 0, 220, 255)
                danger = Color.rgb(255, 112, 112)
                ok = Color.rgb(112, 255, 148)
            }
            else -> {
                bg = Color.rgb(18, 22, 29)
                surface = Color.rgb(27, 33, 43)
                surfaceAlt = Color.rgb(36, 44, 58)
                ink = Color.rgb(236, 240, 246)
                inkMuted = Color.rgb(160, 172, 190)
                accent = Color.rgb(79, 163, 255)
                accentInk = Color.rgb(12, 18, 28)
                border = Color.rgb(52, 62, 80)
                highlightBg = Color.argb(72, 79, 163, 255)
                highlightWordBg = Color.argb(140, 255, 200, 64)
                danger = Color.rgb(239, 98, 98)
                ok = Color.rgb(76, 196, 128)
            }
        }
    }

    fun dp(v: Int): Int = (v * density).roundToInt()

    fun uiTextSp(base: Float): Float = if (lowVision) base + 3f else base

    fun rounded(fill: Int, radiusDp: Int = 12, strokeColor: Int = border, strokeDp: Int = 1): GradientDrawable =
        GradientDrawable().apply {
            setColor(fill)
            cornerRadius = dp(radiusDp).toFloat()
            if (strokeDp > 0) setStroke(dp(strokeDp), strokeColor)
        }

    fun rtl(v: View): View {
        v.layoutDirection = View.LAYOUT_DIRECTION_RTL
        v.filterTouchesWhenObscured = true
        return v
    }

    fun label(ctx: Context, text: String, sp: Float = 15f, boldText: Boolean = false, muted: Boolean = false): TextView =
        TextView(ctx).apply {
            rtl(this)
            this.text = text
            textSize = uiTextSp(sp)
            typeface = if (boldText) bold else regular
            setTextColor(if (muted) inkMuted else ink)
            textDirection = View.TEXT_DIRECTION_RTL
        }

    fun button(ctx: Context, text: String, primary: Boolean = false, dangerBtn: Boolean = false, onClick: () -> Unit): Button =
        Button(ctx).apply {
            rtl(this)
            this.text = text
            isAllCaps = false
            typeface = bold
            textSize = uiTextSp(14f)
            val fill = when {
                dangerBtn -> danger
                primary -> accent
                else -> surfaceAlt
            }
            val fg = when {
                dangerBtn -> Color.WHITE
                primary -> accentInk
                else -> ink
            }
            setTextColor(fg)
            background = rounded(fill, 10, if (primary || dangerBtn) fill else border, if (lowVision) 2 else 1)
            val ph = dp(if (lowVision) 16 else 12)
            val pv = dp(if (lowVision) 12 else 8)
            setPadding(ph, pv, ph, pv)
            minHeight = dp(if (lowVision) 50 else 42)
            minWidth = dp(44)
            setOnClickListener { onClick() }
        }

    fun secureInput(ctx: Context, hint: String, password: Boolean = false, multiline: Boolean = false): EditText =
        EditText(ctx).apply {
            rtl(this)
            this.hint = hint
            setHintTextColor(inkMuted)
            setTextColor(ink)
            typeface = regular
            textSize = uiTextSp(16f)
            background = rounded(surfaceAlt, 10, border, if (lowVision) 2 else 1)
            setPadding(dp(12), dp(10), dp(12), dp(10))
            inputType = when {
                password -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
                multiline -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                else -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            }
            imeOptions = imeOptions or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
            if (Build.VERSION.SDK_INT >= 30) importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO
            textDirection = if (password) View.TEXT_DIRECTION_LTR else View.TEXT_DIRECTION_RTL
            gravity = if (multiline) (Gravity.TOP or Gravity.START) else (Gravity.CENTER_VERTICAL or Gravity.START)
        }

    fun card(ctx: Context): LinearLayout = LinearLayout(ctx).apply {
        rtl(this)
        orientation = LinearLayout.VERTICAL
        background = rounded(surface, 14, border, if (lowVision) 2 else 1)
        setPadding(dp(14), dp(12), dp(14), dp(12))
    }

    fun divider(ctx: Context): View = View(ctx).apply {
        setBackgroundColor(border)
        layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)).apply {
            topMargin = dp(8)
            bottomMargin = dp(8)
        }
    }

    companion object {
        fun faDigits(s: String): String {
            val out = StringBuilder(s.length)
            for (c in s) out.append(if (c in '0'..'9') ('۰' + (c - '0')) else c)
            return out.toString()
        }

        fun faDigits(n: Int): String = faDigits(n.toString())
    }
}
