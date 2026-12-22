//! « Changements », opened by « Voir les changements » over the session followed, with the
//! column folded: on the left the files its copy changed, new ones included, with their
//! lines added and removed; beside them the unified diff of the one chosen, against the
//! commit the copy started from. Read again every few seconds while the AI works.

use super::follow::caption;
use super::*;
use crate::changes::{File, Kind, Note, Row, State as FileState, shown};
use std::sync::{Arc, Mutex};

/// Around the screen.
const PAD: f32 = 24.0;
/// The files' part of the width, within these bounds.
const FILES_SHARE: f32 = 0.28;
const FILES_MIN_W: f32 = 180.0;
const FILES_MAX_W: f32 = 320.0;
/// A file in the list: its name, then its folder under it.
const FILE_H: f32 = 46.0;
/// A line of the diff, its font's size, and the room beside each number.
const LINE_H: f32 = 20.0;
const CODE: f32 = 12.5;
const NUMBER_PAD: f32 = 8.0;
/// Behind a line added, and a line removed.
const ADDED_BG: Color32 = Color32::from_rgb(0x0F, 0x24, 0x18);
const REMOVED_BG: Color32 = Color32::from_rgb(0x2A, 0x14, 0x16);
/// How long after a reading the copy is read again.
const READ_EVERY: Duration = Duration::from_secs(5);

type Read = Result<Arc<Vec<File>>, String>;

/// The last reading of a session's copy, made on a thread.
#[derive(Default)]
struct Slot {
    busy: bool,
    at: Option<Instant>,
    read: Option<Read>,
}

/// The session whose changes are on the screen, if any.
fn open_key() -> egui::Id {
    egui::Id::unique("follow-changes-open")
}

pub(super) fn open(ctx: &egui::Context, run: &str) {
    ctx.data_mut(|d| d.insert_temp(open_key(), run.to_string()));
}

pub(super) fn is_open(ctx: &egui::Context, run: &str) -> bool {
    ctx.data(|d| d.get_temp::<String>(open_key()))
        .is_some_and(|r| r == run)
}

fn close(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<String>(open_key()));
}

/// What the copy changed, as last read; None until the first reading.
fn latest(ctx: &egui::Context, run: &str, worktree: &str, base: &str) -> Option<Read> {
    let key = egui::Id::unique(("follow-changes", run));
    let slot: Arc<Mutex<Slot>> =
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Slot>>>(key).clone());
    let mut s = slot.lock().ok()?;
    if !s.busy && s.at.is_none_or(|t| t.elapsed() >= READ_EVERY) {
        s.busy = true;
        let (slot, ctx) = (slot.clone(), ctx.clone());
        let (worktree, base) = (worktree.to_string(), base.to_string());
        std::thread::spawn(move || {
            let read = crate::changes::read(&worktree, &base).map(Arc::new);
            if let Ok(mut s) = slot.lock() {
                *s = Slot {
                    busy: false,
                    at: Some(Instant::now()),
                    read: Some(read),
                };
            }
            ctx.request_repaint();
        });
    }
    s.read.clone()
}

/// The screen, for the session `run` on « title ».
pub(super) fn screen(ui: &mut egui::Ui, run: &str, title: &str, worktree: &str, base: &str) {
    let full = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full, 0.0, palette::BG);
    let inner = egui::Rect::from_min_max(
        full.min + egui::vec2(PAD, 20.0),
        full.max - egui::vec2(PAD, PAD),
    );
    let read = latest(ui.ctx(), run, worktree, base);
    let key = egui::Id::unique(("follow-changes-file", run));
    let mut chosen: Option<Chosen> = ui.data(|d| d.get_temp(key));
    let mut page = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    if view(&mut page, title, base, read.as_ref(), &mut chosen) {
        close(ui.ctx());
    }
    if let Some(c) = chosen {
        ui.data_mut(|d| d.insert_temp(key, c));
    }
    ui.allocate_rect(full, egui::Sense::hover());
    ui.ctx().request_repaint_after(READ_EVERY);
}

/// The file chosen: a path may be there twice, deleted for git and new on the disk.
type Chosen = (String, bool);

