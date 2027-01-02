package org.khana.reader

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews
import java.util.concurrent.Executors

/** The home-screen widget «ادامه‌ی خواندن»: one large button that pauses, goes on, or continues the open book from where it
 *  stopped, and says the page. Like the reading notification it never shows the book's name (others can see a home screen).
 *  With no book open (the app closed), a tap opens the app. */
internal class Widget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = refresh(context)

    companion object {
        private val worker = Executors.newSingleThreadExecutor()

        fun digits(n: Int): String = n.toString().map { '۰' + (it - '0') }.joinToString("")

        /** (the build compiles the Kotlin before the resources, so their numbers are looked up by name) */
        @Suppress("DiscouragedApi")
        private fun id(c: Context, type: String, name: String): Int = c.resources.getIdentifier(name, type, c.packageName)

        fun refresh(context: Context) {
            val app = context.applicationContext
            worker.execute {
                val manager = AppWidgetManager.getInstance(app) ?: return@execute
                val ids = manager.getAppWidgetIds(ComponentName(app, Widget::class.java))
                if (ids == null || ids.isEmpty()) return@execute
                val unlocked = !Server.isLocked()
                val reading = unlocked && ReadService.reading()
                val paused = reading && ReadService.paused()
                val canContinue = unlocked && (reading || ReadService.canContinue())
                val page = if (unlocked) ReadService.lastPage() else 0
                val v = RemoteViews(app.packageName, id(app, "layout", "widget"))
                var status = if (!canContinue) "برای باز کردن کتاب‌خوان، ضربه بزنید" else if (!reading) "آماده‌ی ادامه" else if (paused) "مکث" else "در حال خواندن"
                if (canContinue && page > 0) status += " · صفحه‌ی " + digits(page)
                v.setTextViewText(id(app, "id", "widget_status"), status)
                val showPause = reading && !paused
                v.setImageViewResource(id(app, "id", "widget_button"), if (showPause) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play)
                v.setContentDescription(id(app, "id", "widget_button"), if (showPause) "مکث" else if (canContinue) "ادامه‌ی خواندن" else "باز کردن کتاب‌خوان")
                val open = PendingIntent.getActivity(app, 20, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE)
                val button =
                    if (showPause) PendingIntent.getService(app, 21, Intent(app, ReadService::class.java).setAction("pause"), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
                    else if (canContinue) PendingIntent.getForegroundService(app, 22, Intent(app, ReadService::class.java).setAction("continue"), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
                    else open
                v.setOnClickPendingIntent(id(app, "id", "widget_button"), button)
                v.setOnClickPendingIntent(id(app, "id", "widget_text"), open)
                manager.updateAppWidget(ids, v)
            }
        }
    }
}
