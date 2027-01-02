package org.khana.reader.ui

import android.app.AlertDialog
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONObject

/**
 * Native App Lock screen (Unlock + Legacy Password Upgrade + Forgot/Erase)
 * and App Lock configuration dialogs for Settings > Security.
 */
internal class LockScreen(
    private val ctx: Context,
    private val theme: Theme,
    private val core: CoreClient,
    private val onUnlocked: () -> Unit,
    private val onForgotten: () -> Unit,
) {
    private val ui = Handler(Looper.getMainLooper())
    private var passInput: EditText? = null
    private var curInput: EditText? = null
    private var errLabel: TextView? = null
    private var waitRunnable: Runnable? = null

    fun buildView(upgradeMode: Boolean = false): View {
        val scroll = ScrollView(ctx).apply {
            theme.rtl(this)
            isFillViewport = true
            setBackgroundColor(theme.bg)
        }
        val box = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(theme.dp(24), theme.dp(32), theme.dp(24), theme.dp(32))
        }
        val card = theme.card(ctx).apply {
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
        }
        val title = theme.label(ctx, if (upgradeMode) "ارتقای رمز قفل برنامه" else "کتاب‌خوان قفل است", 20f, boldText = true).apply {
            gravity = Gravity.CENTER
        }
        val sub = theme.label(
            ctx,
            if (upgradeMode) "رمز قبلی شما کوتاه است. لطفاً رمز فعلی و یک رمز تازه (دست‌کم ۸ نویسه) وارد کنید."
            else "برای باز کردن کتاب‌ها و تنظیمات، رمز قفل برنامه را وارد کنید.",
            14f,
            muted = true
        ).apply {
            gravity = Gravity.CENTER
            setPadding(0, theme.dp(8), 0, theme.dp(16))
        }
        card.addView(title)
        card.addView(sub)

        curInput = null
        if (upgradeMode) {
            val cur = theme.secureInput(ctx, "رمز فعلی", password = true)
            curInput = cur
            card.addView(cur, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = theme.dp(10)
            })
        }

        val pw = theme.secureInput(ctx, if (upgradeMode) "رمز تازه (دست‌کم ۸ نویسه)" else "رمز عبور", password = true)
        passInput = pw
        card.addView(pw, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(8)
        })

        val showCheck = CheckBox(ctx).apply {
            theme.rtl(this)
            text = "نمایش رمز"
            setTextColor(theme.inkMuted)
            typeface = theme.regular
            setOnCheckedChangeListener { _, checked ->
                val mode = if (checked) InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
                else InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
                pw.inputType = mode
                pw.typeface = theme.regular
                pw.setSelection(pw.text.length)
                curInput?.let { c -> c.inputType = mode; c.typeface = theme.regular; c.setSelection(c.text.length) }
            }
        }
        card.addView(showCheck)

        val err = theme.label(ctx, "", 13f).apply {
            setTextColor(theme.danger)
            gravity = Gravity.CENTER
            setPadding(0, theme.dp(6), 0, theme.dp(10))
        }
        errLabel = err
        card.addView(err)

        val unlockBtn = theme.button(ctx, if (upgradeMode) "ذخیره‌ی رمز تازه و باز کردن" else "باز کردن قفل", primary = true) {
            if (upgradeMode) submitUpgrade() else submitUnlock()
        }
        card.addView(unlockBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            bottomMargin = theme.dp(12)
        })

        val forgotBtn = theme.button(ctx, "رمز را فراموش کرده‌ام (پاک کردن همه)", dangerBtn = false) {
            confirmResetAll()
        }
        card.addView(forgotBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        box.addView(card)
        scroll.addView(box)
        return scroll
    }

    fun scrubInputs() {
        waitRunnable?.let { ui.removeCallbacks(it) }
        waitRunnable = null
        passInput?.setText("")
        curInput?.setText("")
    }

    private fun submitUnlock() {
        val pw = passInput?.text?.toString() ?: ""
        if (pw.isEmpty()) {
            errLabel?.text = "رمز را وارد کنید."
            return
        }
        errLabel?.text = "در حال بررسی…"
        core.postJson("/api/unlock", JSONObject().put("password", pw)) { res ->
            passInput?.setText("")
            val j = res.json
            if (res.ok && j != null) {
                if (j.optBoolean("upgradeRequired")) {
                    errLabel?.text = ""
                    showUpgradeDialog()
                    return@postJson
                }
                if (j.optBoolean("locked", true)) {
                    showRefusal(j)
                } else {
                    scrubInputs()
                    onUnlocked()
                }
            } else {
                showRefusal(j)
            }
        }
    }

    private fun submitUpgrade() {
        val cur = curInput?.text?.toString() ?: ""
        val pw = passInput?.text?.toString() ?: ""
        if (cur.isEmpty() || pw.length < 8) {
            errLabel?.text = "رمز فعلی و رمز تازه (دست‌کم ۸ نویسه) را وارد کنید."
            return
        }
        errLabel?.text = "در حال به‌روزرسانی رمز…"
        core.postJson("/api/lock_upgrade", JSONObject().put("current", cur).put("password", pw)) { res ->
            curInput?.setText("")
            passInput?.setText("")
            val j = res.json
            if (res.ok && j != null && !j.optBoolean("locked", true)) {
                scrubInputs()
                onUnlocked()
            } else {
                showRefusal(j)
            }
        }
    }

    private fun showUpgradeDialog() {
        val box = LinearLayout(ctx).apply {
            theme.rtl(this)
            orientation = LinearLayout.VERTICAL
            setPadding(theme.dp(18), theme.dp(12), theme.dp(18), theme.dp(8))
        }
        val cur = theme.secureInput(ctx, "رمز فعلی", password = true)
        val next = theme.secureInput(ctx, "رمز تازه (دست‌کم ۸ نویسه)", password = true)
        box.addView(theme.label(ctx, "برای امنیت بیشتر، لطفاً رمز جدیدی با دست‌کم ۸ نویسه انتخاب کنید.", 13f, muted = true))
        box.addView(cur)
        box.addView(next)
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("ارتقای رمز عبور")
                .setView(box)
                .setPositiveButton("ذخیره") { _, _ ->
                    val c = cur.text.toString()
                    val n = next.text.toString()
                    cur.setText("")
                    next.setText("")
                    core.postJson("/api/lock_upgrade", JSONObject().put("current", c).put("password", n)) { res ->
                        if (res.ok && res.json?.optBoolean("locked", true) == false) onUnlocked()
                        else showRefusal(res.json)
                    }
                }
                .setNegativeButton("لغو", null),
            forceSecure = true,
            onDismiss = {
                cur.setText("")
                next.setText("")
            },
        )
    }

    private fun showRefusal(j: JSONObject?) {
        val waitSec = j?.optInt("wait", 0) ?: 0
        val msg = j?.optString("error")?.takeIf { it.isNotEmpty() } ?: "رمز نادرست است."
        if (waitSec > 0) startCooldown(waitSec) else errLabel?.text = msg
    }

    private fun startCooldown(seconds: Int) {
        waitRunnable?.let { ui.removeCallbacks(it) }
        var left = seconds
        val task = object : Runnable {
            override fun run() {
                if (left <= 0) {
                    errLabel?.text = ""
                    return
                }
                errLabel?.text = "تلاش زیاد. لطفاً ${Theme.faDigits(left)} ثانیه صبر کنید."
                left--
                ui.postDelayed(this, 1000L)
            }
        }
        waitRunnable = task
        ui.post(task)
    }

    private fun confirmResetAll() {
        DialogGuard.show(
            AlertDialog.Builder(ctx)
                .setTitle("پاک کردن همه چیز؟")
                .setMessage("اگر رمز را فراموش کرده‌اید، تنها راه باز کردن برنامه پاک کردن همه‌ی داده‌های ذخیره‌شده (کتاب‌های اخیر، یادداشت‌ها، تنظیمات، صدای من و فایل‌های صوتی) است. ادامه می‌دهید؟")
                .setPositiveButton("بله، همه پاک شود") { _, _ ->
                    core.postJson("/api/forget", JSONObject()) {
                        scrubInputs()
                        onForgotten()
                    }
                }
                .setNegativeButton("لغو", null),
            forceSecure = true,
        )
    }

    companion object {
        fun showSetPasswordDialog(ctx: Context, theme: Theme, core: CoreClient, enabled: Boolean, onDone: (String) -> Unit) {
            val box = LinearLayout(ctx).apply {
                theme.rtl(this)
                orientation = LinearLayout.VERTICAL
                setPadding(theme.dp(18), theme.dp(12), theme.dp(18), theme.dp(8))
            }
            val cur = if (enabled) theme.secureInput(ctx, "رمز فعلی", password = true) else null
            val pw1 = theme.secureInput(ctx, "رمز تازه (دست‌کم ۸ نویسه)", password = true)
            val pw2 = theme.secureInput(ctx, "تکرار رمز تازه", password = true)
            if (cur != null) {
                box.addView(cur, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
            }
            box.addView(pw1, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = theme.dp(8) })
            box.addView(pw2, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

            DialogGuard.show(
                AlertDialog.Builder(ctx)
                    .setTitle(if (enabled) "تغییر رمز قفل برنامه" else "فعال کردن قفل برنامه")
                    .setView(box)
                    .setPositiveButton("ذخیره") { _, _ ->
                        val c = cur?.text?.toString() ?: ""
                        val a = pw1.text.toString()
                        val b = pw2.text.toString()
                        cur?.setText("")
                        pw1.setText("")
                        pw2.setText("")
                        if (a.length < 8) {
                            onDone("رمز باید دست‌کم ۸ نویسه باشد.")
                            return@setPositiveButton
                        }
                        if (a != b) {
                            onDone("دو رمز با هم یکسان نیستند.")
                            return@setPositiveButton
                        }
                        val req = JSONObject().put("password", a)
                        if (c.isNotEmpty()) req.put("current", c)
                        core.postJson("/api/lock_set", req) { res ->
                            if (res.ok && res.json?.optString("error").isNullOrEmpty()) onDone("قفل برنامه ذخیره شد.")
                            else onDone(res.json?.optString("error")?.takeIf { it.isNotEmpty() } ?: (res.error ?: "ذخیره نشد."))
                        }
                    }
                    .setNegativeButton("لغو", null),
                forceSecure = true,
                onDismiss = {
                    cur?.setText("")
                    pw1.setText("")
                    pw2.setText("")
                },
            )
        }

        fun showDisableDialog(ctx: Context, theme: Theme, core: CoreClient, onDone: (String) -> Unit) {
            val box = LinearLayout(ctx).apply {
                theme.rtl(this)
                orientation = LinearLayout.VERTICAL
                setPadding(theme.dp(18), theme.dp(12), theme.dp(18), theme.dp(8))
            }
            val cur = theme.secureInput(ctx, "رمز فعلی برای خاموش کردن قفل", password = true)
            box.addView(cur)
            DialogGuard.show(
                AlertDialog.Builder(ctx)
                    .setTitle("خاموش کردن قفل برنامه")
                    .setView(box)
                    .setPositiveButton("خاموش کن") { _, _ ->
                        val c = cur.text.toString()
                        cur.setText("")
                        core.postJson("/api/lock_off", JSONObject().put("password", c)) { res ->
                            if (res.ok && res.json?.optBoolean("enabled", true) == false) onDone("قفل برنامه خاموش شد.")
                            else onDone(res.json?.optString("error")?.takeIf { it.isNotEmpty() } ?: (res.error ?: "رمز نادرست است."))
                        }
                    }
                    .setNegativeButton("لغو", null),
                forceSecure = true,
                onDismiss = { cur.setText("") },
            )
        }
    }
}
