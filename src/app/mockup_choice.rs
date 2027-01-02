//! The choice of a mockup (`View::Mockups`), and its short form in the inbox: the options the
//! Design team brought for a step (`crate::mockups`), side by side, the one looked at in large
//! with its sheet. The person chooses one with a detail to change, asks for others, or goes on
//! without; « Annuler » takes a choice back until the next team starts.
//!
//! The rules are the project's (`project/choice.rs`). Only the clicks made here choose, never a
//! tool of the MCP server.

use super::design_team::{card, words};
use super::parts::kit;
use super::style::{self, palette, typo};
use super::*;
use crate::mockups::{self, Kept, Mockup, Sheet};
use crate::project::{DETAIL_MAX, MAX_ROUNDS, Picked, StepStatus};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod made;
pub(super) use made::{before_merge, compare_label, verdict};
use made::{Made, made_card};

const MAX_W: f32 = 1400.0;
const GAP: f32 = 16.0;
/// Below this width, the sheet goes under the large picture.
const TWO_COLUMNS: f32 = 980.0;
const SHEET_W: f32 = 340.0;
/// The width of an option above the large picture, and the height of its picture.
const OPTION_W: f32 = 260.0;
const OPTION_H: f32 = 150.0;
/// The most pixels kept of a picture, small and in large: a whole one can be 8000 a side.
const SMALL: usize = 640;
const LARGE: usize = 2400;
/// The proposals are read again this often while they are shown.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// Where the choice stands.
#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Waiting,
    /// Others were asked for, and haven't come yet.
    Others,
    /// Its name; whether it can still be undone.
    Picked(String, bool),
    /// Finished without a choice.
    Without,
    /// Nothing was proposed.
    Nothing,
}

/// What is shown of a step's mockups.
struct Page {
    task: String,
    project: String,
    stage: Stage,
    /// The choice is this person's.
    may: bool,
    /// How many times others were asked for.
    rounds: usize,
    /// The number of the proposal chosen from, and the place of the option in it.
    picked: Option<(u32, usize)>,
    /// The values of the one chosen, for a computer without the pictures.
    sheet: Option<Sheet>,
    /// The screen made, compared with the one chosen.
    made: Option<Made>,
    /// Those on this computer, oldest first.
    kept: Arc<Vec<Kept>>,
}

/// What a click asks for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Asked {
    /// The screen of the choice, from the inbox.
    Open,
    Choose { proposal: u32, place: usize, detail: String },
    Undo,
    /// Others, with the person's remark.
    Others(String),
    Without,
    /// The picture, in the system's viewer.
    View(PathBuf),
}

/// What the person does on the screen before a click settles it.
#[derive(Default)]
struct Draft {
    /// The proposal looked at (None: the last one), and the option in it (None: the advised one).
    proposal: Option<u32>,
    place: Option<usize>,
    detail: String,
    /// « Demander d'autres pistes » is open, with the remark typed.
    others: Option<String>,
    /// « Continuer sans maquette » was clicked once.
    sure: bool,
    full: bool,
    /// Something was just decided: the screen goes back to its top, where it is said.
    top: bool,
}

impl Draft {
    /// After a decision; `undone`: the choice taken back, to change it rather than redo it.
    fn after(undone: Option<Picked>) -> Draft {
        let draft = Draft { top: true, ..Default::default() };
        match undone {
            Some(p) => Draft {
                proposal: Some(p.proposal),
                place: Some(p.place),
                detail: p.detail,
                ..draft
            },
            None => draft,
        }
    }
}

/// The step the screen shows: its project's page, its id.
#[derive(Default)]
pub(super) struct ChoiceUi {
    project: String,
    step: String,
    draft: Draft,
}

impl ChoiceUi {
    pub(super) fn project(&self) -> &str {
        &self.project
    }
}

/// A picture, decoded aside: a large one would freeze the window.
#[derive(Clone)]
pub(super) enum Shot {
    Loading,
    Ready(egui::TextureHandle),
    Broken,
}

fn shot_key(path: &Path, max: usize) -> egui::Id {
    egui::Id::unique(("mockup-shot", path, max))
}

pub(super) fn shot(ctx: &egui::Context, path: &Path, max: usize) -> Shot {
    let key = shot_key(path, max);
    if let Some(known) = ctx.data(|d| d.get_temp::<Shot>(key)) {
        return known;
    }
    ctx.data_mut(|d| d.insert_temp(key, Shot::Loading));
    let (ctx, path) = (ctx.clone(), path.to_path_buf());
    std::thread::spawn(move || {
        let read = super::previews_ui::load(&ctx, &path, (max, max));
        let shot = read.map_or(Shot::Broken, Shot::Ready);
        ctx.data_mut(|d| d.insert_temp(key, shot));
        ctx.request_repaint();
    });
    Shot::Loading
}

