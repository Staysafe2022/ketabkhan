package org.khana.reader.ui

import android.app.AlertDialog
import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.text.InputType
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.util.Locale
import kotlin.math.max
import kotlin.math.roundToInt

/**
 * Central tracker, theming pass, and window-security guard for every native AlertDialog:
 *  - Applies FLAG_SECURE + tapjacking + Android 14+ accessibility protection to dialog Windows
 *    (Android AlertDialogs create separate Windows and do not inherit Activity FLAG_SECURE).
 *  - Styles the dialog window surface, title, message, action buttons, and list items to match
 *    the active Theme so Light/Sepia/Dark/Night/Black/High-Contrast modes always maintain high contrast.
 *  - Dismisses every open dialog immediately on App Lock or Activity destroy.
 */
internal object DialogGuard {
    private const val OBSCURED_TOUCH_MASK = MotionEvent.FLAG_WINDOW_IS_OBSCURED or 0x2 // FLAG_WINDOW_IS_PARTIALLY_OBSCURED (API 29+)
    @Volatile var screenSecure: Boolean = true
    @Volatile var currentTheme: Theme? = null
    private val active = ArrayList<AlertDialog>()

    fun isObscuredTouch(ev: MotionEvent?): Boolean =
        ev != null && (ev.flags and OBSCURED_TOUCH_MASK) != 0

    private fun applyWindowSecurity(w: Window, secure: Boolean) {
        if (secure) w.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        else w.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        w.decorView.filterTouchesWhenObscured = true
        if (Build.VERSION.SDK_INT >= 31) w.setHideOverlayWindows(true)
        if (Build.VERSION.SDK_INT >= 34) {
            w.decorView.setAccessibilityDataSensitive(
                if (secure) View.ACCESSIBILITY_DATA_SENSITIVE_YES else View.ACCESSIBILITY_DATA_SENSITIVE_AUTO
            )
        }
    }

    fun updateScreenSecurity(secure: Boolean) {
        screenSecure = secure
        for (d in ArrayList(active)) {
            try {
                d.window?.let { applyWindowSecurity(it, secure) }
            } catch (_: Throwable) {
            }
        }
    }

    fun show(builder: AlertDialog.Builder, forceSecure: Boolean = false, onDismiss: (() -> Unit)? = null): AlertDialog {
        val dlg = builder.create()
        val secure = forceSecure || screenSecure
        dlg.setOnDismissListener {
            active.remove(dlg)
            onDismiss?.invoke()
        }
        dlg.window?.let { w ->
            applyWindowSecurity(w, secure)
            val orig = w.callback
            if (orig != null) {
                w.callback = object : Window.Callback by orig {
                    override fun dispatchTouchEvent(ev: MotionEvent?): Boolean {
                        if (isObscuredTouch(ev)) return true
                        return orig.dispatchTouchEvent(ev)
                    }
                }
            }
        }
        dlg.show()
        currentTheme?.let { applyThemeToDialog(dlg, it) }
        active.add(dlg)
        return dlg
    }