fn key_of(f: &File) -> Chosen {
    (f.path.clone(), f.state == FileState::New)
}

/// The whole screen but its reading. True when the person goes back to the session.
fn view(
    ui: &mut egui::Ui,
    title: &str,
    base: &str,
    read: Option<&Read>,
    chosen: &mut Option<Chosen>,
) -> bool {
    ui.spacing_mut().item_spacing.y = 6.0;
    let back = ui
        .add(
            egui::Label::new(
                RichText::new(format!("‹ {title}"))
                    .font(typo::medium(13.0))
                    .color(palette::TEXT_SECOND),
            )
            .truncate()
            .sense(egui::Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(crate::tr!("Revenir à la session", "Back to the session"))
        .clicked();
    ui.label(
        RichText::new(crate::tr!("Changements", "Changes"))
            .font(typo::title(24.0))
            .color(palette::TEXT),
    );
    let from: String = base.chars().take(8).collect();
    let files: &[File] = match read {
        Some(Ok(files)) => files,
        _ => &[],
    };
    if !files.is_empty() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let n = files.len();
            let s = crate::i18n::plural(n);
            caption(
                ui,
                &crate::trf!("{n} fichier{s}", "{n} file{s}"),
                palette::TEXT_SECOND,
            );
            let (a, r) = files
                .iter()
                .filter_map(|f| f.counts)
                .fold((0u64, 0u64), |t, c| {
                    (t.0 + u64::from(c.0), t.1 + u64::from(c.1))
                });
            caption(ui, &format!("+{a}"), palette::DONE);
            caption(ui, &format!("−{r}"), palette::SENT_BACK);
            caption(
                ui,
                &crate::trf!("depuis {from}", "since {from}"),
                palette::TEXT_FAINT,
            );
        });
    }
    ui.add_space(10.0);
    let says = match read {
        None => Some((
            crate::tr!("Lecture…", "Reading…").to_string(),
            palette::TEXT_FAINT,
        )),
        Some(Err(e)) => Some((
            crate::trf!(
                "Les changements n'ont pas pu être lus : {e}",
                "The changes couldn't be read: {e}"
            ),
            palette::BLOCKED,
        )),
        Some(Ok(f)) if f.is_empty() => Some((
            crate::trf!(
                "Rien de changé depuis {from}.",
                "Nothing changed since {from}."
            ),
            palette::TEXT_FAINT,
        )),
        Some(Ok(_)) => None,
    };
    if let Some((text, color)) = says {
        words(ui, &text, typo::text(typo::TEXT), color);
        return back;
    }
    // The one chosen may be gone from the list since: the first one then.
    let at = chosen
        .as_ref()
        .and_then(|c| files.iter().position(|f| key_of(f) == *c))
        .unwrap_or(0);
    let room = ui.available_rect_before_wrap();
    let split = room.left() + (room.width() * FILES_SHARE).clamp(FILES_MIN_W, FILES_MAX_W);
    let left = egui::Rect::from_min_max(room.min, egui::pos2(split, room.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split + GAP, room.top()), room.max);
    let card = |ui: &mut egui::Ui, r: egui::Rect, add: &mut dyn FnMut(&mut egui::Ui)| {
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(r.left().to_bits())
                .max_rect(r)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        c.set_clip_rect(r.intersect(ui.clip_rect()));
        kit::card_frame()
            .inner_margin(egui::Margin::same(8))
            .show(&mut c, |ui| {
                ui.set_min_size(ui.available_size());
                add(ui);
            });
    };
    card(ui, left, &mut |ui| {
        if let Some(i) = file_list(ui, files, at) {
            *chosen = Some(key_of(&files[i]));
        }
    });
    card(ui, right, &mut |ui| file_diff(ui, &files[at]));
    back
}

