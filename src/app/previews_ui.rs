//! The thumbnails of a session's Craft previews (`crate::previews`), on its card and under
//! its report. A click opens the picture in the system's viewer.

use super::tone;
use crate::previews::Kept;
use eframe::egui::{self, RichText};

/// The height of a thumbnail on screen, in points.
const HEIGHT: f32 = 120.0;
/// The most pixels a thumbnail keeps in height and width (sharp on a Retina screen), so that
/// a session's large renders don't fill the graphics memory.
const PIXELS: (usize, usize) = (640, 240);

/// The thumbnails of the latest `most` previews of the session `run`, under a short title.
/// Nothing without any.
pub fn strip(ui: &mut egui::Ui, run: &str, most: usize) {
    let Some(dir) = crate::previews::dir(run) else {
        return;
    };
    let kept = crate::previews::list(&dir);
    if kept.is_empty() {
        return;
    }
    let t = tone(ui.visuals().dark_mode);
    ui.label(
        RichText::new(crate::tr!("Aperçus Craft", "Craft previews"))
            .size(12.5)
            .color(t.secondary),
    );
    ui.horizontal_wrapped(|ui| {
        for k in &kept[kept.len().saturating_sub(most)..] {
            thumbnail(ui, k);
        }
    });
}

fn thumbnail(ui: &mut egui::Ui, k: &Kept) {
    // Decoded once: a file's name always means the same picture. None: unreadable.
    let key = egui::Id::unique(("craft-preview", &k.path));
    let texture = match ui.data(|d| d.get_temp::<Option<egui::TextureHandle>>(key)) {
        Some(known) => known,
        None => {
            let loaded = load(ui.ctx(), &k.path, PIXELS);
            ui.data_mut(|d| d.insert_temp(key, loaded.clone()));
            loaded
        }
    };
    let Some(texture) = texture else { return };
    let size = texture.size_vec2();
    // A very wide picture is made smaller rather than running past the card.
    let scale = (HEIGHT / size.y).min(ui.available_width().max(HEIGHT) / size.x);
    let t = tone(ui.visuals().dark_mode);
    let label = crate::craft::app(k.app).map(|a| a.label).unwrap_or(k.app);
    let shown = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(4.0)
        .show(ui, |ui| {
            ui.add(
                egui::Image::new((texture.id(), size * scale))
                    .sense(egui::Sense::click()),
            )
        })
        .inner
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(crate::trf!(
            "{label} · cliquer pour l'ouvrir",
            "{label} · click to open it"
        ));
    if shown.clicked() {
        let _ = crate::opener::open_path(&k.path);
    }
}

/// The picture at `path` (PNG, JPEG, GIF or WebP), made to fit in `max` pixels.
pub(super) fn load(
    ctx: &egui::Context,
    path: &std::path::Path,
    max: (usize, usize),
) -> Option<egui::TextureHandle> {
    // By what is in the file: its name may say otherwise.
    let picture = image::load_from_memory(&std::fs::read(path).ok()?).ok()?.into_rgba8();
    let (w, h) = (picture.width() as usize, picture.height() as usize);
    let (small_w, small_h, rgba) = shrink(&picture, w, h, max);
    let image = egui::ColorImage::from_rgba_unmultiplied([small_w, small_h], &rgba);
    Some(ctx.load_texture(path.display().to_string(), image, egui::TextureOptions::LINEAR))
}

/// `rgba` (`w`×`h`) made to fit in `max`, each pixel the average of the block it stands for.
/// A picture that already fits is left as it is.
fn shrink(rgba: &[u8], w: usize, h: usize, max: (usize, usize)) -> (usize, usize, Vec<u8>) {
    let step = w.div_ceil(max.0).max(h.div_ceil(max.1)).max(1);
    if step == 1 {
        return (w, h, rgba.to_vec());
    }
    let (sw, sh) = (w.div_ceil(step), h.div_ceil(step));
    let mut out = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        for x in 0..sw {
            let mut sum = [0u64; 4];
            let mut n = 0;
            for py in y * step..((y + 1) * step).min(h) {
                for px in x * step..((x + 1) * step).min(w) {
                    let at = (py * w + px) * 4;
                    for (s, v) in sum.iter_mut().zip(&rgba[at..at + 4]) {
                        *s += u64::from(*v);
                    }
                    n += 1;
                }
            }
            out.extend(sum.map(|s| (s / n) as u8));
        }
    }
    (sw, sh, out)
}

#[cfg(test)]
mod tests {
    use super::shrink;

    #[test]
    fn a_large_picture_is_made_small() {
        // 4×2, black on the left half and white on the right, into 2×1.
        let px = |v: u8| [v, v, v, 255];
        let rgba = [px(0), px(0), px(255), px(255), px(0), px(0), px(255), px(255)].concat();
        let (w, h, out) = shrink(&rgba, 4, 2, (2, 2));
        assert_eq!((w, h), (2, 1));
        assert_eq!(out, [px(0), px(255)].concat());
        assert_eq!(shrink(&rgba, 4, 2, (640, 240)), (4, 2, rgba.clone()));
        // Sizes that don't divide evenly keep their last pixels.
        let (w, h, out) = shrink(&[7; 5 * 3 * 4], 5, 3, (2, 2));
        assert_eq!((w, h, out), (2, 1, vec![7; 8]));
    }
}
