// The Mac's «Now Playing»: the play/pause key, headphone and AirPods buttons, and Control Center reach the reader.
// Only the app's name is shown there, never the book's: other apps and the lock screen can read what is playing.
#import <Foundation/Foundation.h>
#import <MediaPlayer/MediaPlayer.h>

typedef void (*khana_remote_cb)(int);
static khana_remote_cb khana_cb = NULL;

static void khana_hook(MPRemoteCommand *c, int code) {
  c.enabled = YES;
  [c addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *e) {
    (void)e;
    khana_remote_cb cb = khana_cb;
    if (cb) cb(code);
    return MPRemoteCommandHandlerStatusSuccess;
  }];
}

void khana_nowplaying_install(khana_remote_cb cb) {
  khana_cb = cb;
  dispatch_async(dispatch_get_main_queue(), ^{
    if (![MPRemoteCommandCenter class]) return;
    MPRemoteCommandCenter *c = [MPRemoteCommandCenter sharedCommandCenter];
    khana_hook(c.togglePlayPauseCommand, 1);
    khana_hook(c.playCommand, 2);
    khana_hook(c.pauseCommand, 3);
    khana_hook(c.nextTrackCommand, 4);
    khana_hook(c.previousTrackCommand, 5);
    c.skipForwardCommand.preferredIntervals = @[@15];
    khana_hook(c.skipForwardCommand, 4);
    c.skipBackwardCommand.preferredIntervals = @[@15];
    khana_hook(c.skipBackwardCommand, 5);
    khana_hook(c.stopCommand, 6);
  });
}

// state: 1 playing, 2 paused (a book is open), 0 nothing to play
void khana_nowplaying_set(int state) {
  dispatch_async(dispatch_get_main_queue(), ^{
    if (![MPNowPlayingInfoCenter class]) return;
    MPNowPlayingInfoCenter *ic = [MPNowPlayingInfoCenter defaultCenter];
    if (state == 0) {
      ic.nowPlayingInfo = nil;
      ic.playbackState = MPNowPlayingPlaybackStateStopped;
      return;
    }
    ic.nowPlayingInfo = @{
      MPMediaItemPropertyTitle: @"کتاب‌خوان",
      MPNowPlayingInfoPropertyPlaybackRate: @(state == 1 ? 1.0 : 0.0),
    };
    ic.playbackState = state == 1 ? MPNowPlayingPlaybackStatePlaying : MPNowPlayingPlaybackStatePaused;
  });
}
