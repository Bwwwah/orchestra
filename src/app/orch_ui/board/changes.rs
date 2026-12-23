//! « Changements », opened by « Voir les changements » over the session followed, with the
//! column folded: on the left the files its copy changed, new ones included, with their
//! lines added and removed; beside them the unified diff of the one chosen, against the
//! commit the copy started from. Read again every few seconds while the AI works. A click on
//! a line opens a comment under it; the comments show there in a thread, with their stage and
//! the AI's answer. « Envoyer à … » hands it the whole batch.

use super::follow::caption;
use super::*;
use crate::changes::comments::{DiffComment, Stage};
use crate::changes::{File, Kind, Note, Row, State as FileState, shown};
use std::collections::BTreeMap;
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

/// A comment being written, under its line.
#[derive(Clone)]
struct Draft {
    note: DiffComment,
    /// Just opened: its field takes the keyboard.
    fresh: bool,
}

/// What the person did to the comments.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Edit {
    /// « Ajouter au lot ».
    Add(DiffComment),
    /// « Retirer », by the comment's id.
    Remove(String),
    /// « Envoyer à … »: the whole batch.
    Send,
}

/// The AI the batch goes to.
#[derive(Clone, Copy)]
pub(super) struct To<'a> {
    pub ai: &'a str,
    /// It works on a turn and can be written to: the batch goes at once, else with its next
    /// turn.
    pub now: bool,
    /// The session is stopping: it has no turn left for the batch.
    pub stopping: bool,
}

/// The session's comments, those being written, and what was just done to them.
struct Notes<'a> {
    run: &'a str,
    base: &'a str,
    to: To<'a>,
    comments: &'a [DiffComment],
    drafts: &'a mut Vec<Draft>,
    edit: Option<Edit>,
}

impl Notes<'_> {
    /// Every comment, those being written too.
    fn all(&self) -> impl Iterator<Item = &DiffComment> {
        self.comments
            .iter()
            .chain(self.drafts.iter().map(|d| &d.note))
    }
}

/// Whether `c` is on `f`. `twin`: the path is there twice, deleted for git (its lines are
/// the old ones) and new on the disk.
fn is_on(c: &DiffComment, f: &File, twin: bool) -> bool {
    c.file == f.path && (!twin || c.old == (f.state != FileState::New))
}

fn is_twin(files: &[&File], f: &File) -> bool {
    files.iter().filter(|x| x.path == f.path).count() > 1
}

fn stage_color(s: Stage) -> Color32 {
    match s {
        Stage::Batch => palette::BLOCKED,
        Stage::Queued | Stage::Sent => palette::SENT,
        Stage::Done => palette::DONE,
    }
}

/// The screen, for the session `run` on « title » and its `comments`: what the person did to
/// them, if anything.
pub(super) fn screen(
    ui: &mut egui::Ui,
    run: &str,
    title: &str,
    worktree: &str,
    base: &str,
    comments: &[DiffComment],
    to: To,
) -> Option<Edit> {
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
    let drafts_key = egui::Id::unique(("follow-changes-drafts", run));
    let mut drafts: Vec<Draft> = ui.data(|d| d.get_temp(drafts_key)).unwrap_or_default();
    let mut notes = Notes {
        run,
        base,
        to,
        comments,
        drafts: &mut drafts,
        edit: None,
    };
    if view(&mut page, title, read.as_ref(), &mut chosen, &mut notes) {
        close(ui.ctx());
    }
    let edit = notes.edit;
    ui.data_mut(|d| {
        d.insert_temp(drafts_key, drafts);
        if let Some(c) = chosen {
            d.insert_temp(key, c);
        }
    });
    ui.allocate_rect(full, egui::Sense::hover());
    ui.ctx().request_repaint_after(READ_EVERY);
    edit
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
    read: Option<&Read>,
    chosen: &mut Option<Chosen>,
    notes: &mut Notes,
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
    let batch = notes.comments.iter();
    let batch = batch.filter(|c| c.stage == Stage::Batch).count();
    // As high with the button as without: what is under it doesn't move.
    let row = egui::vec2(ui.available_width(), kit::BUTTON_H);
    let right = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, right, |ui| {
        if batch > 0 && send_button(ui, &notes.to, batch) {
            notes.edit = Some(Edit::Send);
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::tr!("Changements", "Changes"))
                        .font(typo::title(24.0))
                        .color(palette::TEXT),
                )
                .truncate(),
            );
        });
    });
    let from: String = notes.base.chars().take(8).collect();
    let files: &[File] = match read {
        Some(Ok(files)) => files,
        _ => &[],
    };
    // A commented file whose changes were undone stays listed, after the others.
    let mut undone: Vec<File> = vec![];
    if matches!(read, Some(Ok(_))) {
        for c in notes.all() {
            if !files.iter().chain(&undone).any(|f| f.path == c.file) {
                undone.push(File::unchanged(&c.file));
            }
        }
    }
    let listed: Vec<&File> = files.iter().chain(&undone).collect();
    if !listed.is_empty() {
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
            if batch > 0 {
                let s = crate::i18n::plural(batch);
                caption(
                    ui,
                    &crate::trf!(
                        "{batch} commentaire{s} dans le lot",
                        "{batch} comment{s} in the batch"
                    ),
                    stage_color(Stage::Batch),
                );
            }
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
        Some(Ok(_)) if listed.is_empty() => Some((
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
        .and_then(|c| listed.iter().position(|f| key_of(f) == *c))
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
        if let Some(i) = file_list(ui, &listed, at, notes.comments) {
            *chosen = Some(key_of(listed[i]));
        }
    });
    let twin = is_twin(&listed, listed[at]);
    card(ui, right, &mut |ui| file_diff(ui, listed[at], twin, notes));
    back
}