/// The option shown: the one looked at while it is there, else the one chosen, else the advised
/// one of the last proposal.
fn looked<'a>(p: &'a Page, d: &Draft) -> Option<(&'a Kept, usize)> {
    let (n, place) = match (d.proposal, p.picked) {
        (Some(n), _) => (Some(n), d.place),
        (None, Some((n, place))) => (Some(n), Some(place)),
        (None, None) => (None, None),
    };
    let Some(k) = n.and_then(|n| p.kept.iter().find(|k| k.number == n)) else {
        let k = p.kept.last()?;
        return Some((k, advised(k)));
    };
    let place = place.filter(|p| *p < k.proposal.mockups.len());
    Some((k, place.unwrap_or_else(|| advised(k))))
}

fn advised(k: &Kept) -> usize {
    k.proposal.mockups.iter().position(|m| m.advised).unwrap_or(0)
}

/// `shot` whole in the middle of a room of `size`.
pub(super) fn picture(
    ui: &mut egui::Ui,
    shot: &Shot,
    size: egui::Vec2,
    name: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    paint.rect_filled(rect, 8.0, palette::BG);
    let said = match shot {
        Shot::Ready(t) => {
            let of = t.size_vec2();
            let scale = (size.x / of.x).min(size.y / of.y);
            let at = egui::Rect::from_center_size(rect.center(), of * scale);
            let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            paint.image(t.id(), at, uv, Color32::WHITE);
            ""
        }
        Shot::Loading => crate::tr!("Chargement…", "Loading…"),
        Shot::Broken => crate::tr!("Image illisible", "Unreadable picture"),
    };
    let ink = palette::TEXT_FAINT;
    paint.text(rect.center(), egui::Align2::CENTER_CENTER, said, typo::text(13.0), ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn caption(ui: &mut egui::Ui, said: &str, ink: Color32) {
    words(ui, said, typo::text(13.0), ink);
}

fn choose_label(k: &Kept) -> &'static str {
    if k.proposal.mockups.len() == 1 {
        crate::tr!("Valider cette maquette", "Approve this mockup")
    } else {
        crate::tr!("Choisir cette maquette", "Choose this mockup")
    }
}

/// What became of the choice, or why the person can't make it. True: they can, now.
fn stage(ui: &mut egui::Ui, p: &Page, asked: &mut Option<Asked>) -> bool {
    match &p.stage {
        Stage::Picked(name, undo) => {
            let said = crate::trf!("Maquette choisie : « {name} ».", "Mockup chosen: « {name} ».");
            if *undo && p.may {
                if kit::done_message(ui, &said) {
                    *asked = Some(Asked::Undo);
                }
            } else {
                caption(ui, &said, palette::DONE);
            }
        }
        Stage::Others => caption(
            ui,
            crate::tr!(
                "Tu as demandé d'autres pistes : elles arriveront ici, à côté de celles-ci.",
                "You asked for other options: they will come here, beside these."
            ),
            palette::ACCENT_LIGHT,
        ),
        Stage::Without => caption(
            ui,
            crate::tr!(
                "Cette tâche est terminée sans maquette choisie.",
                "This task is finished without a mockup chosen."
            ),
            palette::TEXT_SECOND,
        ),
        Stage::Nothing => caption(
            ui,
            crate::tr!(
                "Aucune maquette n'attend ton choix pour cette tâche.",
                "No mockup waits for your choice on this task."
            ),
            palette::TEXT_SECOND,
        ),
        Stage::Waiting => {
            if p.kept.is_empty() {
                let said = crate::tr!(
                    "Les images ne sont pas sur cet ordinateur : elles restent sur celui où l'IA les a dessinées. Choisis là-bas, ou décide ici sans les voir.",
                    "The pictures aren't on this computer: they stay on the one where the AI drew them. Choose there, or decide here without seeing them."
                );
                caption(ui, said, palette::BLOCKED);
            }
            if !p.may {
                let said = crate::tr!(
                    "Le choix revient à la personne responsable de la tâche, ou à un manager.",
                    "The choice is up to the person responsible for the task, or to a manager."
                );
                caption(ui, said, palette::BLOCKED);
            }
            return p.may;
        }
    }
    false
}

/// In the inbox: the last options in a column, each with its picture and « Choisir », and the
/// way to the screen that shows them in large.
fn inbox_card(ui: &mut egui::Ui, p: &Page) -> Option<Asked> {
    let mut asked = None;
    ui.spacing_mut().item_spacing.y = 10.0;
    let open = stage(ui, p, &mut asked);
    let Some(k) = p.kept.last() else {
        if open && kit::button(ui, crate::tr!("Décider", "Decide"), true).clicked() {
            asked = Some(Asked::Open);
        }
        return asked;
    };
    for (i, m) in k.proposal.mockups.iter().enumerate() {
        let option = |ui: &mut egui::Ui| {
            ui.set_width(ui.available_width());
            let wide = ui.available_width() >= 440.0;
            let w = if wide { 180.0 } else { ui.available_width() };
            let shot = shot(ui.ctx(), &k.picture(i), SMALL);
            let name = crate::trf!("Voir « {} » en grand", "See « {} » in large", m.name);
            let mut body = |ui: &mut egui::Ui| {
                if picture(ui, &shot, egui::vec2(w, 110.0), &name).clicked() {
                    asked = Some(Asked::Open);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    about(ui, m);
                    if open {
                        let r = kit::button(ui, choose_label(k), false);
                        let full = format!("{} : {}", choose_label(k), m.name);
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &full));
                        if r.clicked() {
                            let detail = String::new();
                            asked = Some(Asked::Choose { proposal: k.number, place: i, detail });
                        }
                    }
                });
            };
            if wide {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    body(ui);
                });
            } else {
                body(ui);
            }
        };
        ui.push_id(("mockup", i), |ui| {
            egui::Frame::new()
                .fill(palette::BG)
                .stroke(egui::Stroke::new(1.0, palette::BORDER))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::same(12))
                .show(ui, option);
        });
    }
    let label = if k.proposal.mockups.len() == 1 {
        crate::tr!("Voir la maquette en grand", "See the mockup in large")
    } else {
        crate::tr!("Comparer les maquettes en grand", "Compare the mockups in large")
    };
    if kit::button(ui, label, true).clicked() {
        asked = Some(Asked::Open);
    }
    asked
}