    private fun applyThemeToDialog(dlg: AlertDialog, t: Theme) {
        try {
            dlg.window?.let { w ->
                w.setBackgroundDrawable(t.rounded(t.surface, 16, t.border, if (t.lowVision) 2 else 1))
                w.decorView.layoutDirection = View.LAYOUT_DIRECTION_RTL
            }
            val titleId = dlg.context.resources.getIdentifier("alertTitle", "id", "android")
            if (titleId != 0) {
                (dlg.findViewById<View>(titleId) as? TextView)?.apply {
                    setTextColor(t.ink)
                    typeface = t.bold
                    textSize = t.uiTextSp(17f)
                    textDirection = View.TEXT_DIRECTION_FIRST_STRONG_RTL
                    layoutDirection = View.LAYOUT_DIRECTION_RTL
                }
            }
            (dlg.findViewById<View>(android.R.id.message) as? TextView)?.apply {
                setTextColor(t.ink)
                typeface = t.regular
                textSize = t.uiTextSp(15f)
                textDirection = View.TEXT_DIRECTION_FIRST_STRONG_RTL
            }
            for (which in intArrayOf(AlertDialog.BUTTON_POSITIVE, AlertDialog.BUTTON_NEGATIVE, AlertDialog.BUTTON_NEUTRAL)) {
                dlg.getButton(which)?.apply {
                    setTextColor(if (which == AlertDialog.BUTTON_POSITIVE) t.accent else t.ink)
                    typeface = t.bold
                    isAllCaps = false
                    textSize = t.uiTextSp(14f)
                }
            }
            dlg.listView?.let { lv ->
                lv.setBackgroundColor(t.surface)
                lv.divider = ColorDrawable(t.border)
                lv.dividerHeight = t.dp(1)
                lv.layoutDirection = View.LAYOUT_DIRECTION_RTL
                lv.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
                    for (i in 0 until lv.childCount) {
                        val tv = lv.getChildAt(i) as? TextView ?: continue
                        tv.setTextColor(t.ink)
                        tv.typeface = t.regular
                        tv.textSize = t.uiTextSp(15f)
                        tv.textDirection = View.TEXT_DIRECTION_FIRST_STRONG_RTL
                        tv.gravity = Gravity.CENTER_VERTICAL or Gravity.START
                    }
                }
            }
        } catch (_: Throwable) {
        }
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
 * 6 accessible themes (light, sepia, dark, night, black OLED, high-contrast black-yellow),
 * Vazirmatn (variable weight) + Noto Naskh Arabic + system fonts,
 * Low-Vision mode, dynamic font size & line height,
 * and GrapheneOS View-level privacy/tapjacking defaults on every control.
 */
internal class Theme(ctx: Context) {
    private val appCtx = ctx.applicationContext
    private val vazirReg: Typeface = loadVazirWeight(400)
    private val vazirDemi: Typeface = loadVazirWeight(580)
    private val vazirBold: Typeface = loadVazirWeight(700)
    private val vazirMed: Typeface = loadVazirWeight(600)
    private val vazirHeavy: Typeface = loadVazirWeight(800)
    private val vazirLight: Typeface = loadVazirWeight(300)
    private val naskhReg: Typeface = loadAssetFont("fonts/NotoNaskhArabic-Regular.ttf", vazirReg)
    private val naskhBold: Typeface = loadAssetFont("fonts/NotoNaskhArabic-Bold.ttf", vazirBold)

    var regular: Typeface = vazirReg
    var bold: Typeface = vazirBold
    var fontName: String = "vazir"
    val density: Float = ctx.resources.displayMetrics.density

    var lowVision: Boolean = false
    var boldText: Boolean = false
    var fontSizeSp: Float = 19f
    var lineMult: Float = 1.7f
    var isLightBg: Boolean = false

    var bg: Int = Color.rgb(18, 22, 29)
    var surface: Int = Color.rgb(27, 33, 43)
    var surfaceAlt: Int = Color.rgb(36, 44, 58)
    var ink: Int = Color.rgb(236, 240, 246)
    var inkMuted: Int = Color.rgb(160, 172, 190)
    var accent: Int = Color.rgb(79, 163, 255)
    var accentInk: Int = Color.rgb(12, 18, 28)
    var border: Int = Color.rgb(52, 62, 80)
    var highlightBg: Int = Color.argb(72, 79, 163, 255)
    var highlightWordBg: Int = Color.rgb(255, 206, 64)
    var highlightWordInk: Int = Color.BLACK
    var danger: Int = Color.rgb(239, 98, 98)
    var dangerInk: Int = Color.BLACK

    private fun loadAssetFont(path: String, fallback: Typeface): Typeface = try {
        Typeface.createFromAsset(appCtx.assets, path)
    } catch (_: RuntimeException) {
        fallback
    }

