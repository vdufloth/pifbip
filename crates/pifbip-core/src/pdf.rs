//! PDF first-page rendering via `pdftoppm`.

use std::path::PathBuf;

use crate::files::unique_id;
use crate::tools::tool_command;

/// Render the first page of `filepath` to a PNG and return its path.
///
/// The output path is unique per process and call (PID + counter) so concurrent
/// runs don't collide and path-keyed image caches (e.g. iced's) don't serve a
/// stale page. Callers are responsible for deleting the returned file.
pub fn render_pdf_page(filepath: &std::path::Path) -> Option<PathBuf> {
    let prefix = std::env::temp_dir().join(format!("pifbip-pdf-{}", unique_id()));
    let prefix_str = prefix.to_string_lossy().to_string();

    let output = tool_command("pdftoppm")
        .args(["-png", "-f", "1", "-l", "1", "-r", "150"])
        .arg(filepath)
        .arg(&prefix_str)
        .output();

    match output {
        Ok(o) if o.status.success() => {
            // pdftoppm appends "-1.png" for the single rendered page.
            let png = PathBuf::from(format!("{}-1.png", prefix_str));
            if png.exists() { Some(png) } else { None }
        }
        _ => None,
    }
}