/// The name of an option, whether the AI advises it, what it is good for and what it isn't.
fn about(ui: &mut egui::Ui, m: &Mockup) {
    words(ui, &m.name, typo::semibold(typo::TEXT), palette::TEXT);
    if m.advised {
        let said = crate::tr!("Conseillée par l'IA", "Advised by the AI");
        words(ui, said, typo::medium(typo::CAPTION), palette::ACCENT_LIGHT);
    }
    caption(ui, &format!("+ {}", m.strength), palette::TEXT_SECOND);
    caption(ui, &format!("− {}", m.limit), palette::TEXT_SECOND);
}

/// The values of a mockup.
fn sheet_card(ui: &mut egui::Ui, s: &Sheet) {
    let help = crate::tr!(
        "Les valeurs notées par l'IA. Une fois la maquette choisie, les équipes suivantes les reçoivent avec l'image, ou seules sur un autre ordinateur.",
        "The values the AI noted. Once the mockup is chosen, the teams that follow get them with the picture, or alone on another computer."
    );
    card(ui, crate::tr!("Sa fiche", "Its sheet"), help, |ui| {
        let part = |ui: &mut egui::Ui, title: &str, lines: &[String]| {
            words(ui, title, typo::semibold(typo::CAPTION), palette::TEXT_FAINT);
            caption(ui, &lines.join("\n"), palette::TEXT);
        };
        part(ui, crate::tr!("Couleurs", "Colours"), &s.colors);
        part(ui, crate::tr!("Textes : tailles", "Text: sizes"), &s.fonts);
        part(ui, crate::tr!("Espacements", "Spacing"), &s.spacing);
        let (wide, narrow) = (s.widths.wide, s.widths.narrow);
        let widths = crate::trf!("{wide} px, et {narrow} px en étroit", "{wide} px, and {narrow} px when narrow");
        part(ui, crate::tr!("Largeurs dessinées", "Widths drawn"), &[widths]);
        part(ui, crate::tr!("Textes exacts", "Exact texts"), &s.texts);
        let states = [
            crate::trf!("Vide : {}", "Empty: {}", s.states.empty),
            crate::trf!("Erreur : {}", "Error: {}", s.states.error),
            crate::trf!("Chargement : {}", "Loading: {}", s.states.loading),
        ];
        part(ui, crate::tr!("États", "States"), &states);
    });
}

fn field(ui: &mut egui::Ui, text: &mut String, name: &str, hint: &str) {
    words(ui, name, typo::semibold(13.0), palette::TEXT);
    let field = egui::TextEdit::multiline(text)
        .desired_rows(2)
        .desired_width(f32::INFINITY)
        .char_limit(DETAIL_MAX)
        .font(typo::text(typo::TEXT))
        .hint_text(super::faces::hint(ui, hint));
    let r = ui.add(field);
    let typed = text.clone();
    r.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(true, &typed, &typed, hint);
        info.label = Some(name.into());
        info
    });
}