    private fun loadVazirWeight(weight: Int): Typeface = try {
        Typeface.Builder(appCtx.assets, "fonts/Vazirmatn.ttf")
            .setFontVariationSettings("'wght' $weight")
            .build()
    } catch (_: RuntimeException) {
        try {
            val base = Typeface.createFromAsset(appCtx.assets, "fonts/Vazirmatn.ttf")
            if (weight >= 650) Typeface.create(base, Typeface.BOLD) else base
        } catch (_: RuntimeException) {
            if (weight >= 650) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
        }
    }

    fun applyFont(name: String) {
        fontName = name.lowercase(Locale.ROOT)
        when (fontName) {
            "vazirbold" -> { regular = vazirMed; bold = vazirHeavy }
            "vazirlight" -> { regular = vazirLight; bold = vazirMed }
            "naskh" -> { regular = naskhReg; bold = naskhBold }
            "system" -> { regular = Typeface.DEFAULT; bold = Typeface.DEFAULT_BOLD }
            else -> { fontName = "vazir"; regular = vazirReg; bold = vazirBold }
        }
    }

    fun apply(
        themeName: String,
        lowVis: Boolean,
        fontSp: Float,
        lineH: Float,
        isNight: Boolean = false,
        font: String = fontName,
        boldTextWeight: Boolean = false,
    ) {
        applyFont(font)
        lowVision = lowVis
        boldText = boldTextWeight
        fontSizeSp = fontSp.coerceIn(14f, 44f)
        lineMult = lineH.coerceIn(1.25f, 3.0f)
        val raw = themeName.lowercase(Locale.ROOT)
        val resolved = if (raw == "auto" || raw.isEmpty()) {
            if (isNight) "dark" else "light"
        } else {
            raw
        }
        when (resolved) {
            "light", "modern", "glass", "depth" -> {
                isLightBg = true
                bg = Color.rgb(248, 248, 246)
                surface = Color.WHITE
                surfaceAlt = Color.rgb(236, 239, 244)
                ink = Color.rgb(24, 28, 34)
                inkMuted = Color.rgb(86, 94, 106)
                accent = Color.rgb(163, 32, 58)
                accentInk = Color.WHITE
                border = Color.rgb(206, 212, 222)
                highlightBg = Color.argb(46, 163, 32, 58)
                highlightWordBg = Color.rgb(255, 222, 89)
                highlightWordInk = Color.BLACK
                danger = Color.rgb(185, 28, 28)
                dangerInk = Color.WHITE
            }
            "sepia" -> {
                isLightBg = true
                bg = Color.rgb(244, 236, 220)
                surface = Color.rgb(250, 244, 232)
                surfaceAlt = Color.rgb(233, 222, 202)
                ink = Color.rgb(46, 36, 24)
                inkMuted = Color.rgb(104, 86, 64)
                accent = Color.rgb(142, 74, 26)
                accentInk = Color.WHITE
                border = Color.rgb(206, 190, 164)
                highlightBg = Color.argb(52, 146, 86, 34)
                highlightWordBg = Color.rgb(246, 200, 76)
                highlightWordInk = Color.BLACK
                danger = Color.rgb(176, 36, 32)
                dangerInk = Color.WHITE
            }
            "night" -> {
                isLightBg = false
                bg = Color.rgb(27, 24, 21)
                surface = Color.rgb(38, 33, 29)
                surfaceAlt = Color.rgb(50, 43, 37)
                ink = Color.rgb(237, 227, 212)
                inkMuted = Color.rgb(178, 164, 146)
                accent = Color.rgb(229, 169, 106)
                accentInk = Color.rgb(26, 20, 14)
                border = Color.rgb(72, 62, 53)
                highlightBg = Color.argb(66, 229, 169, 106)
                highlightWordBg = Color.rgb(244, 196, 84)
                highlightWordInk = Color.BLACK
                danger = Color.rgb(242, 112, 104)
                dangerInk = Color.BLACK
            }
            "black", "modernblack" -> {
                isLightBg = false
                bg = Color.BLACK
                surface = Color.rgb(16, 16, 18)
                surfaceAlt = Color.rgb(28, 28, 32)
                ink = Color.rgb(235, 235, 235)
                inkMuted = Color.rgb(160, 160, 168)
                accent = Color.rgb(242, 139, 156)
                accentInk = Color.BLACK
                border = Color.rgb(54, 54, 62)
                highlightBg = Color.argb(72, 242, 139, 156)
                highlightWordBg = Color.rgb(255, 212, 74)
                highlightWordInk = Color.BLACK
                danger = Color.rgb(248, 113, 113)
                dangerInk = Color.BLACK
            }
            "hc", "highcontrast", "blackyellow" -> {
                isLightBg = false
                bg = Color.BLACK
                surface = Color.rgb(14, 14, 14)
                surfaceAlt = Color.rgb(28, 28, 0)
                ink = Color.rgb(255, 234, 48)
                inkMuted = Color.rgb(236, 212, 110)
                accent = Color.rgb(255, 234, 48)
                accentInk = Color.BLACK
                border = Color.rgb(255, 234, 48)
                highlightBg = Color.argb(90, 255, 234, 48)
                highlightWordBg = Color.rgb(0, 224, 255)
                highlightWordInk = Color.BLACK
                danger = Color.rgb(255, 116, 116)
                dangerInk = Color.BLACK
            }
            else -> {
                isLightBg = false
                bg = Color.rgb(18, 22, 29)
                surface = Color.rgb(27, 33, 43)
                surfaceAlt = Color.rgb(36, 44, 58)
                ink = Color.rgb(236, 240, 246)
                inkMuted = Color.rgb(164, 176, 194)
                accent = Color.rgb(242, 139, 156)
                accentInk = Color.rgb(22, 12, 16)
                border = Color.rgb(54, 64, 82)
                highlightBg = Color.argb(66, 242, 139, 156)
                highlightWordBg = Color.rgb(255, 212, 74)
                highlightWordInk = Color.BLACK
                danger = Color.rgb(248, 113, 113)
                dangerInk = Color.BLACK
            }
        }
        DialogGuard.currentTheme = this
    }

