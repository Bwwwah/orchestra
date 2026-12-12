//! PROTOTYPE, à jeter : trois pistes pour la page projet, sur la vraie page et les vraies
//! données, en lecture seule (rien n'est enregistré). Question posée : « quelle structure
//! donne du relief à la page projet, avec moins de hauteur et moins de mots ? »
//!
//! `ORCHESTRA_PROTO=grille|colonnes|entete` ouvre une piste ; les flèches gauche et droite
//! ou la barre du bas passent à la suivante ; `ORCHESTRA_PROTO=grille:nu` cache la barre
//! (captures). Sans cette variable, rien ne change dans l'app.

use super::*;
use crate::app::style;
use crate::model::InboxMsg;
use crate::project::{SessionRef, Step, summary_digest};
use icons::Icon;

#[derive(Clone, Copy, PartialEq)]
enum Variant {
    Grid,
    Columns,
    Header,
}

const ALL: [(Variant, &str, &str); 3] = [
    (Variant::Grid, "grille", "A · Grille"),
    (Variant::Columns, "colonnes", "B · Colonnes"),
    (Variant::Header, "entete", "C · En-tête riche"),
];

/// Under this width, every variant is a single column.
const NARROW: f32 = 720.0;
const GAP: f32 = 14.0;

pub(in crate::app) fn on() -> bool {
    std::env::var("ORCHESTRA_PROTO").is_ok_and(|v| !v.trim().is_empty())
}

/// What the variants draw, all read from the page.
struct Data<'a> {
    icon: String,
    title: String,
    pr: &'a Project,
    questions: Vec<&'a InboxMsg>,
    groups: Vec<StepGroup>,
    t: Tone,
}

impl Data<'_> {
    fn done(&self) -> usize {
        self.pr
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Done)
            .count()
    }
    fn sessions(&self) -> Vec<&SessionRef> {
        let mut s: Vec<_> = self.pr.sessions.iter().collect();
        s.sort_by_key(|s| std::cmp::Reverse(s.last_activity));
        s
    }
    /// The surface of a zone: just off the page's own colour, in both themes.
    fn surface(&self, dark: bool) -> Color32 {
        rgb(if dark {
            original::dark::SIDEBAR
        } else {
            original::light::SIDEBAR
        })
    }
}

pub(in crate::app) fn show(ui: &mut egui::Ui, page: &Page, questions: &[InboxMsg]) {
    let Some(pr) = page.project.as_ref() else {
        return;
    };
    let env = std::env::var("ORCHESTRA_PROTO").unwrap_or_default();
    let key = egui::Id::unique("proto-variant");
    let first = ALL
        .iter()
        .position(|v| env.starts_with(v.1))
        .unwrap_or_default();
    let mut at: usize = ui.data(|d| d.get_temp(key)).unwrap_or(first);
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    if !typing {
        ui.input(|i| {
            if i.key_pressed(Key::ArrowRight) {
                at = (at + 1) % ALL.len();
            }
            if i.key_pressed(Key::ArrowLeft) {
                at = (at + ALL.len() - 1) % ALL.len();
            }
        });
    }
    let d = Data {
        icon: page.icon.clone(),
        title: page.display_title(),
        pr,
        questions: questions
            .iter()
            .filter(|m| m.answer.trim().is_empty())
            .collect(),
        groups: step_groups(&pr.steps),
        t: tone(ui.visuals().dark_mode),
    };
    let viewport = ui.available_rect_before_wrap();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt(("proto", at))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
            match ALL[at].0 {
                Variant::Grid => grid(ui, &d),
                Variant::Columns => two_columns(ui, &d, viewport),
                Variant::Header => rich_header(ui, &d),
            }
            if std::env::var_os("ORCHESTRA_PROTO_MEASURE").is_some() {
                eprintln!(
                    "{} : {:.0} points de haut, {:.0} visibles",
                    ALL[at].2,
                    ui.min_rect().height(),
                    viewport.height()
                );
            }
        });
    if !env.ends_with(":nu") {
        switcher(ui, viewport, &mut at);
    }
    ui.data_mut(|d| d.insert_temp(key, at));
}

