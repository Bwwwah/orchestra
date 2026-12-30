//! The pictures of a task (`crate::task_images`): joined to the one being written, pasted,
//! dropped on the window or chosen in a dialog, with a cross to take each out; then shown in
//! the task's details. A question to the AI takes its own the same way (`ask_ui`), under a name
//! of its own in place of the page's id.
//!
//! Each is checked and copied aside (`bring`), so that a large one doesn't freeze the window.

use super::task_cards::words;
use super::*;
use crate::app::icons::Icon;
use crate::app::mockup_choice::{picture, shot};
use crate::app::parts::kit::menu;
use crate::app::style::{palette, typo};
use crate::project::{IMAGES_MAX, StepImages};
use crate::task_images;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// A thumbnail, under the field and in the details.
const DRAFT_SIZE: egui::Vec2 = egui::vec2(104.0, 72.0);
const DETAIL_SIZE: egui::Vec2 = egui::vec2(168.0, 112.0);
/// The cross in its corner.
const CROSS: f32 = 22.0;
/// The most pixels a thumbnail keeps a side.
const PIXELS: usize = 640;

/// The pictures joined to what the person is writing, by their names (`task_images::add`).
fn draft_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("new-task-images", page_id))
}

/// Why the last one couldn't be joined.
fn error_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("new-task-image-error", page_id))
}

/// The pictures being brought: how many times, and what came, each a name or why not.
#[derive(Clone, Default)]
struct Coming(Arc<Mutex<(usize, Vec<Result<String, String>>)>>);

impl Coming {
    fn of(ctx: &egui::Context, page_id: &str) -> Coming {
        let key = egui::Id::unique(("new-task-images-coming", page_id));
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Coming>(key).clone())
    }

    fn busy(&self) -> bool {
        self.0.lock_or_recover().0 > 0
    }
}

/// Have `get` bring pictures to the task being written, away from the window's thread.
fn bring(
    ctx: &egui::Context,
    page_id: &str,
    get: impl FnOnce() -> Vec<Result<String, String>> + Send + 'static,
) {
    let coming = Coming::of(ctx, page_id);
    coming.0.lock_or_recover().0 += 1;
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        // A file made to break the reader must not leave the field waiting.
        let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(get));
        let got = got.unwrap_or_else(|_| {
            vec![Err(
                crate::tr!("Image illisible", "Unreadable picture").into()
            )]
        });
        let mut coming = coming.0.lock_or_recover();
        coming.0 -= 1;
        coming.1.extend(got);
        drop(coming);
        ctx.request_repaint();
    });
}

/// Joins the files `paths`, each refused one with its name.
fn bring_files(ctx: &egui::Context, page_id: &str, paths: Vec<PathBuf>) {
    let dir = task_images::dir();
    bring(ctx, page_id, move || {
        let one = |p: &PathBuf| {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let refused = |e| {
                crate::trf!(
                    "« {name} » n'est pas jointe : {e}",
                    "« {name} » isn't joined: {e}"
                )
            };
            task_images::add_file(&dir, p).map_err(refused)
        };
        paths.iter().map(one).collect()
    });
}

/// Joins the picture pasted in the field.
fn bring_pasted(ctx: &egui::Context, page_id: &str, pasted: Arc<egui::ColorImage>) {
    let dir = task_images::dir();
    bring(ctx, page_id, move || {
        let [w, h] = pasted.size.map(|n| n as u32);
        let rgba: Vec<u8> = pasted
            .pixels
            .iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect();
        let mut png = std::io::Cursor::new(Vec::new());
        let written = image::RgbaImage::from_raw(w, h, rgba)
            .is_some_and(|i| i.write_to(&mut png, image::ImageFormat::Png).is_ok());
        if !written {
            return vec![Err(
                crate::tr!("Image illisible", "Unreadable picture").into()
            )];
        }
        let refused = |e| {
            crate::trf!(
                "L'image collée n'est pas jointe : {e}",
                "The pasted picture isn't joined: {e}"
            )
        };
        vec![task_images::add(&dir, png.get_ref()).map_err(refused)]
    });
}

/// Joins what the clipboard holds, a picture or a copied file.
fn bring_clipboard(ctx: &egui::Context, page_id: &str) {
    let dir = task_images::dir();
    bring(ctx, page_id, move || {
        let got = crate::clip::paste_image().and_then(|p| task_images::add_file(&dir, &p));
        vec![got.map_err(|e| crate::trf!("Pas d'image : {e}", "No image: {e}"))]
    });
}