    fun dp(v: Int): Int = (v * density).roundToInt()

    fun uiTextSp(base: Float): Float = if (lowVision) base + 3f else base

    /** Book reading text size: enforces at least 28sp in Low-Vision mode. */
    fun bookTextSp(): Float = if (lowVision) max(fontSizeSp, 28f) else fontSizeSp

    /** Dyslexia-friendly reading weight when boldText is enabled. */
    fun bookTypeface(): Typeface = if (boldText) {
        if (fontName == "vazir" || fontName == "vazirlight") vazirDemi else bold
    } else regular

    /** Book line-height multiplier: enforces comfortable spacing in Low-Vision mode. */
    fun bookLineMult(): Float = if (lowVision) max(lineMult, 2.2f) else lineMult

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
            textDirection = View.TEXT_DIRECTION_FIRST_STRONG_RTL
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
                dangerBtn -> dangerInk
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

    /** Shows a fully themed, accessible RTL list picker dialog (replaces unstyled PopupMenu/setItems). */
    fun showThemedList(ctx: Context, title: String, items: List<String>, onPick: (Int) -> Unit): AlertDialog {
        val scroll = ScrollView(ctx).apply { rtl(this); setBackgroundColor(surface) }
        val col = LinearLayout(ctx).apply {
            rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12), dp(8), dp(12), dp(8))
        }
        scroll.addView(col)
        var dlgRef: AlertDialog? = null
        items.forEachIndexed { idx, item ->
            val btn = button(ctx, item) {
                dlgRef?.dismiss()
                onPick(idx)
            }.apply {
                gravity = Gravity.CENTER_VERTICAL or Gravity.START
                textDirection = View.TEXT_DIRECTION_FIRST_STRONG_RTL
            }
            col.addView(btn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = dp(6)
            })
        }
        dlgRef = DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle(title)
                .setView(scroll)
                .setNegativeButton("بستن", null)
        )
        return dlgRef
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
            textDirection = if (password) View.TEXT_DIRECTION_LTR else View.TEXT_DIRECTION_FIRST_STRONG_RTL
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