/// The floating bar of the prototype, obviously not part of the design.
fn switcher(ui: &mut egui::Ui, viewport: egui::Rect, at: &mut usize) {
    egui::Area::new(egui::Id::unique("proto-bar"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(viewport.center_bottom() - egui::vec2(0.0, 14.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(style::PINK)
                .corner_radius(16.0)
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let white = |s: &str| RichText::new(s).size(13.0).color(Color32::WHITE);
                        if ui.add(egui::Button::new(white("←")).frame(false)).clicked() {
                            *at = (*at + ALL.len() - 1) % ALL.len();
                        }
                        ui.label(white(&format!("Prototype {}", ALL[*at].2)));
                        if ui.add(egui::Button::new(white("→")).frame(false)).clicked() {
                            *at = (*at + 1) % ALL.len();
                        }
                    });
                });
        });
}

// ------------------------------------------------------------------ A · Grille

/// Everything is a tile: the progress, what waits, then one tile per theme.
fn grid(ui: &mut egui::Ui, d: &Data) {
    padded(ui, 1080.0, 28.0, |ui| {
        let w = ui.available_width();
        let narrow = w < NARROW;
        ui.add_space(16.0);
        title_row(ui, d, 22.0, narrow, narrow);
        ui.add_space(16.0);
        if narrow {
            questions_zone(ui, d);
            ui.add_space(GAP);
            for g in &d.groups {
                surface(ui, d, 0.0, |ui| theme_tile(ui, d, g));
                ui.add_space(GAP);
            }
            surface(ui, d, 0.0, |ui| state_lines(ui, d, false));
            ui.add_space(GAP);
            surface(ui, d, 0.0, |ui| sessions(ui, d, 3));
        } else {
            let third = (w - 2.0 * GAP) / 3.0;
            let wide = w - third - GAP;
            side_by_side(ui, "g1", &[third, wide], &mut |i, ui, h| match i {
                0 => surface(ui, d, h, |ui| progress_tile(ui, d)),
                _ => questions_zone_h(ui, d, h),
            });
            ui.add_space(GAP);
            // The themes fill three columns, each in the shortest one so far.
            let mut cols: [Vec<&StepGroup>; 3] = Default::default();
            let mut tall = [0.0f32; 3];
            for g in d.groups.iter().filter(|g| !g.open.is_empty()) {
                let c = (0..3)
                    .min_by(|a, b| tall[*a].total_cmp(&tall[*b]))
                    .unwrap_or(0);
                tall[c] += 66.0 + 34.0 * g.open.len() as f32;
                cols[c].push(g);
            }
            side_by_side(ui, "g2", &[third; 3], &mut |i, ui, h| {
                let top = ui.cursor().top();
                let n = cols[i].len();
                let mut natural = 0.0;
                for (k, g) in cols[i].iter().enumerate() {
                    if k > 0 {
                        ui.add_space(GAP);
                        natural += GAP;
                    }
                    let left = if k + 1 == n {
                        h - (ui.cursor().top() - top)
                    } else {
                        0.0
                    };
                    natural += surface(ui, d, left, |ui| theme_tile(ui, d, g));
                }
                natural
            });
            ui.add_space(GAP);
            side_by_side(ui, "g3", &[wide, third], &mut |i, ui, h| match i {
                0 => surface(ui, d, h, |ui| state_lines(ui, d, true)),
                _ => surface(ui, d, h, |ui| sessions(ui, d, 3)),
            });
        }
        ui.add_space(GAP);
        ask_field(ui, d);
        ui.add_space(20.0);
    });
}

fn progress_tile(ui: &mut egui::Ui, d: &Data) {
    ui.horizontal(|ui| {
        ring(ui, d, 92.0);
        ui.add_space(10.0);
        ui.vertical(|ui| {
            for g in d.groups.iter().take(6) {
                let (done, all) = count(g);
                ui.horizontal(|ui| {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(44.0, 16.0), egui::Sense::hover());
                    bar(ui, d, r.shrink2(egui::vec2(0.0, 5.5)), done, all);
                    text(
                        ui,
                        g.theme.as_deref().unwrap_or("Autres"),
                        12.5,
                        d.t.secondary,
                        1,
                    );
                });
            }
        });
    });
}