/// The person's decision: this one, others, or none.
fn decide(ui: &mut egui::Ui, p: &Page, shown: Option<(&Kept, usize)>, d: &mut Draft) -> Option<Asked> {
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        if let Some((k, _)) = shown {
            let name = crate::tr!("Un détail à changer ?", "A detail to change?");
            let hint = crate::tr!("Facultatif : « le bouton plus grand »…", "Optional: « a larger button »…");
            field(ui, &mut d.detail, name, hint);
            if kit::button(ui, choose_label(k), true).clicked() {
                let place = shown.map_or(0, |(_, i)| i);
                let detail = d.detail.trim().to_string();
                asked = Some(Asked::Choose { proposal: k.number, place, detail });
            }
        }
        if p.rounds >= MAX_ROUNDS {
            let said = crate::trf!(
                "Tu as déjà demandé d'autres pistes {MAX_ROUNDS} fois. Choisis l'une de celles-ci avec un détail à changer, ou continue sans maquette et précise ta demande dans la tâche.",
                "You already asked for other options {MAX_ROUNDS} times. Choose one of these with a detail to change, or go on without a mockup and make your request clearer in the task."
            );
            caption(ui, &said, palette::BLOCKED);
        } else if let Some(why) = &mut d.others {
            let name = crate::tr!("Que veux-tu voir changer ?", "What would you like to be different?");
            let hint = crate::tr!("Facultatif : « moins de couleurs »…", "Optional: « fewer colours »…");
            field(ui, why, name, hint);
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            if d.others.is_some() && p.rounds < MAX_ROUNDS {
                if kit::accent_button(ui, crate::tr!("Envoyer la demande", "Send the request")).clicked() {
                    let why = d.others.take().unwrap_or_default();
                    asked = Some(Asked::Others(why.trim().to_string()));
                }
                if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                    d.others = None;
                }
                return;
            }
            let others = crate::tr!("Demander d'autres pistes", "Ask for other options");
            if p.rounds < MAX_ROUNDS && kit::button(ui, others, false).clicked() {
                d.others = Some(String::new());
                d.sure = false;
            }
            // It can't be undone: a second click confirms.
            let without = if d.sure {
                crate::tr!("Confirmer : continuer sans maquette", "Confirm: go on without a mockup")
            } else {
                crate::tr!("Continuer sans maquette", "Go on without a mockup")
            };
            if kit::button(ui, without, false).clicked() {
                if d.sure {
                    asked = Some(Asked::Without);
                }
                d.sure = !d.sure;
            }
        });
    });
    asked
}

/// The option `step` places away from `at` in `k`, going round.
fn turned(k: &Kept, at: usize, step: isize) -> usize {
    let n = k.proposal.mockups.len() as isize;
    (at as isize + step).rem_euclid(n) as usize
}

/// The arrows, unless something is being typed.
fn arrows(ctx: &egui::Context) -> isize {
    if ctx.memory(|m| m.focused().is_some()) {
        return 0;
    }
    ctx.input(|i| match () {
        _ if i.key_pressed(egui::Key::ArrowRight) => 1,
        _ if i.key_pressed(egui::Key::ArrowLeft) => -1,
        _ => 0,
    })
}

/// The option over the whole window: the arrows go to the others, Escape or a click closes it.
fn full_screen(ctx: &egui::Context, k: &Kept, at: usize, d: &mut Draft) {
    let screen = ctx.viewport_rect();
    let area = egui::Area::new(egui::Id::unique("mockup-full"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(screen.min);
    let m = &k.proposal.mockups[at];
    let closed = area.show(ctx, |ui| {
        ui.painter().rect_filled(screen, 0.0, palette::BG);
        ui.set_min_size(screen.size());
        ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            let many = k.proposal.mockups.len();
            let place = if many > 1 { format!("{} · {} / {many}", m.name, at + 1) } else { m.name.clone() };
            words(ui, &place, typo::semibold(typo::TEXT), palette::TEXT);
            let said = crate::tr!("Flèches pour comparer, Échap pour fermer", "Arrows to compare, Escape to close");
            caption(ui, said, palette::TEXT_FAINT);
            let size = egui::vec2(screen.width() - 24.0, screen.bottom() - ui.cursor().top() - 12.0);
            let shot = shot(ctx, &k.picture(at), LARGE);
            let close = crate::tr!("Fermer le plein écran", "Close the full screen");
            picture(ui, &shot, size.max(egui::vec2(40.0, 40.0)), close).clicked()
        })
        .inner
    });
    let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if closed.inner || escape {
        d.full = false;
    }
}

fn option_card(ui: &mut egui::Ui, m: &Mockup, shot: &Shot, on: bool) -> bool {
    let line = if on { palette::ACCENT } else { palette::BORDER };
    let frame = egui::Frame::new()
        .fill(if on { palette::AI_CARD } else { palette::CARD })
        .stroke(egui::Stroke::new(if on { 2.0 } else { 1.0 }, line))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::same(12));
    // Its words choose it too, not only its picture.
    let whole = egui::UiBuilder::new().sense(egui::Sense::click());
    let shown = ui.scope_builder(whole, |ui| frame.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.style_mut().interaction.selectable_labels = false;
            ui.set_width(OPTION_W - 24.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            let r = picture(ui, shot, egui::vec2(OPTION_W - 24.0, OPTION_H), &m.name);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &m.name));
            about(ui, m);
            r.clicked()
        })
        .inner
    }));
    let card = shown.response.on_hover_cursor(egui::CursorIcon::PointingHand);
    shown.inner.inner || card.clicked()
}