/// Joins the file the person chooses.
fn bring_chosen(ctx: &egui::Context, page_id: &str) {
    let (again, id) = (ctx.clone(), page_id.to_string());
    bring(ctx, page_id, move || {
        let prompt = crate::tr!(
            "Choisis une image à joindre",
            "Choose a picture to join"
        );
        if let Some(p) = crate::opener::pick_image(prompt) {
            bring_files(&again, &id, vec![p]);
        }
        vec![]
    });
}

/// The pictures joined to the task being written, with those that have just come: dropped on
/// the window, or pasted in the `field`. Whether others are still coming.
pub(in crate::app) fn joined(ui: &egui::Ui, page_id: &str, field: egui::Id) -> (Vec<String>, bool) {
    let ctx = ui.ctx();
    // The form « Collez un texte, joignez des images » takes them while it is open.
    if !flag(ui, ("paste-open", page_id)) {
        let dropped: Vec<PathBuf> = ui.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            bring_files(ctx, page_id, dropped);
        }
    }
    if ui.memory(|m| m.has_focus(field)) {
        let pasted = |e: &egui::Event| match e {
            egui::Event::PasteImage(i) => Some(i.clone()),
            _ => None,
        };
        let pasted: Vec<_> = ui.input(|i| i.events.iter().filter_map(pasted).collect());
        pasted
            .into_iter()
            .for_each(|i| bring_pasted(ctx, page_id, i));
    }
    let mut files: Vec<String> = ui
        .data(|d| d.get_temp(draft_key(page_id)))
        .unwrap_or_default();
    let coming = Coming::of(ctx, page_id);
    let came = std::mem::take(&mut coming.0.lock_or_recover().1);
    if !came.is_empty() {
        let mut error = None;
        for one in came {
            match one {
                Ok(name) if files.len() < IMAGES_MAX => files.push(name),
                Ok(name) => {
                    task_images::remove(&task_images::dir(), [&name]);
                    error = Some(crate::trf!(
                        "{IMAGES_MAX} images au plus",
                        "{IMAGES_MAX} pictures at most"
                    ));
                }
                Err(e) => error = Some(e),
            }
        }
        ui.data_mut(|d| d.insert_temp(error_key(page_id), error));
    }
    (files, coming.busy())
}

/// What the task being written keeps of its pictures until the next frame.
pub(in crate::app) fn keep(ui: &egui::Ui, page_id: &str, files: Vec<String>) {
    ui.data_mut(|d| d.insert_temp(draft_key(page_id), files));
}

/// The button to join a picture, `size` high.
pub(super) fn button(ui: &mut egui::Ui, page_id: &str, size: f32) {
    let said = crate::tr!("Joindre une image", "Join a picture");
    let ink = palette::TEXT_SECOND;
    let button = icons::button(ui, Icon::Image, size, ink, palette::RAISED, "");
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, said));
    choices(button.on_hover_cursor(egui::CursorIcon::PointingHand), page_id);
}

/// Under `button`, the ways to join a picture.
pub(in crate::app) fn choices(button: egui::Response, page_id: &str) {
    let button = button.on_hover_text(crate::tr!(
        "Joindre une image. Tu peux aussi la coller dans le champ ou la glisser sur la fenêtre.",
        "Join a picture. You can also paste it in the field or drop it on the window."
    ));
    menu::show(&button, |m| {
        let paste = crate::tr!("Coller une image", "Paste a picture");
        if m.item(menu::Item::new(paste)) {
            bring_clipboard(m.ctx(), page_id);
        }
        let choose = crate::tr!("Choisir une image…", "Choose a picture…");
        if m.item(menu::Item::new(choose)) {
            bring_chosen(m.ctx(), page_id);
        }
    });
}