fn theme_tile(ui: &mut egui::Ui, d: &Data, g: &StepGroup) {
    let (done, all) = count(g);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(g.theme.as_deref().unwrap_or("Autres"))
                .font(semibold(15.0))
                .color(d.t.text),
        );
        right(ui, |ui| {
            ui.label(
                RichText::new(format!("{done}/{all}"))
                    .size(12.5)
                    .color(d.t.secondary),
            );
        });
    });
    ui.add_space(6.0);
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
    bar(ui, d, r, done, all);
    ui.add_space(8.0);
    for &i in &g.open {
        task(ui, d, &d.pr.steps[i], None, 2);
    }
}

// ---------------------------------------------------------------- B · Colonnes

/// The work on the left, flat; where the project stands in a panel on the right, as tall
/// as the window.
fn two_columns(ui: &mut egui::Ui, d: &Data, viewport: egui::Rect) {
    let w = ui.available_width();
    if w < NARROW {
        padded(ui, 900.0, 20.0, |ui| {
            ui.add_space(14.0);
            title_row(ui, d, 22.0, true, true);
            ui.add_space(14.0);
            questions_zone(ui, d);
            ui.add_space(20.0);
            tasks_flat(ui, d);
            ui.add_space(20.0);
            surface(ui, d, 0.0, |ui| {
                state_lines(ui, d, false);
                ui.add_space(18.0);
                sessions(ui, d, 3);
            });
            ui.add_space(GAP);
            ask_field(ui, d);
            ui.add_space(20.0);
        });
        return;
    }
    let side = (w * 0.33).clamp(290.0, 360.0);
    let top = ui.cursor().min;
    // The panel's colour runs to the bottom of the page, whatever its content.
    let back = ui.painter().add(egui::Shape::Noop);
    let r = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.vertical(|ui| {
            ui.set_width(w - side);
            padded(ui, 820.0, 28.0, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(20.0);
                title_row(ui, d, 24.0, false, false);
                ui.add_space(18.0);
                questions_zone(ui, d);
                ui.add_space(24.0);
                tasks_flat(ui, d);
                ui.add_space(20.0);
            });
        });
        ui.vertical(|ui| {
            ui.set_width(side);
            padded(ui, side, 22.0, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    ring(ui, d, 64.0);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.add_space(4.0);
                        status(ui, d);
                        ui.add_space(6.0);
                        launch(ui);
                    });
                });
                ui.add_space(22.0);
                state_lines(ui, d, false);
                ui.add_space(22.0);
                sessions(ui, d, 3);
                ui.add_space(22.0);
                ask_field(ui, d);
                ui.add_space(20.0);
            });
        });
    });
    let bottom = r.response.rect.bottom().max(viewport.bottom());
    let panel = egui::Rect::from_min_max(
        egui::pos2(top.x + w - side, top.y),
        egui::pos2(top.x + w + 20.0, bottom),
    );
    ui.painter().set(
        back,
        egui::Shape::rect_filled(panel, 0.0, d.surface(ui.visuals().dark_mode)),
    );
    ui.painter().vline(
        panel.left(),
        panel.y_range(),
        egui::Stroke::new(1.0, d.t.border),
    );
}

/// The tasks under a title; a theme with a single open task goes at the end of its row.
fn tasks_flat(ui: &mut egui::Ui, d: &Data) {
    tasks_title(ui, d);
    let (many, single): (Vec<_>, Vec<_>) = d
        .groups
        .iter()
        .filter(|g| !g.open.is_empty())
        .partition(|g| g.open.len() > 1);
    for g in many {
        ui.add_space(8.0);
        ui.label(
            RichText::new(g.theme.as_deref().unwrap_or("Autres"))
                .size(12.5)
                .color(d.t.secondary),
        );
        ui.add_space(2.0);
        for &i in &g.open {
            task(ui, d, &d.pr.steps[i], None, 2);
        }
    }
    if !single.is_empty() {
        ui.add_space(8.0);
        rule(ui, d);
        ui.add_space(6.0);
    }
    for g in single {
        task(ui, d, &d.pr.steps[g.open[0]], g.theme.as_deref(), 2);
    }
}

