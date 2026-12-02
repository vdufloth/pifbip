//! Background video decoding for the preview pane.
//!
//! A dedicated OS thread runs the blocking ffmpeg pipeline from
//! `pifbip-core`, turns each rgba frame into an image handle and keeps only
//! the most recent one. The app polls it on a timer (never blocking the UI
//! thread). Dropping the stream signals the thread to kill ffmpeg and exit.

use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use iced::widget::image;
use pifbip_core::{FrameSize, read_frame, spawn_ffmpeg};

use crate::theme;

/// How often the app polls for a new frame (~30 fps). ffmpeg itself plays at
/// the video's own rate (`-re`), and reading blocks until each frame is due.
pub const FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// 720p box; the padding matches the preview panel, so bars are invisible.
const SIZE: FrameSize = FrameSize {
    w: 1280,
    h: 720,
    background: theme::SURFACE_RGB,
};

type LatestFrame = Arc<Mutex<Option<image::Handle>>>;

pub struct VideoStream {
    latest: LatestFrame,
    stop: Arc<AtomicBool>,
}

impl VideoStream {
    /// Start decoding `path`, looping the video until dropped.
    pub fn start(path: PathBuf) -> Self {
        let latest = LatestFrame::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (latest_w, stop_w) = (latest.clone(), stop.clone());
        thread::spawn(move || decode_loop(&path, &latest_w, &stop_w));
        Self { latest, stop }
    }

    /// Take the most recent decoded frame, if a new one is available.
    pub fn take_frame(&self) -> Option<image::Handle> {
        self.latest.lock().ok().and_then(|mut slot| slot.take())
    }
}

impl Drop for VideoStream {
    fn drop(&mut self) {
        // The worker kills ffmpeg and exits after its next frame read.
        // Detached (no join) so navigation never blocks the UI.
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Play `path` over and over (respawning ffmpeg at each end) until stopped.
fn decode_loop(path: &Path, latest: &LatestFrame, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        let Some(mut child) = spawn_ffmpeg(path, SIZE) else {
            return;
        };
        let played = play(&mut child, latest, stop);
        let _ = child.kill();
        let _ = child.wait();
        if !played {
            // ffmpeg can't decode this file; respawning would spin forever.
            return;
        }
    }
}

/// Publish frames as ffmpeg delivers them until the video ends or `stop` is
/// set. Returns whether any frame was decoded.
fn play(child: &mut Child, latest: &LatestFrame, stop: &AtomicBool) -> bool {
    let mut played = false;
    while !stop.load(Ordering::Relaxed) {
        let Some(rgba) = read_frame(child, SIZE) else {
            break;
        };
        played = true;
        let frame = image::Handle::from_rgba(SIZE.w as u32, SIZE.h as u32, rgba);
        if let Ok(mut slot) = latest.lock() {
            *slot = Some(frame);
        }
    }
    played
}
