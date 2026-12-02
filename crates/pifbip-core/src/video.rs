//! Raw video-frame pipeline: stream rgba frames out of `ffmpeg`.
//!
//! Frames are raw rgba bytes (`w * h * 4`), the layout image widgets take
//! directly, so no per-pixel conversion happens on a UI thread.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Stdio};

use crate::tools::tool_command;

#[derive(Clone, Copy, Debug)]
pub struct FrameSize {
    pub w: usize,
    pub h: usize,
}

impl FrameSize {
    pub fn frame_bytes(&self) -> usize {
        self.w * self.h * 4
    }
}

/// Spawn ffmpeg decoding `path` to a raw rgba stream scaled to `size`.
pub fn spawn_ffmpeg(path: &Path, size: FrameSize) -> Option<Child> {
    tool_command("ffmpeg")
        .args([
            "-i",
            &path.to_string_lossy(),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{}x{}", size.w, size.h),
            "-v",
            "quiet",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// Read exactly one rgba frame (`size.frame_bytes()` bytes) from the ffmpeg
/// child's stdout. Returns `None` on EOF (video ended) or error.
///
/// This blocks until a full frame is read — never call it on an async executor.
pub fn read_frame(child: &mut Child, size: FrameSize) -> Option<Vec<u8>> {
    let stdout = child.stdout.as_mut()?;
    let frame_bytes = size.frame_bytes();
    let mut frame = vec![0u8; frame_bytes];

    let mut read = 0;
    while read < frame_bytes {
        match stdout.read(&mut frame[read..]) {
            Ok(0) => return None, // EOF — video ended
            Ok(n) => read += n,
            Err(_) => return None,
        }
    }

    Some(frame)
}