// ------------------------------------------------------------ C · En-tête riche

/// A full-width head tells the project at a glance: one bar per task, the score of the
/// project, and the task being played. The rest reads under it, on the whole width.
fn rich_header(ui: &mut egui::Ui, d: &Data) {
    let full = ui.available_width();
    let top = ui.cursor().min;
    let back = ui.painter().add(egui::Shape::Noop);
    let head = ui
        .scope(|ui| {
            padded(ui, 1080.0, 28.0, |ui| {
                let narrow = ui.available_width() < NARROW;
                ui.add_space(14.0);
                title_row(ui, d, 28.0, narrow, false);
                ui.add_space(14.0);
                score(ui, d);
                ui.add_space(12.0);
                now_line(ui, d, narrow);
                ui.add_space(14.0);
            });
        })
        .response
        .rect;
    let band = egui::Rect::from_min_max(top, egui::pos2(top.x + full + 20.0, head.bottom()));
    ui.painter().set(
        back,
        egui::Shape::rect_filled(band, 0.0, d.surface(ui.visuals().dark_mode)),
    );
    ui.painter().hline(
        band.x_range(),
        band.bottom(),
        egui::Stroke::new(1.0, d.t.border),
    );
    padded(ui, 1080.0, 28.0, |ui| {
        let w = ui.available_width();
        let narrow = w < NARROW;
        ui.add_space(14.0);
        questions_zone(ui, d);
        ui.add_space(14.0);
        tasks_title(ui, d);
        for (n, g) in d.groups.iter().filter(|g| !g.open.is_empty()).enumerate() {
            if n > 0 {
                ui.add_space(3.0);
                rule(ui, d);
                ui.add_space(3.0);
            }
            let theme = g.theme.as_deref().unwrap_or("Autres");
            if narrow {
                text(ui, theme, 12.5, d.t.secondary, 1);
                for &i in &g.open {
                    task(ui, d, &d.pr.steps[i], None, 2);
                }
                continue;
            }
            // The theme in the margin, its tasks beside it: no line of its own.
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(96.0);
                    ui.add_space(6.0);
                    text(ui, theme, 13.0, d.t.secondary, 1);
                });
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    for &i in &g.open {
                        task(ui, d, &d.pr.steps[i], None, 1);
                    }
                });
            });
        }
        ui.add_space(14.0);
        if narrow {
            state_lines(ui, d, false);
            ui.add_space(20.0);
            sessions(ui, d, 2);
        } else {
            let half = (w - 2.0 * GAP) / 5.0;
            side_by_side(
                ui,
                "c1",
                &[half * 3.0, half * 2.0 + GAP],
                &mut |i, ui, h| match i {
                    0 => surface(ui, d, h, |ui| state_lines(ui, d, true)),
                    _ => surface(ui, d, h, |ui| sessions(ui, d, 2)),
                },
            );
        }
        // No quick question here: « Conversation », in the page's bar, already asks the AI.
        ui.add_space(20.0);
    });
}

/// The project as a score: one bar per task, by theme. Full and green: done; half and
/// blue: in progress; a low outline: to do. The height says it too, not the colour alone.
fn score(ui: &mut egui::Ui, d: &Data) {
    let t = &d.t;
    let n = d.pr.steps.len().max(1) as f32;
    let groups = d.groups.len() as f32;
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 62.0), egui::Sense::hover());
    let between = 18.0;
    let one = (w - between * (groups - 1.0)) / n;
    let base = r.top() + 36.0;
    let mut x = r.left();
    for g in &d.groups {
        let (done, all) = count(g);
        let start = x;
        for &i in g.done.iter().chain(&g.open) {
            let (h, color, full) = match d.pr.steps[i].status {
                StepStatus::Done => (34.0, GREEN, true),
                StepStatus::Doing => (22.0, BLUE, true),
                _ => (10.0, t.tertiary, false),
            };
            let b =
                egui::Rect::from_min_max(egui::pos2(x, base - h), egui::pos2(x + one - 4.0, base));
            if full {
                ui.painter().rect_filled(b, 4.0, color);
            } else {
                ui.painter().rect_filled(b, 4.0, t.fill);
                ui.painter().rect_stroke(
                    b,
                    4.0,
                    egui::Stroke::new(1.0, color.gamma_multiply(0.7)),
                    egui::StrokeKind::Inside,
                );
            }
            x += one;
        }
        let label = format!("{}  {done}/{all}", g.theme.as_deref().unwrap_or("Autres"));
        let room = x - start + between - 8.0;
        let mut job = job(&label, FontId::proportional(12.5), t.secondary);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(20.0));
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        // A name that doesn't fit isn't cut: the list below says it whole.
        if !galley.elided {
            ui.painter()
                .galley(egui::pos2(start, base + 8.0), galley, t.secondary);
        }
        x += between;
    }
}