/// The whole screen.
fn screen(ui: &mut egui::Ui, p: &Page, d: &mut Draft) -> Option<Asked> {
    let mut asked = None;
    let title = match looked(p, d) {
        Some((k, _)) if k.proposal.mockups.len() == 1 && p.stage == Stage::Waiting => {
            crate::tr!("Valider cette maquette ?", "Approve this mockup?")
        }
        _ if p.made.is_some() => crate::tr!("Avant la fusion", "Before the merge"),
        _ => crate::tr!("Choix d'une maquette", "Choice of a mockup"),
    };
    ui.spacing_mut().item_spacing.y = 8.0;
    words(ui, title, typo::title(typo::SCREEN_TITLE), palette::TEXT);
    caption(ui, &format!("{} · {}", p.task, p.project), palette::TEXT_SECOND);
    let open = stage(ui, p, &mut asked);
    ui.add_space(8.0);
    if let Some(m) = &p.made {
        let chosen = p.picked.and_then(|(n, place)| {
            let k = p.kept.iter().find(|k| k.number == n)?;
            (place < k.proposal.mockups.len()).then(|| k.picture(place))
        });
        asked = made_card(ui, m, chosen.as_deref()).or(asked);
        ui.add_space(GAP);
    }
    if p.kept.len() > 1 {
        let mut n = looked(p, d).map_or(0, |(k, _)| k.number);
        let names: Vec<String> = (1..=p.kept.len())
            .map(|i| crate::trf!("Proposition {i}", "Proposal {i}"))
            .collect();
        let items: Vec<(u32, &str)> =
            p.kept.iter().zip(&names).map(|(k, name)| (k.number, name.as_str())).collect();
        if kit::segmented(ui, &mut n, &items).changed() {
            (d.proposal, d.place) = (Some(n), None);
        }
    }
    let Some((k, mut at)) = looked(p, d) else {
        if let Some(sheet) = &p.sheet {
            caption(ui, picture_elsewhere(), palette::TEXT_SECOND);
            ui.add_space(8.0);
            sheet_card(ui, sheet);
        }
        return if open { decide(ui, p, None, d).or(asked) } else { asked };
    };
    let many = k.proposal.mockups.len() > 1;
    let step = if many { arrows(ui.ctx()) } else { 0 };
    if step != 0 {
        at = turned(k, at, step);
        (d.proposal, d.place) = (Some(k.number), Some(at));
    }
    if many {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
            for (i, m) in k.proposal.mockups.iter().enumerate() {
                let shot = shot(ui.ctx(), &k.picture(i), SMALL);
                if ui.push_id(i, |ui| option_card(ui, m, &shot, i == at)).inner {
                    (d.proposal, d.place) = (Some(k.number), Some(i));
                }
            }
        });
        ui.add_space(8.0);
    }
    let m = &k.proposal.mockups[at];
    let large = |ui: &mut egui::Ui, d: &mut Draft, asked: &mut Option<Asked>| {
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if !many {
                about(ui, m);
            }
            let w = ui.available_width();
            let shot = shot(ui.ctx(), &k.picture(at), LARGE);
            let full = crate::tr!("Voir en plein écran", "See in full screen");
            let size = egui::vec2(w, (w * 0.62).clamp(160.0, 640.0));
            let r = picture(ui, &shot, size, &format!("{full} : {}", m.name));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                if kit::button(ui, full, false).clicked() || r.clicked() {
                    d.full = true;
                }
                let view = crate::tr!("Ouvrir l'image", "Open the picture");
                if kit::button(ui, view, false).clicked() {
                    *asked = Some(Asked::View(k.picture(at)));
                }
            });
        });
        ui.add_space(GAP);
        if open && let Some(a) = decide(ui, p, Some((k, at)), d) {
            *asked = Some(a);
        }
    };
    let w = ui.available_width();
    if w < TWO_COLUMNS {
        large(ui, d, &mut asked);
        ui.add_space(GAP);
        sheet_card(ui, &m.sheet);
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.vertical(|ui| {
                ui.set_width(w - GAP - SHEET_W);
                large(ui, d, &mut asked);
            });
            ui.vertical(|ui| {
                ui.set_width(SHEET_W);
                sheet_card(ui, &m.sheet);
            });
        });
    }
    if d.full {
        full_screen(ui.ctx(), k, at, d);
    }
    asked
}

/// The proposals kept for the step, read again every `LOOK_EVERY`.
fn look(ctx: &egui::Context, project: &str, step: &str) -> Arc<Vec<Kept>> {
    let key = egui::Id::unique(("mockups-kept", project, step));
    type Look = (Instant, Arc<Vec<Kept>>);
    ctx.request_repaint_after(LOOK_EVERY);
    let known: Option<Look> = ctx.data(|d| d.get_temp(key));
    if let Some((at, kept)) = known
        && at.elapsed() < LOOK_EVERY
    {
        return kept;
    }
    let kept = Arc::new(mockups::kept(&mockups::dir(project, step)));
    ctx.data_mut(|d| d.insert_temp(key, (Instant::now(), kept.clone())));
    kept
}

