package org.khana.reader

import android.content.Context
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Bundle

/** The one media session of reading aloud, shared by the reading notification, the lock screen, headphone and car
 *  buttons (Android Auto, through AutoService) and the home-screen widget, so all of them show and steer the same
 *  reading. It lives with the process; its play command continues the last reading of the open book. */
internal object Media {
    private var session: MediaSession? = null

    @Synchronized
    fun session(context: Context): MediaSession {
        session?.let { return it }
        val app = context.applicationContext
        val s = MediaSession(app, "khana-reading")
        session = s
        s.setCallback(object : MediaSession.Callback() {
            override fun onPlay() = ReadService.continueReading(app)
            override fun onPlayFromMediaId(id: String?, extras: Bundle?) = ReadService.continueReading(app)
            override fun onPause() = ReadService.pause(true)
            override fun onStop() = ReadService.stop()
            // a headphone's or the lock screen's next / previous: the step chosen for «back» and «forward» (seconds, a paragraph, a page or a chapter)
            override fun onSkipToNext() = ReadService.skip(1, "step")
            override fun onSkipToPrevious() = ReadService.skip(-1, "step")
            override fun onFastForward() = ReadService.skip(1, "step")
            override fun onRewind() = ReadService.skip(-1, "step")
        })
        s.isActive = true
        show(false, false, 0)
        return s
    }

    /** What the car, lock screen and widget show: reading or paused, and the page (never the book's name, as the notification). */
    @Synchronized
    fun show(active: Boolean, paused: Boolean, page: Int) {
        val s = session ?: return
        val locked = Server.isLocked()
        val effActive = active && !locked
        val canContinue = !locked && (effActive || ReadService.canContinue())
        val effPage = if (locked) 0 else page
        var actions = PlaybackState.ACTION_STOP
        if (canContinue) actions = actions or PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_PLAY_FROM_MEDIA_ID
        if (effActive) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_FAST_FORWARD or PlaybackState.ACTION_REWIND
        val state = if (!effActive) PlaybackState.STATE_STOPPED else if (paused) PlaybackState.STATE_PAUSED else PlaybackState.STATE_PLAYING
        s.setPlaybackState(PlaybackState.Builder().setActions(actions)
            .setState(state, PlaybackState.PLAYBACK_POSITION_UNKNOWN, if (effActive && !paused) 1f else 0f).build())
        val status = if (!effActive) (if (canContinue) "آماده‌ی ادامه" else "کتابی برای خواندن باز نیست") else if (paused) "مکث" else "در حال خواندن"
        val sub = if (effPage > 0) status + " · صفحه‌ی " + Widget.digits(effPage) else status
        s.setMetadata(MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, "کتاب‌خوان")
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE, "کتاب‌خوان")
            .putString(MediaMetadata.METADATA_KEY_ARTIST, sub)
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE, sub).build())
        AutoService.changed()
    }
}