/// The task in progress and the AI that last worked on it.
fn now_line(ui: &mut egui::Ui, d: &Data, narrow: bool) {
    let doing = d.pr.steps.iter().find(|s| s.status == StepStatus::Doing);
    let last = d.sessions().first().copied();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{}/{}", d.done(), d.pr.steps.len()))
                .font(semibold(22.0))
                .color(d.t.text),
        );
        ui.add_space(10.0);
        right(ui, |ui| {
            if let Some(s) = last {
                age(ui, d, s.last_activity);
                if !narrow {
                    tag(ui, d, &tool_label(&s.tool));
                }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(s) = doing {
                    step_icon(ui, &s.id, s.status, &d.t);
                    text(ui, &title_of(s), 14.0, d.t.text, 1);
                }
            });
        });
    });
}

// ------------------------------------------------- pieces shared by the variants

/// A centred column at most `max` wide, at least `margin` from the edges.
fn padded(ui: &mut egui::Ui, max: f32, margin: f32, add: impl FnOnce(&mut egui::Ui)) {
    let avail = ui.available_width();
    let w = (avail - 2.0 * margin).min(max);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space((avail - w) / 2.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.set_width(w);
            add(ui);
        });
    });
}

/// Zones side by side whose bottoms line up: `draw(index, ui, height)` returns its natural
/// height, and gets the tallest of the previous frame.
fn side_by_side(
    ui: &mut egui::Ui,
    key: &str,
    widths: &[f32],
    draw: &mut dyn FnMut(usize, &mut egui::Ui, f32) -> f32,
) {
    let id = egui::Id::unique(("proto-row", key));
    let before: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let mut tallest = 0.0f32;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (i, w) in widths.iter().enumerate() {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.set_width(*w);
                tallest = tallest.max(draw(i, ui, before));
            });
        }
    });
    if (tallest - before).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, tallest));
        ui.ctx().request_repaint();
    }
}

/// A zone on its own surface, at least `min_h` tall. Returns its natural height.
fn surface(ui: &mut egui::Ui, d: &Data, min_h: f32, add: impl FnOnce(&mut egui::Ui)) -> f32 {
    let fill = d.surface(ui.visuals().dark_mode);
    framed(ui, fill, d.t.border, min_h, add)
}

fn framed(
    ui: &mut egui::Ui,
    fill: Color32,
    line: Color32,
    min_h: f32,
    add: impl FnOnce(&mut egui::Ui),
) -> f32 {
    let mut natural = 0.0;
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, line))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
            natural = ui.min_rect().height() + 30.0;
            if min_h > natural {
                ui.add_space(min_h - natural);
            }
        });
    natural
}

fn questions_zone(ui: &mut egui::Ui, d: &Data) {
    questions_zone_h(ui, d, 0.0);
}