/// Under the field: a thumbnail for each of `files`, with its cross, and what is said of them.
pub(in crate::app) fn strip(ui: &mut egui::Ui, page_id: &str, files: &mut Vec<String>, busy: bool) {
    let caption = |ui: &mut egui::Ui, said: &str, ink| {
        ui.label(words(said, typo::text(typo::CAPTION), ink));
    };
    let mut gone = None;
    if !files.is_empty() {
        let dir = task_images::dir();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            for (i, name) in files.iter().enumerate() {
                let shown = thumbnail(ui, &dir.join(name), DRAFT_SIZE, i + 1);
                let corner = shown.right_top() + egui::vec2(-CROSS - 4.0, 4.0);
                let at = egui::Rect::from_min_size(corner, egui::Vec2::splat(CROSS));
                ui.painter().rect_filled(at, 6.0, palette::RAISED);
                let said = crate::trf!("Retirer l'image {}", "Remove picture {}", i + 1);
                // Over the picture: it takes no room in the row, which it would push down.
                let mut over = ui.new_child(egui::UiBuilder::new().max_rect(at));
                let (ink, back) = (palette::TEXT, palette::BORDER);
                let cross = icons::delete_cross(&mut over, CROSS, ink, ink, back, "");
                cross.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
                if cross
                    .on_hover_text(crate::tr!("Retirer", "Remove"))
                    .clicked()
                {
                    gone = Some(i);
                }
            }
        });
    }
    if let Some(i) = gone {
        task_images::remove(&task_images::dir(), [&files.remove(i)]);
        ui.data_mut(|d| d.remove::<Option<String>>(error_key(page_id)));
    }
    if busy {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(14.0).color(palette::ACCENT_LIGHT));
            caption(
                ui,
                crate::tr!("Une image arrive…", "A picture is coming…"),
                palette::TEXT_SECOND,
            );
        });
    } else if ui.input(|i| !i.raw.hovered_files.is_empty()) {
        let said = crate::tr!(
            "Dépose l'image pour la joindre",
            "Drop the picture to join it"
        );
        caption(ui, said, palette::ACCENT_LIGHT);
    }
    // Taken back from requests given up, they can be more than a task has.
    if files.len() > IMAGES_MAX {
        let said = crate::trf!(
            "{IMAGES_MAX} images au plus : retires-en {}.",
            "{IMAGES_MAX} pictures at most: remove {}.",
            files.len() - IMAGES_MAX
        );
        caption(ui, &said, palette::DANGER);
    } else if let Some(e) = ui
        .data(|d| d.get_temp::<Option<String>>(error_key(page_id)))
        .flatten()
    {
        caption(ui, &e, palette::DANGER);
    }
}

/// The picture at `path`, which opens in the system's viewer; where it is.
fn thumbnail(ui: &mut egui::Ui, path: &std::path::Path, size: egui::Vec2, n: usize) -> egui::Rect {
    let said = crate::trf!("Ouvrir l'image {n}", "Open picture {n}");
    let shown = picture(ui, &shot(ui.ctx(), path, PIXELS), size, &said);
    let rect = shown.rect;
    if shown.on_hover_text(said).clicked() {
        let _ = crate::opener::open_path(path);
    }
    rect
}

/// « 2 images jointes ». None without any.
pub(super) fn count(images: &StepImages) -> Option<String> {
    match images.files.len() {
        0 => None,
        1 => Some(crate::tr!("1 image jointe", "1 picture joined").into()),
        n => Some(crate::trf!("{n} images jointes", "{n} pictures joined")),
    }
}

/// Under a question sent to the AI: its pictures, by their names, small and from the right.
pub(in crate::app) fn sent(ui: &mut egui::Ui, names: &[String]) {
    let paths = task_images::paths(&task_images::dir(), &StepImages::of(names.to_vec()));
    let right = egui::Layout::right_to_left(egui::Align::Min).with_main_wrap(true);
    let row = egui::vec2(ui.available_width(), DRAFT_SIZE.y);
    ui.allocate_ui_with_layout(row, right, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        // Drawn from the right: the first one is the leftmost.
        for (i, p) in paths.iter().enumerate().rev() {
            thumbnail(ui, p, DRAFT_SIZE, i + 1);
        }
        if paths.len() < names.len() {
            let missing = names.len() - paths.len();
            let said = crate::trf!(
                "{missing} image(s) introuvable(s)",
                "{missing} picture(s) missing"
            );
            ui.label(words(&said, typo::text(typo::CAPTION), palette::TEXT_FAINT));
        }
    });
}

/// In a task's details: its pictures, and those this computer doesn't have.
pub(super) fn details(ui: &mut egui::Ui, images: &StepImages) {
    let paths = task_images::paths(&task_images::dir(), images);
    if !paths.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            for (i, p) in paths.iter().enumerate() {
                thumbnail(ui, p, DETAIL_SIZE, i + 1);
            }
        });
    }
    let missing = images.files.len() - paths.len();
    if missing == 0 {
        return;
    }
    let said = if images.here() {
        crate::trf!(
            "{missing} image(s) introuvable(s) : le fichier n'est plus sur cet ordinateur.",
            "{missing} picture(s) missing: the file is no longer on this computer."
        )
    } else {
        crate::trf!(
            "{missing} image(s) non visible(s) ici : elles sont restées sur l'ordinateur où la tâche a été écrite.",
            "{missing} picture(s) not shown here: they stayed on the computer where the task was written."
        )
    };
    ui.label(words(said, typo::text(13.0), palette::TEXT_FAINT));
}
