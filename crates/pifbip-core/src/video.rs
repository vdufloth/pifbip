//! Raw video-frame pipeline: stream rgba frames out of `ffmpeg`.
//!
//! Frames are raw rgba bytes (`w * h * 4`), the layout image widgets take
//! directly, so no per-pixel conversion happens on a UI thread.

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Stdio};

use crate::tools::tool_command;

/// Output frame box. Videos are scaled to fit inside it at their own aspect
/// ratio; the rest is padded with `background` (RGB), so a front-end can
/// match its panel color and the bars disappear.
#[derive(Clone, Copy, Debug)]
pub struct FrameSize {
    pub w: usize,
    pub h: usize,
    pub background: [u8; 3],
}

impl FrameSize {
    pub fn frame_bytes(&self) -> usize {
        self.w * self.h * 4
    }
}

/// Spawn ffmpeg decoding `path` to a raw rgba stream that fits `size`.
pub fn spawn_ffmpeg(path: &Path, size: FrameSize) -> Option<Child> {
    tool_command("ffmpeg")
        .args(ffmpeg_args(path, size))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// Arguments for [`spawn_ffmpeg`]: play at the video's own frame rate
/// (`-re`), no audio, scale to fit `size` keeping the aspect ratio, and pad
/// the remainder with `size.background`.
///
/// ```ignore
/// let args = ffmpeg_args(Path::new("a.mp4"), FrameSize { w: 1280, h: 720, background: [0, 0, 0] });
/// ```
fn ffmpeg_args(path: &Path, size: FrameSize) -> Vec<OsString> {
    let [r, g, b] = size.background;
    let (w, h) = (size.w, size.h);
    // Pad in rgba, not the source's YUV, so the bars get the exact colour.
    let filter = format!(
        "scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos,format=rgba,\
         pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=0x{r:02X}{g:02X}{b:02X}"
    );
    // The path stays an OsStr: a lossy UTF-8 copy would name a missing file.
    let mut args: Vec<OsString> = vec!["-re".into(), "-i".into(), path.into()];
    args.extend(
        [
            "-an", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-v", "quiet", "-",
        ]
        .map(OsString::from),
    );
    args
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_keeps_aspect_ratio_and_pads_with_the_background() {
        let size = FrameSize {
            w: 1280,
            h: 720,
            background: [0x14, 0x14, 0x16],
        };
        let args = ffmpeg_args(Path::new("clip.mp4"), size);
        let filter = &args[args.iter().position(|a| a == "-vf").unwrap() + 1];
        assert_eq!(
            filter,
            "scale=1280:720:force_original_aspect_ratio=decrease:flags=lanczos,format=rgba,\
             pad=1280:720:(ow-iw)/2:(oh-ih)/2:color=0x141416"
        );
        assert_eq!(&args[..3], ["-re", "-i", "clip.mp4"]);
    }
}