/// What waits for the person: one line per question, one open at a time.
fn questions_zone_h(ui: &mut egui::Ui, d: &Data, min_h: f32) -> f32 {
    if d.questions.is_empty() {
        return 0.0;
    }
    let t = &d.t;
    let key = egui::Id::unique("proto-question");
    let mut open: usize = ui.data(|d| d.get_temp(key)).unwrap_or(0);
    let h = framed(
        ui,
        ORANGE.gamma_multiply(0.07),
        ORANGE.gamma_multiply(0.35),
        min_h,
        |ui| {
            let n = d.questions.len();
            ui.label(
                RichText::new(format!("{n} question{}", if n > 1 { "s" } else { "" }))
                    .font(semibold(style::HEADING))
                    .color(t.text),
            );
            for (i, q) in d.questions.iter().enumerate() {
                ui.add_space(8.0);
                let on = i == open;
                let r = ui
                    .horizontal(|ui| {
                        right(ui, |ui| {
                            age(ui, d, q.at);
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                let color = if on { t.text } else { t.secondary };
                                text(ui, &q.text, 14.0, color, if on { 3 } else { 1 })
                            })
                            .inner
                        })
                    })
                    .inner;
                if r.interact(egui::Sense::click()).clicked() {
                    open = i;
                }
                if on {
                    ui.add_space(8.0);
                    field(ui, d, ("proto-answer", i), "Répondre…");
                }
            }
        },
    );
    ui.data_mut(|d| d.insert_temp(key, open));
    h
}

/// A one-line field with its send arrow inside.
fn field(ui: &mut egui::Ui, d: &Data, key: (&str, usize), hint: &str) {
    let t = &d.t;
    let id = egui::Id::unique(key);
    let mut s: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
    let page = ui.visuals().panel_fill;
    ui.painter().rect(
        r,
        8.0,
        page,
        egui::Stroke::new(1.0, t.border),
        egui::StrokeKind::Inside,
    );
    let inner =
        egui::Rect::from_min_max(r.min + egui::vec2(12.0, 7.0), r.max - egui::vec2(40.0, 5.0));
    ui.put(
        inner,
        egui::TextEdit::singleline(&mut s)
            .id(id.with("edit"))
            .frame(egui::Frame::NONE)
            .font(FontId::proportional(14.0))
            .hint_text(RichText::new(hint).color(t.secondary))
            .desired_width(inner.width()),
    );
    // The arrow turns blue once there is something to send.
    let b = egui::Rect::from_center_size(
        egui::pos2(r.right() - 18.0, r.center().y),
        egui::vec2(24.0, 24.0),
    );
    let ready = !s.trim().is_empty();
    ui.painter()
        .rect_filled(b, 6.0, if ready { BLUE } else { t.fill });
    let c = b.center();
    let ink = egui::Stroke::new(1.6, if ready { Color32::WHITE } else { t.secondary });
    for (a, z) in [
        ((0.0, 5.0), (0.0, -5.0)),
        ((0.0, -5.0), (-4.0, -1.0)),
        ((0.0, -5.0), (4.0, -1.0)),
    ] {
        ui.painter()
            .line_segment([c + egui::vec2(a.0, a.1), c + egui::vec2(z.0, z.1)], ink);
    }
    ui.data_mut(|d| d.insert_temp(id, s));
}

fn ask_field(ui: &mut egui::Ui, d: &Data) {
    field(ui, d, ("proto-ask", 0), "Demander à l'IA…");
}

/// Icon, name, status, then (right) the progress if asked and the project's main action.
fn title_row(ui: &mut egui::Ui, d: &Data, size: f32, narrow: bool, progress: bool) {
    ui.horizontal(|ui| {
        ui.set_height(size * 1.4);
        ui.label(RichText::new(&d.icon).size(size));
        right(ui, |ui| {
            icons::button(
                ui,
                Icon::More,
                28.0,
                d.t.text,
                d.t.hover,
                "Actions du projet",
            );
            // In « Colonnes », the panel holds the action and the status.
            let panel = size == 24.0;
            if narrow {
                // No room for the words: the icon alone, named on hover.
                let (r, resp) =
                    ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
                ui.painter().rect_filled(r, 8.0, BLUE);
                icons::paint(ui.painter(), r.shrink(6.0), Icon::Sparkle, Color32::WHITE);
                resp.on_hover_text("Brancher une IA");
            } else if !panel {
                launch(ui);
            }
            if progress {
                ring(ui, d, 30.0);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let mut j = job(&d.title, bold(size), d.t.text);
                j.wrap = egui::text::TextWrapping::truncate_at_width(
                    ui.available_width() - if narrow || panel { 0.0 } else { 100.0 },
                );
                cut_label(ui, j);
                if !narrow && !panel {
                    ui.add_space(4.0);
                    status(ui, d);
                }
            });
        });
    });
}

