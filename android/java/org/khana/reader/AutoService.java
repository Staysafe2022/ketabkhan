package org.khana.reader;

import android.media.MediaDescription;
import android.media.browse.MediaBrowser;
import android.os.Bundle;
import android.service.media.MediaBrowserService;
import java.util.*;

/** Android Auto (and the system's media controls): the car's screen shows «ادامه‌ی خواندن» and play, pause and stop steer
 *  the same reading as the phone's notification, through the shared session (Media). Only the car, the system's own media
 *  controls and Bluetooth may connect; any other app is refused, so no other app can see or steer reading. */
public final class AutoService extends MediaBrowserService {
    private static final Set<String> TRUSTED = new HashSet<>(Arrays.asList(
        "com.google.android.projection.gearhead",  // Android Auto
        "com.google.android.carassistant",
        "com.android.systemui",                    // the media controls in quick settings and on the lock screen
        "com.android.bluetooth"));

    private static volatile AutoService live;

    @Override public void onCreate() {
        super.onCreate();
        live = this;
        setSessionToken(Media.session(this).getSessionToken());
    }
    @Override public void onDestroy() { if (live == this) live = null; super.onDestroy(); }

    /** The list changes when a book can be continued or no longer can, and with the page. */
    static void changed() { AutoService s = live; if (s != null) s.notifyChildrenChanged("root"); }

    @Override public BrowserRoot onGetRoot(String client, int uid, Bundle hints) {
        if (!getPackageName().equals(client) && !TRUSTED.contains(client)) return null;
        return new BrowserRoot("root", null);
    }

    @Override public void onLoadChildren(String parent, Result<List<MediaBrowser.MediaItem>> result) {
        List<MediaBrowser.MediaItem> items = new ArrayList<>();
        if ("root".equals(parent) && !Server.isLocked() && (ReadService.reading() || ReadService.canContinue())) {
            int page = ReadService.lastPage();
            MediaDescription d = new MediaDescription.Builder().setMediaId("continue").setTitle("ادامه‌ی خواندن")
                .setSubtitle(page > 0 ? "از صفحه‌ی " + Widget.digits(page) : "کتاب باز").build();
            items.add(new MediaBrowser.MediaItem(d, MediaBrowser.MediaItem.FLAG_PLAYABLE));
        }
        result.sendResult(items);
    }
}
