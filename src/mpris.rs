
use crate::model::Item;
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

pub struct Mpris {
    controls: MediaControls,
    pub events: Receiver<MediaControlEvent>,
    last_track: Option<String>,
    last_state: Option<(bool, bool)>,
}

impl Mpris {
    pub fn new(ctx: egui::Context) -> Option<Self> {
        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "ytm_gui",
            display_name: "YouTube Music",
            hwnd: None,
        })
        .ok()?;
        let (tx, rx) = channel();
        controls
            .attach(move |e| {
                let _ = tx.send(e);
                ctx.request_repaint();
            })
            .ok()?;
        Some(Self { controls, events: rx, last_track: None, last_state: None })
    }

    pub fn sync(&mut self, now: Option<&Item>, playing: bool, pos: f64, dur: f64) {
        let id = now.and_then(|n| n.video_id.clone());
        if id != self.last_track {
            self.last_track = id;
            self.last_state = None;
            if let Some(n) = now {
                let _ = self.controls.set_metadata(MediaMetadata {
                    title: Some(&n.title),
                    artist: Some(&n.artist),
                    album: None,
                    cover_url: n.art().as_deref(),
                    duration: (dur > 0.0).then(|| Duration::from_secs_f64(dur)).or_else(|| {
                        let d = n.dur_secs();
                        (d > 0).then(|| Duration::from_secs(d as u64))
                    }),
                });
            }
        }
        let state = (now.is_some(), playing);
        if Some(state) != self.last_state {
            self.last_state = Some(state);
            let progress = Some(MediaPosition(Duration::from_secs_f64(pos.max(0.0))));
            let _ = self.controls.set_playback(if now.is_none() {
                MediaPlayback::Stopped
            } else if playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            });
        }
    }
}