fn status(ui: &mut egui::Ui, d: &Data) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 18.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(r.center(), 4.0, status_color(d.pr.status, &d.t));
        ui.label(
            RichText::new(d.pr.status.label())
                .size(13.0)
                .color(d.t.secondary),
        );
    });
}

fn launch(ui: &mut egui::Ui) {
    style::primary(ui, "Brancher une IA");
}

fn tasks_title(ui: &mut egui::Ui, d: &Data) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Tâches")
                .font(semibold(style::HEADING))
                .color(d.t.text),
        );
        right(ui, |ui| {
            icons::button(ui, Icon::Plus, 26.0, d.t.text, d.t.hover, "Nouvelle tâche");
            icons::button(ui, Icon::Sliders, 26.0, d.t.secondary, d.t.hover, "Filtrer");
        });
    });
}

/// A task: its round, its title, then what is out of the ordinary (urgent, due, theme).
fn task(ui: &mut egui::Ui, d: &Data, s: &Step, theme: Option<&str>, rows: usize) {
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        step_icon(ui, &s.id, s.status, &d.t);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if let Some(th) = theme {
                text(ui, th, 12.5, d.t.secondary, 1);
            }
            if let Some((m, day)) = s.due.get(5..).and_then(|x| x.split_once('-')) {
                text(ui, &format!("{day}/{m}"), 12.5, d.t.secondary, 1);
            }
            if s.priority == crate::project::StepPriority::High {
                text(ui, "↑", 14.0, ORANGE, 1);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                text(ui, &title_of(s), 14.0, d.t.text, rows);
            });
        });
    });
    ui.add_space(4.0);
}

/// The state of play: one line per heading, and how many more it holds. `wide`: the
/// heading beside its text instead of above.
fn state_lines(ui: &mut egui::Ui, d: &Data, wide: bool) {
    let Some(digest) = summary_digest(&d.pr.summary) else {
        return;
    };
    zone_title(ui, d, "État des lieux", Some(d.pr.summary_updated));
    let names = [("Fait", GREEN), ("En cours", BLUE), ("Bloquant", ORANGE)];
    for ((name, color), line) in names.iter().zip(&digest.lines) {
        let Some((first, more)) = line else { continue };
        ui.add_space(if wide { 8.0 } else { 10.0 });
        let label = |ui: &mut egui::Ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 18.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 3.0, *color);
            text(ui, name, 12.5, d.t.secondary, 1);
            if *more > 0 && !wide {
                right(ui, |ui| {
                    text(ui, &format!("+{more}"), 12.5, d.t.secondary, 1)
                });
            }
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.allocate_ui(egui::vec2(82.0, 18.0), |ui| {
                    ui.set_width(82.0);
                    ui.horizontal(label);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    text(ui, &format!("+{more}"), 12.5, d.t.secondary, 1);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        text(ui, first, 14.0, d.t.text, 2);
                    });
                });
            });
        } else {
            ui.horizontal(label);
            ui.add_space(2.0);
            text(ui, first, 14.0, d.t.text, 2);
        }
    }
    if !d.pr.decisions.is_empty() {
        ui.add_space(10.0);
        let n = d.pr.decisions.len();
        text(ui, &format!("{n} décisions"), 12.5, d.t.secondary, 1);
    }
}

fn sessions(ui: &mut egui::Ui, d: &Data, n: usize) {
    zone_title(ui, d, "Sessions", None);
    for s in d.sessions().into_iter().take(n) {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            tag(ui, d, &tool_label(&s.tool));
            right(ui, |ui| age(ui, d, s.last_activity));
        });
        ui.add_space(3.0);
        text(ui, &s.title, 14.0, d.t.text, 1);
    }
}