/// « Envoyer à Claude Code (2) »: true when the batch goes.
fn send_button(ui: &mut egui::Ui, to: &To, batch: usize) -> bool {
    let ai = to.ai;
    let label = crate::trf!("Envoyer à {ai} ({batch})", "Send to {ai} ({batch})");
    let button = ui
        .add_enabled_ui(!to.stopping, |ui| kit::button(ui, &label, true))
        .inner;
    let why = if to.stopping {
        crate::tr!(
            "La session s'arrête : l'IA n'a plus de tour pour les traiter.",
            "The session is stopping: the AI has no turn left to treat them."
        )
    } else if to.now {
        crate::tr!(
            "Tout le lot part en un message, sans arrêter l'IA",
            "The whole batch goes in one message, without stopping the AI"
        )
    } else {
        crate::tr!(
            "Tout le lot part en un message, au début du prochain tour de l'IA",
            "The whole batch goes in one message, when the AI's next turn begins"
        )
    };
    !to.stopping
        && button
            .on_hover_text(why)
            .on_disabled_hover_text(why)
            .clicked()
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

/// The changed files, the one at `at` raised, each with how many `comments` it has: the one
/// clicked, if any.
fn file_list(
    ui: &mut egui::Ui,
    files: &[&File],
    at: usize,
    comments: &[DiffComment],
) -> Option<usize> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    egui::ScrollArea::vertical()
        .id_salt("changes-files")
        .auto_shrink([false, false])
        .show_rows(ui, FILE_H, files.len(), |ui, range| {
            for i in range {
                let f = files[i];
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
                // Its comments on the right of that line, in the colour of the least advanced.
                let twin = is_twin(files, f);
                let stages = comments.iter().filter(|c| is_on(c, f, twin));
                let stages: Vec<Stage> = stages.map(|c| c.stage).collect();
                let mut under_w = inner.width();
                if let Some(least) = stages.iter().min() {
                    let color = stage_color(*least);
                    let n = kit::badge_text(stages.len());
                    let g = one_line(ui, &n, typo::semibold(11.0), color, 40.0);
                    let x = inner.right() - g.size().x;
                    let mid = inner.bottom() - g.size().y / 2.0;
                    let dot = egui::pos2(x - 7.0, mid);
                    ui.painter().circle_filled(dot, 3.0, color);
                    let top = mid - g.size().y / 2.0;
                    ui.painter().galley(egui::pos2(x, top), g, color);
                    under_w = dot.x - 9.0 - inner.left();
                }
                let faint = palette::TEXT_FAINT;
                let g = one_line(ui, &under, typo::text(11.5), faint, under_w);
                let y = inner.bottom() - g.size().y;
                ui.painter().galley(egui::pos2(inner.left(), y), g, faint);
                let mut said = path.clone();
                if !state.is_empty() {
                    said.push_str(&format!(", {state}"));
                }
                if let Some((a, r)) = f.counts {
                    said.push_str(&format!(", +{a} −{r}"));
                }
                if !stages.is_empty() {
                    let n = stages.len();
                    let s = crate::i18n::plural(n);
                    said.push_str(&crate::trf!(", {n} commentaire{s}", ", {n} comment{s}"));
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
            Some(Note::Same) => crate::tr!(
                "Ce fichier n'a plus de changement : seuls ses commentaires restent.",
                "This file has no change any more: only its comments are left."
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

/// What is under one line: its comments, each with whether its line changed since, and the
/// ones being written (their place in `Notes::drafts`).
#[derive(Default)]
struct Thread<'a> {
    said: Vec<(&'a DiffComment, bool)>,
    drafts: Vec<usize>,
}

/// The threads of `f` by the number of rows above them: 0 for the comments whose line is no
/// longer in the diff.
fn threads<'a>(
    f: &File,
    twin: bool,
    comments: &'a [DiffComment],
    drafts: &[Draft],
) -> BTreeMap<usize, Thread<'a>> {
    let mut out: BTreeMap<usize, Thread> = BTreeMap::new();
    for c in comments.iter().filter(|c| is_on(c, f, twin)) {
        let p = c.place(&f.rows);
        let under = out.entry(p.row.map_or(0, |i| i + 1)).or_default();
        under.said.push((c, p.changed));
    }
    for (i, d) in drafts.iter().enumerate() {
        if is_on(&d.note, f, twin) {
            let row = d.note.place(&f.rows).row;
            let under = out.entry(row.map_or(0, |i| i + 1)).or_default();
            under.drafts.push(i);
        }
    }
    out
}

/// What a click in a thread asks for.
enum Said {
    Add(usize),
    Cancel(usize),
    Remove(String),
}

/// Words that act, on a comment's line.
fn quiet_link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(typo::medium(typo::CAPTION))
                .color(palette::TEXT_SECOND),
        )
        .sense(egui::Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A line's comments, then the field of the one being written.
fn thread(ui: &mut egui::Ui, t: &Thread, ai: &str, drafts: &mut [Draft]) -> Option<Said> {
    let mut out = None;
    let frame = egui::Frame::new()
        .fill(palette::CARD_HOVER)
        .stroke(egui::Stroke::new(1.0, palette::BORDER))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .outer_margin(egui::Margin::symmetric(8, 6));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        for (c, changed) in &t.said {
            ui.horizontal(|ui| {
                let color = stage_color(c.stage);
                // The words beside it say the stage already.
                kit::status_dot(ui, color, c.stage.label());
                ui.label(
                    RichText::new(c.stage.label())
                        .font(typo::semibold(typo::CAPTION))
                        .color(color),
                );
                if c.stage <= Stage::Queued
                    && quiet_link(ui, crate::tr!("Retirer", "Remove")).clicked()
                {
                    out = Some(Said::Remove(c.id.clone()));
                }
            });
            if *changed {
                let was = crate::richtext::one_line(&c.quote, 160);
                caption(
                    ui,
                    &crate::trf!(
                        "Ligne {} changée depuis : {was}",
                        "Line {} changed since: {was}",
                        c.line
                    ),
                    palette::TEXT_FAINT,
                );
            }
            words(ui, &c.text, typo::text(13.5), palette::TEXT);
            if !c.reply.is_empty() {
                let reply = crate::trf!("{ai} : {}", "{ai}: {}", c.reply);
                words(ui, &reply, typo::text(13.5), palette::TEXT_SECOND);
            }
        }
        for i in &t.drafts {
            let d = &mut drafts[*i];
            let field = ui.add(
                egui::TextEdit::multiline(&mut d.note.text)
                    .id(egui::Id::unique(("changes-draft", &d.note.id)))
                    .font(typo::text(13.5))
                    .hint_text(crate::app::faces::hint(ui, crate::tr!(
                        "Ce que l'IA doit changer ici…",
                        "What the AI should change here…"
                    )))
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            let fresh = std::mem::take(&mut d.fresh);
            if fresh {
                field.request_focus();
            }
            let buttons = ui.horizontal(|ui| {
                if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                    out = Some(Said::Cancel(*i));
                }
                let can = !d.note.text.trim().is_empty();
                let add = ui
                    .add_enabled_ui(can, |ui| {
                        kit::button(ui, crate::tr!("Ajouter au lot", "Add to the batch"), true)
                    })
                    .inner;
                if can && add.clicked() {
                    out = Some(Said::Add(*i));
                }
            });
            if fresh {
                buttons.response.scroll_to_me(None);
            }
        }
    });
    out
}

/// The unified diff of one file, under its path, each line's thread under it.
fn file_diff(ui: &mut egui::Ui, f: &File, twin: bool, notes: &mut Notes) {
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
    let threads = threads(f, twin, notes.comments, notes.drafts);
    if f.rows.is_empty() && threads.is_empty() {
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
    // The threads' heights, as last drawn: the lines under them are placed from these.
    let heights_key = egui::Id::unique(("changes-threads", notes.run, key_of(f)));
    let mut heights: BTreeMap<usize, f32> =
        ui.data(|d| d.get_temp(heights_key)).unwrap_or_default();
    heights.retain(|at, _| threads.contains_key(at));
    let mut drawn: BTreeMap<usize, f32> = BTreeMap::new();
    let mut said = None;
    let mut clicked = None;
    egui::ScrollArea::both()
        .id_salt(("changes-diff", &f.path))
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, seen| {
            let top = ui.max_rect().min;
            let rows_h = f.rows.len() as f32 * LINE_H;
            ui.set_min_size(egui::vec2(w, rows_h + heights.values().sum::<f32>()));
            let mut y = 0.0;
            for i in 0..=f.rows.len() {
                // Only the lines in sight are drawn, but every thread is, to know its height.
                if let Some(t) = threads.get(&i) {
                    // As wide as the view, and still when the code scrolls sideways.
                    let at = egui::pos2(top.x + seen.left(), top.y + y);
                    let room = egui::vec2(seen.width(), 1000.0);
                    let mut under = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("thread", i))
                            .max_rect(egui::Rect::from_min_size(at, room))
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    said = thread(&mut under, t, notes.to.ai, notes.drafts).or(said.take());
                    drawn.insert(i, under.min_rect().height().ceil());
                    y += heights.get(&i).copied().unwrap_or(0.0);
                }
                let Some(r) = f.rows.get(i) else {
                    break;
                };
                if y + LINE_H >= seen.top() && y <= seen.bottom() {
                    let at = egui::pos2(top.x, top.y + y);
                    let rect = egui::Rect::from_min_size(at, egui::vec2(w, LINE_H));
                    if diff_line(ui, r, rect, i, number_w, cell) {
                        clicked = Some(i);
                    }
                }
                y += LINE_H;
            }
        });
    if drawn != heights {
        // Drawn again at once with the right heights, before anything shows.
        ui.ctx().request_discard("a thread's height changed");
        ui.ctx().request_repaint();
        ui.data_mut(|d| d.insert_temp(heights_key, drawn));
    }
    if let Some(i) = clicked {
        match threads.get(&(i + 1)).and_then(|t| t.drafts.first()) {
            Some(d) => notes.drafts[*d].fresh = true,
            None => {
                // One left empty elsewhere goes away.
                notes.drafts.retain(|d| !d.note.text.trim().is_empty());
                let note = DiffComment::on(notes.run, notes.base, &f.path, &f.rows[i]);
                notes
                    .drafts
                    .extend(note.map(|note| Draft { note, fresh: true }));
            }
        }
        return;
    }
    match said {
        Some(Said::Remove(id)) => notes.edit = Some(Edit::Remove(id)),
        Some(Said::Cancel(i)) => {
            notes.drafts.remove(i);
        }
        Some(Said::Add(i)) => notes.edit = notes.drafts.remove(i).note.written().map(Edit::Add),
        None => {}
    }
}

/// One line: its number before, its number after, its sign, its text. True when it is
/// clicked, to comment it.
fn diff_line(
    ui: &mut egui::Ui,
    r: &Row,
    rect: egui::Rect,
    i: usize,
    number_w: f32,
    cell: f32,
) -> bool {
    let takes = r.old.or(r.new).is_some();
    let sense = if takes {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let resp = ui.interact(rect, ui.scope_id().with(("line", i)), sense);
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
    let role = if takes {
        egui::Role::Button
    } else {
        egui::Role::Label
    };
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(role, true, format!("{sign} {text}").trim_start())
    });
    if !takes {
        return false;
    }
    // Under the pointer or the keyboard: the mark that says it can be commented.
    if resp.hovered() || resp.has_focus() {
        let mark = egui::Rect::from_center_size(
            egui::pos2(rect.left() + LINE_H / 2.0, mid),
            egui::Vec2::splat(LINE_H - 4.0),
        );
        let p = ui.painter();
        p.rect_filled(mark, 4.0, palette::ACCENT);
        p.text(
            mark.center(),
            egui::Align2::CENTER_CENTER,
            "+",
            typo::semibold(13.0),
            Color32::WHITE,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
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
        stopping: bool,
        /// How many times the batch was sent.
        sent: usize,
        comments: Vec<DiffComment>,
        drafts: Vec<Draft>,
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
                let mut notes = Notes {
                    run: "r1",
                    base: "0123456789abcdef",
                    to: To {
                        ai: "Claude Code",
                        now: true,
                        stopping: s.stopping,
                    },
                    comments: &s.comments,
                    drafts: &mut s.drafts,
                    edit: None,
                };
                let title = "Écrire l'écran";
                s.back |= view(ui, title, read.as_ref(), &mut s.chosen, &mut notes);
                match notes.edit {
                    Some(Edit::Add(c)) => s.comments.push(c),
                    Some(Edit::Remove(id)) => s.comments.retain(|c| c.id != id),
                    Some(Edit::Send) => s.sent += 1,
                    None => {}
                }
            },
            S {
                ready: false,
                read,
                chosen: None,
                back: false,
                stopping: false,
                sent: 0,
                comments: vec![],
                drafts: vec![],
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

    /// Clicks « label », then lets time pass: two clicks in a row would make a double one.
    fn click(h: &mut Harness<'_, S>, label: &str) {
        h.get_by_label(label).click();
        h.run();
        h.run_steps(24);
    }

    fn comment(f: &File, row: usize, text: &str, stage: Stage) -> DiffComment {
        let mut c = DiffComment::on("r1", "0123456789abcdef", &f.path, &f.rows[row]).unwrap();
        c.text = text.into();
        DiffComment {
            stage,
            ..c.written().unwrap()
        }
    }

    #[test]
    fn a_click_on_a_line_comments_it() {
        let mut h = harness(Some(Ok(Arc::new(two()))));
        let below = h.get_by_label("+ fn board() { follow() }").rect();
        click(&mut h, "- fn board() {}");
        // The field is under its line, over the next one, and has the keyboard.
        let removed = h.get_by_label("- fn board() {}").rect();
        let cancel = h.get_by_label("Annuler").rect();
        let added = h.get_by_label("+ fn board() { follow() }").rect();
        assert!(removed.bottom() < cancel.top() && cancel.bottom() < added.top());
        h.get_by_role(egui::accesskit::Role::MultilineTextInput)
            .type_text("Pourquoi ?");
        h.run();
        assert_eq!(h.state().drafts[0].note.text, "Pourquoi ?");
        // A click on another line keeps what is written.
        click(&mut h, "+ fn board() { follow() }");
        assert_eq!(h.state().drafts.len(), 2);
        // That one is still empty: a third click takes its place.
        click(&mut h, "- fn board() {}");
        assert_eq!(h.state().drafts.len(), 2);
        h.state_mut().drafts.truncate(1);
        h.run();
        click(&mut h, "Ajouter au lot");
        assert!(h.state().drafts.is_empty());
        let c = h.state().comments[0].clone();
        assert_eq!((c.old, c.line, c.text.as_str()), (true, 1, "Pourquoi ?"));
        assert_eq!((c.run.as_str(), c.stage), ("r1", Stage::Batch));
        h.get_by_label("Pourquoi ?");
        h.get_by_label("1 commentaire dans le lot");
        h.get_by_label("src/board.rs, +1 −1, 1 commentaire");
        // Taken out: the lines are back where they were.
        click(&mut h, "Retirer");
        assert!(h.state().comments.is_empty());
        assert_eq!(
            h.get_by_label("+ fn board() { follow() }").rect().top(),
            below.top()
        );
    }

    #[test]
    fn a_comment_can_be_cancelled_and_a_hunk_takes_none() {
        let mut h = harness(Some(Ok(Arc::new(two()))));
        click(&mut h, "@@ -1 +1 @@");
        assert!(h.state().drafts.is_empty());
        click(&mut h, "- fn board() {}");
        click(&mut h, "Annuler");
        assert!(h.state().drafts.is_empty() && h.state().comments.is_empty());
        assert!(h.query_by_label("Ajouter au lot").is_none());
    }

    #[test]
    fn each_comment_says_its_stage_in_its_colour() {
        let mut h = harness(Some(Ok(Arc::new(two()))));
        let f = &two()[0];
        h.state_mut().comments = vec![
            comment(f, 1, "un", Stage::Batch),
            comment(f, 1, "deux", Stage::Sent),
            comment(f, 2, "trois", Stage::Done),
        ];
        h.run();
        let dots: Vec<Color32> = h
            .output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Circle(c) if c.radius == kit::DOT / 2.0 => Some(c.fill),
                _ => None,
            })
            .collect();
        assert_eq!(dots, [palette::BLOCKED, palette::SENT, palette::DONE]);
        // Only the one not sent yet can leave.
        h.get_by_label("Retirer");
        h.get_by_label("src/board.rs, +1 −1, 3 commentaires");
        // The ones of a line are in the order they were written.
        assert!(h.get_by_label("un").rect().bottom() < h.get_by_label("deux").rect().top());
    }

    #[test]
    fn the_batch_is_sent_from_the_top_of_the_screen() {
        let mut h = harness(Some(Ok(Arc::new(two()))));
        let f = &two()[0];
        let line = h.get_by_label("- fn board() {}").rect();
        assert!(h.query_by_label_contains("Envoyer à").is_none());
        h.state_mut().comments = vec![
            comment(f, 1, "un", Stage::Batch),
            comment(f, 2, "deux", Stage::Batch),
            comment(f, 2, "trois", Stage::Sent),
        ];
        h.run();
        // The button takes no room from the diff.
        assert_eq!(h.get_by_label("- fn board() {}").rect().top(), line.top());
        click(&mut h, "Envoyer à Claude Code (2)");
        assert_eq!(h.state().sent, 1);
        // Stopping: no turn left for them.
        h.state_mut().stopping = true;
        h.run();
        click(&mut h, "Envoyer à Claude Code (2)");
        assert_eq!(h.state().sent, 1);
        // All sent: the button goes away.
        for c in &mut h.state_mut().comments {
            c.stage = Stage::Queued;
        }
        h.run();
        assert!(h.query_by_label_contains("Envoyer à").is_none());
        // One waiting for the next turn can still leave.
        h.state_mut().comments.truncate(1);
        h.run();
        // Its dot, and the words beside it.
        assert_eq!(h.get_all_by_label("Part au prochain tour").count(), 2);
        click(&mut h, "Retirer");
        assert!(h.state().comments.is_empty());
    }

    #[test]
    fn the_answer_of_the_ai_is_under_the_comment() {
        let mut h = harness(Some(Ok(Arc::new(two()))));
        h.state_mut().comments = vec![DiffComment {
            reply: "Renommé.".into(),
            ..comment(&two()[0], 1, "Renomme", Stage::Done)
        }];
        h.run();
        let said = h.get_by_label("Renomme").rect();
        let reply = h.get_by_label("Claude Code : Renommé.").rect();
        assert!(said.bottom() < reply.top());
        assert!(reply.bottom() < h.get_by_label("+ fn board() { follow() }").rect().top());
    }

    #[test]
    fn a_comment_outlives_its_line_and_its_file() {
        let mut files = two();
        let mut h = harness(Some(Ok(Arc::new(files.clone()))));
        h.state_mut().comments = vec![comment(&files[0], 2, "Renomme", Stage::Batch)];
        files[0].rows[2].text = "fn other() {}".into();
        h.state_mut().read = Some(Ok(Arc::new(files.clone())));
        h.run();
        h.get_by_label("Ligne 1 changée depuis : fn board() { follow() }");
        // The file is as it was before the session: it stays for its comment.
        files.remove(0);
        h.state_mut().read = Some(Ok(Arc::new(files)));
        h.run();
        click(&mut h, "src/board.rs, 1 commentaire");
        h.get_by_label("Ce fichier n'a plus de changement : seuls ses commentaires restent.");
        h.get_by_label("Renomme");
        h.get_by_label("1 fichier");
    }

    #[test]
    fn a_path_there_twice_keeps_each_side_s_comments() {
        let gone = file(
            "a",
            FileState::Deleted,
            Some((0, 1)),
            vec![row(Kind::Removed, Some(1), None, "x")],
        );
        let new = file(
            "a",
            FileState::New,
            Some((1, 0)),
            vec![row(Kind::Added, None, Some(1), "x")],
        );
        let mut h = harness(Some(Ok(Arc::new(vec![gone.clone(), new]))));
        h.state_mut().comments = vec![comment(&gone, 0, "c", Stage::Batch)];
        h.run();
        h.get_by_label("a, supprimé, +0 −1, 1 commentaire");
        h.get_by_label("a, nouveau, +1 −0");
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
