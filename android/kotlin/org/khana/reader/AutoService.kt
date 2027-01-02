package org.khana.reader

import android.content.pm.ApplicationInfo
import android.media.MediaDescription
import android.media.browse.MediaBrowser
import android.os.Bundle
import android.os.Process
import android.service.media.MediaBrowserService

/** Android Auto (and the system's media controls): the car's screen shows «ادامه‌ی خواندن» and play, pause and stop steer
 *  the same reading as the phone's notification, through the shared session (Media). Only the car, the system's own media
 *  controls and Bluetooth may connect; any other app is refused, so no other app can see or steer reading. */
internal class AutoService : MediaBrowserService() {
    override fun onCreate() {
        super.onCreate()
        live = this
        sessionToken = Media.session(this).sessionToken
    }

    override fun onDestroy() {
        if (live === this) live = null
        super.onDestroy()
    }

    override fun onGetRoot(client: String, uid: Int, hints: Bundle?): BrowserRoot? {
        if (client == packageName) return if (uid == Process.myUid()) BrowserRoot("root", null) else null
        if (client !in TRUSTED) return null
        val trustedSystem = uid == Process.SYSTEM_UID || try {
            val uidPackages = packageManager.getPackagesForUid(uid)
            val info = packageManager.getApplicationInfo(client, 0)
            uidPackages?.contains(client) == true &&
                (info.flags and (ApplicationInfo.FLAG_SYSTEM or ApplicationInfo.FLAG_UPDATED_SYSTEM_APP)) != 0
        } catch (_: Exception) {
            false
        }
        return if (trustedSystem) BrowserRoot("root", null) else null
    }

    override fun onLoadChildren(parent: String, result: Result<List<MediaBrowser.MediaItem>>) {
        val items = ArrayList<MediaBrowser.MediaItem>()
        if (parent == "root" && !Server.isLocked() && (ReadService.reading() || ReadService.canContinue())) {
            val page = ReadService.lastPage()
            val d = MediaDescription.Builder().setMediaId("continue").setTitle("ادامه‌ی خواندن")
                .setSubtitle(if (page > 0) "از صفحه‌ی " + Widget.digits(page) else "کتاب باز").build()
            items.add(MediaBrowser.MediaItem(d, MediaBrowser.MediaItem.FLAG_PLAYABLE))
        }
        result.sendResult(items)
    }

    companion object {
        private val TRUSTED = setOf(
            "com.google.android.projection.gearhead", // Android Auto
            "com.google.android.carassistant",
            "com.android.systemui", // the media controls in quick settings and on the lock screen
            "com.android.bluetooth")

        @Volatile private var live: AutoService? = null

        /** The list changes when a book can be continued or no longer can, and with the page. */
        fun changed() {
            live?.notifyChildrenChanged("root")
        }
    }
}