/// Lets go of the large pictures of a step, which take a lot of the graphics memory.
fn forget(ctx: &egui::Context, project: &str, step: &str) {
    for k in look(ctx, project, step).iter() {
        for i in 0..k.proposal.mockups.len() {
            let key = shot_key(&k.picture(i), LARGE);
            ctx.data_mut(|d| d.remove::<Shot>(key));
        }
    }
}

fn picture_elsewhere() -> &'static str {
    crate::tr!(
        "L'image est restée sur l'ordinateur où l'IA l'a dessinée.",
        "The picture stayed on the computer where the AI drew it."
    )
}

/// The mockups that task `s` of `project` follows, chosen in its group: the picture of each, its
/// name and « Voir la maquette ». Nothing without any. The Design step whose choice to show.
pub(super) fn followed(
    ui: &mut egui::Ui,
    project: &str,
    pr: &crate::project::Project,
    s: &crate::project::Step,
) -> Option<String> {
    let mut open = None;
    for x in pr.mockups_for(s) {
        let Some(p) = x.picked() else { continue };
        let kept = look(ui.ctx(), project, &x.id);
        ui.push_id(("mockup-followed", &x.id), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let see = crate::tr!("Voir la maquette", "See the mockup");
            let mut clicked = false;
            match mockups::chosen(x, &kept) {
                Some((k, at)) => {
                    let shot = shot(ui.ctx(), &k.picture(at), SMALL);
                    let size = egui::vec2(ui.available_width().min(OPTION_W), OPTION_H);
                    let name = format!("{see} : {}", p.name);
                    clicked = picture(ui, &shot, size, &name).clicked();
                }
                None => caption(ui, picture_elsewhere(), palette::TEXT_FAINT),
            }
            words(ui, &p.name, typo::semibold(13.0), palette::TEXT);
            if !p.detail.is_empty() {
                let said = crate::trf!("Détail à changer : {}", "Detail to change: {}", p.detail);
                caption(ui, &said, palette::TEXT_SECOND);
            }
            if kit::button(ui, see, false).clicked() || clicked {
                open = Some(x.id.clone());
            }
        });
    }
    open
}

/// The mockups of step `s` of `project` where they were asked for (« Demander à l'IA »): where
/// the choice stands, the last ones in small, and the way to compare them. Nothing until the
/// first ones come. True: the screen of the choice is to open.
pub(super) fn received(ui: &mut egui::Ui, project: &str, s: &crate::project::Step) -> bool {
    s.mockups.is_some() && strip(ui, s, &look(ui.ctx(), project, &s.id))
}

fn strip(ui: &mut egui::Ui, s: &crate::project::Step, kept: &[Kept]) -> bool {
    let chosen = mockups::chosen(s, kept);
    let shown = chosen.map(|(k, _)| k).or(kept.last());
    let n = shown.map_or(0, |k| k.proposal.mockups.len());
    let (said, ink) = match s.picked() {
        _ if s.awaiting_choice() && n == 1 => (
            crate::tr!("Une maquette attend ton accord.", "A mockup waits for your approval.").into(),
            palette::BLOCKED,
        ),
        _ if s.awaiting_choice() => (
            crate::tr!("Des maquettes attendent ton choix.", "Mockups wait for your choice.").into(),
            palette::BLOCKED,
        ),
        Some(p) => (
            crate::trf!("Maquette choisie : « {} ».", "Mockup chosen: « {} ».", p.name),
            palette::DONE,
        ),
        None if s.wants_others() => (
            crate::tr!(
                "Tu as demandé d'autres pistes : elles arriveront ici.",
                "You asked for other options: they will come here."
            )
            .into(),
            palette::ACCENT_LIGHT,
        ),
        None => (
            crate::tr!("La suite se fait sans maquette.", "The work goes on without a mockup.")
                .to_string(),
            palette::TEXT_SECOND,
        ),
    };
    caption(ui, &said, ink);
    let mut open = false;
    match shown {
        Some(k) => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                let w = ui.available_width().min(180.0);
                for (i, m) in k.proposal.mockups.iter().enumerate() {
                    let down = egui::Layout::top_down(egui::Align::Min);
                    ui.allocate_ui_with_layout(egui::vec2(w, 134.0), down, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let shot = shot(ui.ctx(), &k.picture(i), SMALL);
                        let name = crate::trf!("Voir « {} » en grand", "See « {} » in large", m.name);
                        open |= picture(ui, &shot, egui::vec2(w, 110.0), &name).clicked();
                        let on = chosen.is_some_and(|(_, at)| at == i);
                        let ink = if on { palette::DONE } else { palette::TEXT_SECOND };
                        let name = RichText::new(&m.name).font(typo::text(typo::CAPTION)).color(ink);
                        ui.add(egui::Label::new(name).truncate());
                    });
                }
            });
        }
        None => caption(ui, picture_elsewhere(), palette::TEXT_FAINT),
    }
    let label = match n {
        0 => crate::tr!("Voir le choix", "See the choice"),
        1 => crate::tr!("Voir la maquette en grand", "See the mockup in large"),
        _ => crate::tr!("Comparer les maquettes en grand", "Compare the mockups in large"),
    };
    kit::button(ui, label, false).clicked() || open
}