/// « src/app » and « follow.rs ».
fn split_path(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn one_line(ui: &egui::Ui, text: &str, font: FontId, color: Color32, w: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat::simple(font, color),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(w.max(1.0));
    ui.painter().layout_job(job)
}

/// The changed files, the one at `at` raised: the one clicked, if any.
fn file_list(ui: &mut egui::Ui, files: &[File], at: usize) -> Option<usize> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    egui::ScrollArea::vertical()
        .id_salt("changes-files")
        .auto_shrink([false, false])
        .show_rows(ui, FILE_H, files.len(), |ui, range| {
            for i in range {
                let f = &files[i];
                let size = egui::vec2(ui.available_width(), FILE_H);
                let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                if i == at || resp.hovered() {
                    let fill = if i == at {
                        palette::RAISED
                    } else {
                        palette::CARD_HOVER
                    };
                    ui.painter().rect_filled(rect, 8.0, fill);
                }
                let inner = rect.shrink2(egui::vec2(8.0, 5.0));
                // The counters on the right of the name, which gets the rest.
                let mut right = inner.right();
                if let Some((a, r)) = f.counts {
                    for (text, color) in [
                        (format!("−{r}"), palette::SENT_BACK),
                        (format!("+{a}"), palette::DONE),
                    ] {
                        let g = one_line(ui, &text, typo::code(11.0), color, 80.0);
                        right -= g.size().x;
                        ui.painter()
                            .galley(egui::pos2(right, inner.top() + 2.0), g, color);
                        right -= 6.0;
                    }
                }
                let path = shown(&f.path);
                let (dir, name) = split_path(&path);
                let g = one_line(
                    ui,
                    name,
                    typo::medium(13.0),
                    palette::TEXT,
                    right - inner.left() - 4.0,
                );
                ui.painter().galley(inner.min, g, palette::TEXT);
                let state = match f.state {
                    FileState::New => crate::tr!("nouveau", "new"),
                    FileState::Deleted => crate::tr!("supprimé", "deleted"),
                    FileState::Changed => "",
                };
                let under = [state, dir]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                let faint = palette::TEXT_FAINT;
                let g = one_line(ui, &under, typo::text(11.5), faint, inner.width());
                let y = inner.bottom() - g.size().y;
                ui.painter().galley(egui::pos2(inner.left(), y), g, faint);
                let mut said = path.clone();
                if !state.is_empty() {
                    said.push_str(&format!(", {state}"));
                }
                if let Some((a, r)) = f.counts {
                    said.push_str(&format!(", +{a} −{r}"));
                }
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, i == at, &said)
                });
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(&path)
                    .clicked()
                {
                    picked = Some(i);
                }
            }
        });
    picked
}

/// Why the lines of `f` aren't there, or not all.
fn note_text(f: &File) -> Option<String> {
    Some(
        match f.note {
            Some(Note::Binary) => crate::tr!(
                "Fichier binaire : ses changements ne se lisent pas ligne par ligne.",
                "A binary file: its changes can't be read line by line."
            ),
            Some(Note::Cut) => {
                return Some(crate::trf!(
                    "Fichier très long : seules les {} premières lignes du diff sont montrées.",
                    "A very long file: only the first {} lines of the diff are shown.",
                    f.rows.len()
                ));
            }
            Some(Note::TooBig) => crate::tr!(
                "Nouveau fichier trop gros pour être montré ici.",
                "A new file too big to be shown here."
            ),
            Some(Note::NotAFile) => crate::tr!(
                "Un dossier avec son propre dépôt git, ou autre chose qu'un fichier : son contenu n'est pas montré.",
                "A folder with a git repository of its own, or something other than a file: its content isn't shown."
            ),
            Some(Note::Unmerged) => crate::tr!(
                "Fichier en conflit après une fusion.",
                "A file left in conflict by a merge."
            ),
            Some(Note::Unreadable) => crate::tr!(
                "Ce fichier n'a pas pu être lu.",
                "This file couldn't be read."
            ),
            None if f.rows.is_empty() => crate::tr!(
                "Aucune ligne changée : le fichier est vide, ou seuls ses droits ont changé.",
                "No line changed: the file is empty, or only its permissions changed."
            ),
            None => return None,
        }
        .to_string(),
    )
}

