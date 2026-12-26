//! Developer aid: with `ORCHESTRA_SHOT=/path/out.png` the window saves a picture of
//! itself after `ORCHESTRA_SHOT_FRAME` frames (default 8) and closes. Works without the
//! system's screen-recording permission because the app reads its own pixels.

use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Shot {
    path: String,
    at_frame: u64,
    frame: u64,
    requested: bool,
    done: Arc<AtomicBool>,
    /// ORCHESTRA_SHOT_SECS: wait this long too.
    after: Option<(std::time::Instant, f32)>,
}

impl Shot {
    pub fn from_env() -> Option<Shot> {
        let path = std::env::var("ORCHESTRA_SHOT")
            .ok()
            .filter(|p| p.ends_with(".png"))?;
        let at_frame = std::env::var("ORCHESTRA_SHOT_FRAME")
            .ok()
            .and_then(|f| f.parse().ok())
            .unwrap_or(8);
        let after = std::env::var("ORCHESTRA_SHOT_SECS")
            .ok()
            .and_then(|f| f.parse().ok())
            .map(|s| (std::time::Instant::now(), s));
        Some(Shot {
            path,
            at_frame,
            frame: 0,
            requested: false,
            done: Arc::new(AtomicBool::new(false)),
            after,
        })
    }

    /// Call once per frame.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        // ORCHESTRA_SHOT_RESIZE=WxH: the window changes size on frame 30 (to test resizing).
        if self.frame == 30
            && let Some((w, h)) = std::env::var("ORCHESTRA_SHOT_RESIZE").ok().and_then(|v| {
                v.split_once('x')
                    .and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))
            })
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
        }
        if self.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.requested
            && self.frame >= self.at_frame
            && self
                .after
                .is_none_or(|(t, s)| t.elapsed().as_secs_f32() >= s)
        {
            self.requested = true;
            let path = self.path.clone();
            let done = self.done.clone();
            let repaint = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |img| {
                    if let Err(e) = write_png(&path, img.size[0], img.size[1], &img.pixels) {
                        eprintln!("orchestra: picture not saved: {e}");
                    }
                    done.store(true, Ordering::SeqCst);
                    repaint.request_repaint();
                }),
            ));
        }
        ctx.request_repaint();
    }
}

/// Writes a picture of the window as a PNG file. Compressed: one of a Retina screen has to stay
/// under what is kept of a picture (`previews::MAX_BYTES`).
pub(crate) fn write_png(path: &str, w: usize, h: usize, pixels: &[egui::Color32]) -> std::io::Result<()> {
    use eframe::icon_data::IconDataExt;
    let icon = egui::IconData {
        rgba: pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect(),
        width: w as u32,
        height: h as u32,
    };
    std::fs::write(path, icon.to_png_bytes().map_err(std::io::Error::other)?)
}