/// What the project's decisions keep of the choice.
fn decision(task: &str, p: &Picked) -> String {
    let task = crate::richtext::one_line(task, 120);
    let mut said = crate::trf!(
        "Maquette choisie pour « {task} » : « {} ».",
        "Mockup chosen for « {task} »: « {} ».",
        p.name
    );
    if !p.detail.is_empty() {
        let detail = crate::richtext::one_line(&p.detail, DETAIL_MAX);
        said += &crate::trf!(" Détail à changer : {detail}", " Detail to change: {detail}");
    }
    said
}

impl NotesApp {
    fn mockups_page(&self, ctx: &egui::Context, project: &str, step: &str) -> Option<Page> {
        let page = self.ws.page(project).filter(|p| !p.trashed)?;
        let pr = page.project.as_ref()?;
        let s = pr.steps.iter().find(|s| s.id == step)?;
        let stage = match s.picked() {
            _ if s.awaiting_choice() => Stage::Waiting,
            Some(p) => Stage::Picked(p.name.clone(), pr.can_undo_choice(step)),
            None if s.wants_others() => Stage::Others,
            None if s.mockups.is_some() && s.status == StepStatus::Done => Stage::Without,
            None => Stage::Nothing,
        };
        Some(Page {
            task: s.title.clone(),
            project: page.display_title(),
            stage,
            may: !pr.read_only && pr.may_choose(s, &members_ui::my_id(ctx)),
            rounds: s.mockups.as_ref().map_or(0, |m| m.asked.len()),
            picked: s.picked().map(|p| (p.proposal, p.place)),
            sheet: s.picked().and_then(|p| p.sheet.clone()),
            made: Made::with(project, pr, s),
            kept: look(ctx, project, step),
        })
    }

    /// The choice, under its message in the inbox.
    pub(super) fn mockups_in_inbox(&self, ui: &mut egui::Ui, project: &str, step: &str) -> Option<Asked> {
        let Some(page) = self.mockups_page(ui.ctx(), project, step) else {
            let said = crate::tr!("Cette tâche n'existe plus.", "This task no longer exists.");
            caption(ui, said, palette::TEXT_SECOND);
            return None;
        };
        inbox_card(ui, &page)
    }

    /// Shows the screen of the choice for this step.
    pub(super) fn show_mockups(&mut self, project: &str, step: &str) {
        self.leave_settings();
        if self.mockups.project != project || self.mockups.step != step {
            self.mockups = ChoiceUi {
                project: project.into(),
                step: step.into(),
                draft: Draft::default(),
            };
        }
        self.view = View::Mockups;
    }

    pub(super) fn mockups_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        style::skin(ui);
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let (project, step) = (self.mockups.project.clone(), self.mockups.step.clone());
        let page = self.mockups_page(ui.ctx(), &project, &step);
        let mut draft = std::mem::take(&mut self.mockups.draft);
        let pad = if full.width() < 560.0 { 16 } else { 32 };
        let mut area = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("mockups");
        if std::mem::take(&mut draft.top) {
            area = area.vertical_scroll_offset(0.0);
        }
        let asked = area
            .show(ui, |ui| {
                let frame = egui::Frame::new().inner_margin(egui::Margin::same(pad));
                let show = |ui: &mut egui::Ui| {
                    ui.set_width(ui.available_width().min(MAX_W));
                    match &page {
                        Some(page) => screen(ui, page, &mut draft),
                        None => {
                            let said = crate::tr!("Cette tâche n'existe plus.", "This task no longer exists.");
                            words(ui, said, typo::text(typo::TEXT), palette::TEXT_SECOND);
                            None
                        }
                    }
                };
                frame.show(ui, show).inner
            })
            .inner;
        self.mockups.draft = draft;
        if let Some(asked) = asked {
            self.mockup_asked(ui.ctx(), &project, &step, asked, actions);
        }
    }

    /// Does what a click `asked` for the step `step` of `project`.
    pub(super) fn mockup_asked(
        &mut self,
        ctx: &egui::Context,
        project: &str,
        step: &str,
        asked: Asked,
        actions: &mut Vec<Action>,
    ) {
        match &asked {
            Asked::Open => return self.show_mockups(project, step),
            Asked::View(path) => {
                if let Err(e) = crate::opener::open_path(path) {
                    self.fail(e.to_string());
                }
                return;
            }
            _ => {}
        }
        // Read from the disk now: the proposal shown may have been replaced since.
        let kept = mockups::kept(&mockups::dir(project, step));
        let (me, name) = (members_ui::my_id(ctx), self.my_name());
        let undone = (asked == Asked::Undo).then(|| {
            let pr = self.ws.page(project)?.project.as_ref()?;
            pr.steps.iter().find(|s| s.id == step)?.picked().cloned()
        });
        match settle(&mut self.ws, &self.inbox_removed, (project, step), &me, &asked, &kept, &name) {
            Ok(said) => {
                self.dirty_since.get_or_insert_with(Instant::now);
                self.ack(said);
            }
            Err(why) => return self.fail(why),
        }
        self.mockups.draft = Draft::after(undone.flatten());
        if !matches!(asked, Asked::Others(_)) {
            forget(ctx, project, step);
            return;
        }
        // The Design team starts again at once, or after the session under way.
        let busy = self.my_tasks_now().sessions.iter().any(|x| x.project == project);
        actions.push(if busy {
            Action::QueueChosen(vec![(project.into(), vec![step.into()])])
        } else {
            Action::LaunchStep(project.into(), step.into())
        });
    }
}