fn zone_title(ui: &mut egui::Ui, d: &Data, title: &str, at: Option<u64>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(semibold(13.5)).color(d.t.text));
        if let Some(at) = at {
            right(ui, |ui| age(ui, d, at));
        }
    });
}

/// The progress as a ring, with « 3/11 » inside when there is room.
fn ring(ui: &mut egui::Ui, d: &Data, size: f32) {
    let (done, all) = (d.done(), d.pr.steps.len().max(1));
    let (r, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let width = (size * 0.09).clamp(3.0, 8.0);
    let radius = size / 2.0 - width / 2.0;
    let c = r.center();
    let p = ui.painter();
    p.circle_stroke(c, radius, egui::Stroke::new(width, d.t.fill));
    let arc = |from: f32, to: f32| -> Vec<egui::Pos2> {
        let n = 48;
        (0..=n)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / n as f32) * std::f32::consts::TAU
                    - std::f32::consts::FRAC_PI_2;
                c + egui::vec2(a.cos(), a.sin()) * radius
            })
            .collect()
    };
    let part = done as f32 / all as f32;
    if done > 0 {
        p.add(egui::Shape::line(
            arc(0.0, part),
            egui::Stroke::new(width, GREEN),
        ));
    }
    let doing =
        d.pr.steps
            .iter()
            .filter(|s| s.status == StepStatus::Doing)
            .count();
    if doing > 0 {
        let end = part + doing as f32 / all as f32;
        p.add(egui::Shape::line(
            arc(part + 0.012, end),
            egui::Stroke::new(width, BLUE),
        ));
    }
    let said = format!("{done} tâches faites sur {all}");
    if size >= 50.0 {
        p.text(
            c,
            egui::Align2::CENTER_CENTER,
            format!("{done}/{all}"),
            semibold(size * 0.25),
            d.t.text,
        );
    }
    resp.on_hover_text(said);
}

fn bar(ui: &egui::Ui, d: &Data, r: egui::Rect, done: usize, all: usize) {
    ui.painter().rect_filled(r, r.height() / 2.0, d.t.fill);
    if done > 0 {
        let w = r.width() * done as f32 / all.max(1) as f32;
        let f = egui::Rect::from_min_size(r.min, egui::vec2(w, r.height()));
        ui.painter().rect_filled(f, r.height() / 2.0, GREEN);
    }
}

fn tag(ui: &mut egui::Ui, d: &Data, label: &str) {
    let color = if label.starts_with("Claude") {
        style::CORAL
    } else {
        d.t.secondary
    };
    chip(ui, label, color, egui::Sense::hover());
}

fn rule(ui: &mut egui::Ui, d: &Data) {
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(
        r.x_range(),
        r.center().y,
        egui::Stroke::new(1.0, d.t.border.gamma_multiply(0.7)),
    );
}

/// « 18 h »: how old, the « il y a » left to the tooltip.
fn age(ui: &mut egui::Ui, d: &Data, at: u64) {
    let long = relative_time(at);
    let short = long.trim_start_matches("il y a ").to_string();
    text(ui, &short, 12.5, d.t.secondary, 1).on_hover_text(long);
}

fn count(g: &StepGroup) -> (usize, usize) {
    (g.done.len(), g.done.len() + g.open.len())
}

/// A step's title without its theme, with a capital.
fn title_of(s: &Step) -> String {
    let mut c = split_theme(&s.title).1.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn job(s: &str, font: FontId, color: Color32) -> egui::text::LayoutJob {
    egui::text::LayoutJob::single_section(s.to_string(), egui::TextFormat::simple(font, color))
}

/// Text on at most `rows` lines in the width left, cut with « … ».
fn text(ui: &mut egui::Ui, s: &str, size: f32, color: Color32, rows: usize) -> egui::Response {
    // French « ? » and « : » never start a line.
    let s = s.replace(" ?", "\u{a0}?").replace(" :", "\u{a0}:");
    let mut j = job(&s, FontId::proportional(size), color);
    j.wrap = egui::text::TextWrapping {
        max_width: ui.available_width().max(20.0),
        max_rows: rows,
        break_anywhere: false,
        ..Default::default()
    };
    cut_label(ui, j)
}

fn right<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add)
        .inner
}