/// The unified diff of one file, under its path.
fn file_diff(ui: &mut egui::Ui, f: &File) {
    ui.add(
        egui::Label::new(
            RichText::new(shown(&f.path))
                .font(typo::code(12.5))
                .color(palette::TEXT_SECOND),
        )
        .truncate(),
    );
    if let Some(note) = note_text(f) {
        words(ui, &note, typo::text(13.0), palette::TEXT_FAINT);
    }
    if f.rows.is_empty() {
        return;
    }
    let cell = ui
        .fonts_mut(|x| x.glyph_width(&typo::code(CODE), 'M'))
        .max(1.0);
    let last = f.rows.iter().rev().find_map(|r| r.new.max(r.old));
    let digits = last.unwrap_or(0).to_string().len().max(3);
    let number_w = digits as f32 * cell + 2.0 * NUMBER_PAD;
    // Every line as wide as the longest, so the fills line up when it scrolls sideways.
    let view = ui.available_width() - ui.spacing().scroll.allocated_width();
    let w = (2.0 * number_w + (f.widest + 4) as f32 * cell).max(view);
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .id_salt(("changes-diff", &f.path))
        .auto_shrink([false, false])
        .show_rows(ui, LINE_H, f.rows.len(), |ui, range| {
            for r in &f.rows[range] {
                diff_line(ui, r, w, number_w, cell);
            }
        });
}

