package org.khana.reader;

import android.content.Context;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;

/** The one media session of reading aloud, shared by the reading notification, the lock screen, headphone and car
 *  buttons (Android Auto, through AutoService) and the home-screen widget, so all of them show and steer the same
 *  reading. It lives with the process; its play command continues the last reading of the open book. */
final class Media {
    private Media() { }
    private static MediaSession session;

    static synchronized MediaSession session(Context context) {
        if (session != null) return session;
        Context app = context.getApplicationContext();
        session = new MediaSession(app, "khana-reading");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { ReadService.continueReading(app); }
            @Override public void onPlayFromMediaId(String id, android.os.Bundle extras) { ReadService.continueReading(app); }
            @Override public void onPause() { ReadService.pause(true); }
            @Override public void onStop() { ReadService.stop(app); }
            // a headphone's or the lock screen's next / previous: the step chosen for «back» and «forward» (seconds, a paragraph, a page or a chapter)
            @Override public void onSkipToNext() { ReadService.skip(1, "step"); }
            @Override public void onSkipToPrevious() { ReadService.skip(-1, "step"); }
            @Override public void onFastForward() { ReadService.skip(1, "step"); }
            @Override public void onRewind() { ReadService.skip(-1, "step"); }
        });
        session.setActive(true);
        show(false, false, 0);
        return session;
    }

    /** What the car, lock screen and widget show: reading or paused, and the page (never the book's name, as the notification). */
    static synchronized void show(boolean active, boolean paused, int page) {
        if (session == null) return;
        boolean canContinue = active || ReadService.canContinue();
        long actions = PlaybackState.ACTION_STOP | (canContinue ? PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_PLAY_FROM_MEDIA_ID : 0)
            | (active ? PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_FAST_FORWARD | PlaybackState.ACTION_REWIND : 0);
        int state = !active ? PlaybackState.STATE_STOPPED : paused ? PlaybackState.STATE_PAUSED : PlaybackState.STATE_PLAYING;
        session.setPlaybackState(new PlaybackState.Builder().setActions(actions).setState(state, PlaybackState.PLAYBACK_POSITION_UNKNOWN, active && !paused ? 1f : 0f).build());
        String status = !active ? (canContinue ? "آماده‌ی ادامه" : "کتابی برای خواندن باز نیست") : paused ? "مکث" : "در حال خواندن";
        String sub = page > 0 ? status + " · صفحه‌ی " + Widget.digits(page) : status;
        session.setMetadata(new MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, "کتاب‌خوان")
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE, "کتاب‌خوان")
            .putString(MediaMetadata.METADATA_KEY_ARTIST, sub)
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE, sub).build());
        AutoService.changed();
    }
}