/// Makes the choice `asked` in the workspace, for the person `me`, signed `name`. What to say.
fn settle(
    ws: &mut Workspace,
    removed: &std::collections::HashSet<String>,
    (project, step): (&str, &str),
    me: &str,
    asked: &Asked,
    kept: &[Kept],
    name: &str,
) -> Result<String, String> {
    let relays = ws.page(project).map(crate::teams::relays_in).unwrap_or_default();
    let late = || crate::tr!("Ce choix n'est plus possible : la tâche a changé entre-temps.", "This choice is no longer possible: the task changed meanwhile.").to_string();
    let page = ws.page_mut(project).ok_or_else(late)?;
    let pr = page.project.as_mut().ok_or_else(late)?;
    let s = pr.steps.iter().find(|s| s.id == step).ok_or_else(late)?;
    if pr.read_only || !pr.may_choose(s, me) {
        let said = crate::tr!(
            "Le choix revient à la personne responsable de la tâche, ou à un manager.",
            "The choice is up to the person responsible for the task, or to a manager."
        );
        return Err(said.into());
    }
    let task = s.title.clone();
    let now = crate::model::now_ms();
    let (done, note, said) = match asked {
        Asked::Choose { proposal, place, detail } => {
            let k = kept.iter().find(|k| k.number == *proposal);
            let m = k.and_then(|k| k.proposal.mockups.get(*place)).ok_or_else(|| {
                crate::tr!(
                    "L'IA vient de remplacer ces maquettes : regarde les nouvelles avant de choisir.",
                    "The AI just replaced these mockups: look at the new ones before choosing."
                )
            })?;
            let picked = Picked {
                proposal: *proposal,
                place: *place,
                name: m.name.clone(),
                detail: detail.clone(),
                by: name.into(),
                at: now,
                sheet: Some(m.sheet.clone()),
            };
            let note = decision(&task, &picked);
            let said = crate::trf!("Maquette « {} » choisie.", "Mockup « {} » chosen.", m.name);
            (pr.choose_mockup(step, picked), Some(note), said)
        }
        Asked::Undo => {
            let task = crate::richtext::one_line(&task, 120);
            let note = crate::trf!(
                "Choix de maquette annulé pour « {task} » : un autre sera fait.",
                "Choice of a mockup undone for « {task} »: another one will be made."
            );
            let said = crate::tr!("Choix annulé : la tâche l'attend de nouveau.", "Choice undone: the task waits for it again.");
            (pr.undo_choice(step), Some(note), said.to_string())
        }
        Asked::Others(why) => {
            let more = s.mockups.as_ref().is_some_and(|m| m.asked.len() < MAX_ROUNDS);
            let said = crate::tr!("Demande envoyée à l'équipe Design.", "Request sent to the Design team.");
            (more && pr.ask_other_mockups(step, why), None, said.to_string())
        }
        Asked::Without => {
            let task = crate::richtext::one_line(&task, 120);
            let note = crate::trf!(
                "« {task} » : la suite se fait sans maquette choisie.",
                "« {task} »: the work goes on without a mockup chosen."
            );
            let said = crate::tr!("La suite se fera sans maquette.", "The work goes on without a mockup.");
            (pr.go_without_mockup(step), Some(note), said.to_string())
        }
        Asked::Open | Asked::View(_) => return Ok(String::new()),
    };
    if !done {
        return Err(late());
    }
    if let Some(note) = note {
        pr.add_decision(&note, name, "", now);
    }
    page.touch();
    let about = |m: &crate::model::InboxMsg| {
        m.project == project && matches!(&m.asks, Some(crate::start_asks::Ask::Mockups(k)) if k.step == step)
    };
    ws.inbox.iter_mut().filter(|m| about(m)).for_each(|m| m.read = true);
    ws.notify_relays(project, &relays, removed);
    Ok(said)
}

#[cfg(test)]
mod tests;
