package org.khana.reader;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.widget.RemoteViews;

/** The home-screen widget «ادامه‌ی خواندن»: one large button that pauses, goes on, or continues the open book from where it
 *  stopped, and says the page. Like the reading notification it never shows the book's name (others can see a home screen).
 *  With no book open (the app closed), a tap opens the app. */
public final class Widget extends AppWidgetProvider {
    static String digits(int n) {
        StringBuilder b = new StringBuilder();
        for (char c : Integer.toString(n).toCharArray()) b.append((char) ('۰' + (c - '0')));
        return b.toString();
    }

    /** (the build compiles the Java before the resources, so their numbers are looked up by name) */
    private static int id(Context c, String type, String name) { return c.getResources().getIdentifier(name, type, c.getPackageName()); }

    @Override public void onUpdate(Context context, AppWidgetManager manager, int[] ids) { refresh(context); }

    static void refresh(Context context) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        int[] ids = manager.getAppWidgetIds(new ComponentName(context, Widget.class));
        if (ids == null || ids.length == 0) return;
        boolean unlocked = !Server.isLocked();
        boolean reading = unlocked && ReadService.reading(), paused = reading && ReadService.paused(), canContinue = unlocked && (reading || ReadService.canContinue());
        int page = unlocked ? ReadService.lastPage() : 0;
        RemoteViews v = new RemoteViews(context.getPackageName(), id(context, "layout", "widget"));
        String status = !canContinue ? "برای باز کردن کتاب‌خوان، ضربه بزنید" : !reading ? "آماده‌ی ادامه" : paused ? "مکث" : "در حال خواندن";
        if (canContinue && page > 0) status += " · صفحه‌ی " + digits(page);
        v.setTextViewText(id(context, "id", "widget_status"), status);
        boolean showPause = reading && !paused;
        v.setImageViewResource(id(context, "id", "widget_button"), showPause ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play);
        v.setContentDescription(id(context, "id", "widget_button"), showPause ? "مکث" : canContinue ? "ادامه‌ی خواندن" : "باز کردن کتاب‌خوان");
        PendingIntent open = PendingIntent.getActivity(context, 20, new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent button;
        if (showPause) button = PendingIntent.getService(context, 21, new Intent(context, ReadService.class).setAction("pause"), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        else if (canContinue) button = PendingIntent.getForegroundService(context, 22, new Intent(context, ReadService.class).setAction("continue"), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        else button = open;
        v.setOnClickPendingIntent(id(context, "id", "widget_button"), button);
        v.setOnClickPendingIntent(id(context, "id", "widget_text"), open);
        manager.updateAppWidget(ids, v);
    }
}