/// One line: its number before, its number after, its sign, its text.
fn diff_line(ui: &mut egui::Ui, r: &Row, w: f32, number_w: f32, cell: f32) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, LINE_H), egui::Sense::hover());
    let (fill, sign, sign_ink, ink) = match r.kind {
        Kind::Added => (Some(ADDED_BG), "+", palette::DONE, palette::TEXT),
        Kind::Removed => (Some(REMOVED_BG), "-", palette::SENT_BACK, palette::TEXT),
        Kind::Hunk => (
            Some(palette::CARD_HOVER),
            "",
            palette::TEXT_FAINT,
            palette::TEXT_FAINT,
        ),
        Kind::Same | Kind::NoNewline => (None, "", palette::TEXT_FAINT, palette::TEXT_SECOND),
    };
    let text = match r.kind {
        Kind::NoNewline => crate::tr!(
            "(pas de retour à la ligne à la fin du fichier)",
            "(no line end at the end of the file)"
        ),
        _ => r.text.as_str(),
    };
    let p = ui.painter();
    if let Some(fill) = fill {
        p.rect_filled(rect, 0.0, fill);
    }
    let font = typo::code(CODE);
    let mid = rect.center().y;
    for (n, right) in [(r.old, number_w), (r.new, 2.0 * number_w)] {
        if let Some(n) = n {
            p.text(
                egui::pos2(rect.left() + right - NUMBER_PAD, mid),
                egui::Align2::RIGHT_CENTER,
                n.to_string(),
                font.clone(),
                palette::TEXT_FAINT,
            );
        }
    }
    let x = rect.left() + 2.0 * number_w + cell;
    p.text(
        egui::pos2(x, mid),
        egui::Align2::LEFT_CENTER,
        sign,
        font.clone(),
        sign_ink,
    );
    let ink = if r.kind == Kind::NoNewline {
        palette::TEXT_FAINT
    } else {
        ink
    };
    p.text(
        egui::pos2(x + 2.0 * cell, mid),
        egui::Align2::LEFT_CENTER,
        text,
        font,
        ink,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Label,
            true,
            format!("{sign} {text}").trim_start(),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct S {
        ready: bool,
        read: Option<Read>,
        chosen: Option<Chosen>,
        back: bool,
    }

    fn harness(read: Option<Read>) -> Harness<'static, S> {
        let mut h = Harness::builder().with_size([900.0, 500.0]).build_ui_state(
            |ui, s: &mut S| {
                if !s.ready {
                    crate::app::setup_fonts(ui.ctx());
                    s.ready = true;
                    return;
                }
                let read = s.read.clone();
                s.back |= view(
                    ui,
                    "Écrire l'écran",
                    "0123456789abcdef",
                    read.as_ref(),
                    &mut s.chosen,
                );
            },
            S {
                ready: false,
                read,
                chosen: None,
                back: false,
            },
        );
        h.run();
        h
    }

    fn row(kind: Kind, old: Option<u32>, new: Option<u32>, text: &str) -> Row {
        Row {
            kind,
            old,
            new,
            text: text.into(),
        }
    }

    fn file(path: &str, state: FileState, counts: Option<(u32, u32)>, rows: Vec<Row>) -> File {
        File {
            path: path.into(),
            state,
            counts,
            widest: rows.iter().map(|r| r.text.len()).max().unwrap_or(0),
            rows,
            note: None,
        }
    }

    fn two() -> Vec<File> {
        vec![
            file(
                "src/board.rs",
                FileState::Changed,
                Some((1, 1)),
                vec![
                    row(Kind::Hunk, None, None, "@@ -1 +1 @@"),
                    row(Kind::Removed, Some(1), None, "fn board() {}"),
                    row(Kind::Added, None, Some(1), "fn board() { follow() }"),
                ],
            ),
            file(
                "src/follow.rs",
                FileState::New,
                Some((1, 0)),
                vec![row(Kind::Added, None, Some(1), "fn follow() {}")],
            ),
        ]
    }

    fn fills(h: &Harness<'_, S>, fill: Color32) -> Vec<egui::Rect> {
        h.output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.fill == fill => Some(r.rect),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_first_file_is_shown_and_a_click_shows_another() {
        let mut h = harness(Some(Ok(Arc::new(two()))));
        h.get_by_label("2 fichiers");
        // Its lines on their colour, each the whole width of the diff.
        let removed = h.get_by_label("- fn board() {}").rect();
        let added = h.get_by_label("+ fn board() { follow() }").rect();
        assert_eq!(fills(&h, REMOVED_BG), [removed]);
        assert_eq!(fills(&h, ADDED_BG), [added]);
        assert_eq!(added.top(), removed.bottom());
        assert!(h.query_by_label("+ fn follow() {}").is_none());
        h.get_by_label("src/follow.rs, nouveau, +1 −0").click();
        h.run();
        h.get_by_label("+ fn follow() {}");
        assert!(h.query_by_label("- fn board() {}").is_none());
        // Gone from the copy since: the first file again.
        let first = two().remove(0);
        h.state_mut().read = Some(Ok(Arc::new(vec![first])));
        h.run();
        h.get_by_label("- fn board() {}");
    }

    #[test]
    fn the_crumb_goes_back_to_the_session() {
        let mut h = harness(Some(Ok(Arc::new(two()))));
        assert!(!h.state().back);
        h.get_by_label("‹ Écrire l'écran").click();
        h.run();
        assert!(h.state().back);
    }

    #[test]
    fn it_says_why_there_is_nothing_to_show() {
        harness(None).get_by_label("Lecture…");
        harness(Some(Ok(Arc::new(vec![])))).get_by_label("Rien de changé depuis 01234567.");
        harness(Some(Err("boum".into())))
            .get_by_label("Les changements n'ont pas pu être lus : boum");
        let mut logo = file("logo.png", FileState::Changed, None, vec![]);
        logo.note = Some(Note::Binary);
        harness(Some(Ok(Arc::new(vec![logo]))))
            .get_by_label("Fichier binaire : ses changements ne se lisent pas ligne par ligne.");
    }

    /// Only the lines in sight are drawn: a very long diff stays quick.
    #[test]
    fn a_long_diff_draws_only_what_is_in_sight() {
        let rows = (1..=5000)
            .map(|i| row(Kind::Added, None, Some(i), &format!("ligne {i}")))
            .collect();
        let long = file("long.txt", FileState::New, Some((5000, 0)), rows);
        let h = harness(Some(Ok(Arc::new(vec![long]))));
        h.get_by_label("+ ligne 1");
        assert!(fills(&h, ADDED_BG).len() < 40);
    }

    #[test]
    fn only_the_session_it_was_opened_on_shows_its_changes() {
        let ctx = egui::Context::default();
        assert!(!is_open(&ctx, "a"));
        open(&ctx, "a");
        assert!(is_open(&ctx, "a") && !is_open(&ctx, "b"));
        close(&ctx);
        assert!(!is_open(&ctx, "a"));
    }
}
