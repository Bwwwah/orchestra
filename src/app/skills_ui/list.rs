//! Settings › Skills, the pieces of the page: its two tabs, the filters of the list, a skill on
//! one line, the facts of an open skill and the notice above the list.

use super::*;

/// The two halves of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    /// The skills there are: find one, switch it on or off.
    #[default]
    Yours,
    /// What to add or to tidy up, for one project.
    Ideas,
    /// The lessons that keep coming back in a project's sessions, to make skills of (the new
    /// interface only).
    Lessons,
}

/// Which skills the list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    On,
    Off,
    /// On, and not once in the sessions read.
    Unused,
    /// A newer version is at its origin.
    New,
}

impl Filter {
    pub(super) const EACH: [Filter; 5] = [
        Filter::All,
        Filter::On,
        Filter::Off,
        Filter::Unused,
        Filter::New,
    ];

    fn label(self) -> &'static str {
        match self {
            Filter::All => crate::tr!("Tous", "All"),
            Filter::On => crate::tr!("Activés", "On"),
            Filter::Off => crate::tr!("Éteints", "Off"),
            Filter::Unused => crate::tr!("Pas utilisés", "Not used"),
            Filter::New => crate::tr!("Nouvelle version", "New version"),
        }
    }
}

/// What the filters and the search look at in a skill.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seen<'a> {
    pub on: bool,
    pub new: bool,
    /// Its uses; None: the sessions aren't read.
    pub uses: Option<u32>,
    /// Its name, what it does, its category.
    pub words: [&'a str; 4],
}

impl Seen<'_> {
    pub(super) fn passes(&self, filter: Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::On => self.on,
            Filter::Off => !self.on,
            Filter::Unused => self.on && self.uses == Some(0),
            Filter::New => self.new,
        }
    }

    /// Whether each word of `query` is somewhere in it.
    pub(super) fn says(&self, query: &str) -> bool {
        let text = self.words.join(" ").to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|word| text.contains(word.trim_start_matches('/')))
    }
}

fn focus_ring(ui: &egui::Ui, resp: &egui::Response, rect: egui::Rect) {
    if resp.has_focus() {
        let s = egui::Stroke::new(1.5, crate::app::style::BLUE);
        ui.painter()
            .rect_stroke(rect, 6.0, s, egui::StrokeKind::Inside);
    }
}

/// The page's two tabs, on the line that runs under them.
pub(super) fn tabs(ui: &mut egui::Ui, current: &mut Tab, t: &Tone, l: &Look) {
    let top = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 22.0;
            for (tab, name) in [
                (Tab::Yours, crate::tr!("Vos skills", "Your skills")),
                (Tab::Ideas, crate::tr!("Suggestions", "Suggestions")),
            ] {
                let on = *current == tab;
                let g = ui.painter().layout_no_wrap(
                    name.to_string(),
                    semibold(crate::app::style::BODY),
                    t.text,
                );
                let size = egui::vec2(g.size().x, 34.0);
                let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                let ink = if on || resp.hovered() {
                    t.text
                } else {
                    t.secondary
                };
                let at = egui::pos2(r.left(), r.center().y - g.size().y / 2.0);
                ui.painter().galley_with_override_text_color(at, g, ink);
                if on {
                    let s = egui::Stroke::new(2.0, crate::app::style::BLUE);
                    ui.painter().hline(r.x_range(), r.bottom() - 1.0, s);
                }
                focus_ring(ui, &resp, r.expand2(egui::vec2(6.0, 0.0)));
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, name));
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *current = tab;
                }
            }
        })
        .response
        .rect;
    let s = egui::Stroke::new(1.0, l.border);
    ui.painter()
        .hline(ui.max_rect().x_range(), top.bottom() + 0.5, s);
}

/// The new interface's three tabs, from the kit: « Les tiens » with how many skills there are,
/// « Idées pour un projet », « Leçons à garder » with how many lessons wait for an answer.
pub(super) fn kit_tabs(ui: &mut egui::Ui, current: &mut Tab, yours: usize, lessons: usize) {
    use crate::app::parts::kit;
    let (yours, lessons) = (yours.to_string(), lessons.to_string());
    fn count(n: &str) -> Option<&str> {
        (n != "0").then_some(n)
    }
    let items = [
        kit::Tab {
            value: Tab::Yours,
            label: crate::tr!("Les tiens", "Yours"),
            count: count(&yours),
        },
        kit::Tab {
            value: Tab::Ideas,
            label: crate::tr!("Idées pour un projet", "Ideas for a project"),
            count: None,
        },
        kit::Tab {
            value: Tab::Lessons,
            label: crate::tr!("Leçons à garder", "Lessons to keep"),
            count: count(&lessons),
        },
    ];
    kit::tabs(ui, current, &items);
}

/// The filters with their counts; one that keeps nothing isn't shown, except the current one.
pub(super) fn filters(
    ui: &mut egui::Ui,
    current: &mut Filter,
    count: impl Fn(Filter) -> usize,
    t: &Tone,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for f in Filter::EACH {
            let (n, on) = (count(f), *current == f);
            if n == 0 && !on && f != Filter::All {
                continue;
            }
            let font = FontId::proportional(crate::app::style::SMALL);
            let text = format!("{} {n}", f.label());
            let ink = if on { t.text } else { t.secondary };
            let g = ui.painter().layout_no_wrap(text.clone(), font, ink);
            let size = egui::vec2(g.size().x + 18.0, 26.0);
            let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            if on {
                ui.painter().rect_filled(r, 6.0, t.selected);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, 6.0, t.hover);
            }
            focus_ring(ui, &resp, r);
            ui.painter().galley(r.center() - g.size() / 2.0, g, ink);
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &text)
            });
            let mut resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if f == Filter::Unused {
                let days = crate::sessions::MAX_AGE_DAYS;
                resp = resp.on_hover_text(crate::trf!(
                    "Activés, mais absents de vos sessions de Claude Code et de Codex des {days} derniers jours.",
                    "Switched on, but not in your Claude Code and Codex sessions of the last {days} days."
                ));
            }
            if resp.clicked() {
                *current = f;
            }
        }
    });
}

/// What waits for the person about the whole list, in one sentence, with its button.
pub(super) fn notice(ui: &mut egui::Ui, text: &str, t: &Tone, action: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let label = RichText::new(text)
                .size(crate::app::style::BODY)
                .color(t.text);
            let label = egui::Label::new(label).wrap();
            if ui.available_width() < 460.0 {
                ui.add(label);
                ui.add_space(4.0);
                ui.horizontal(action);
            } else {
                let size = egui::vec2(ui.available_width(), 30.0);
                let right = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(size, right, |ui| {
                    action(ui);
                    let left = egui::Layout::left_to_right(egui::Align::Center);
                    ui.with_layout(left, |ui| ui.add(label));
                });
            }
        });
}

/// Above a group of skills: what they are for, and how many.
pub(super) fn group_heading(ui: &mut egui::Ui, label: &str, n: usize, t: &Tone) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        ui.label(
            RichText::new(label)
                .font(semibold(crate::app::style::SMALL))
                .color(t.secondary),
        );
        ui.label(
            RichText::new(n.to_string())
                .size(crate::app::style::SMALL)
                .color(t.tertiary),
        );
    });
    ui.add_space(2.0);
}

/// The width kept for the names, so that what each skill does lines up down the list.
const NAME_W: f32 = 212.0;
/// Under this width, what the skill does goes under its name.
const ONE_LINE_W: f32 = 560.0;

/// A skill on one line: a chevron, its name, what it does, and at the right `control` (its
/// switch). `meta`, when there is any, goes on a line of its own under them (where it comes
/// from, in the new interface). A click anywhere else opens or closes its details (`open`).
#[allow(clippy::too_many_arguments)]
pub(super) fn skill_row(
    ui: &mut egui::Ui,
    key: &std::path::Path,
    name: &str,
    desc: &str,
    meta: &str,
    open: bool,
    t: &Tone,
    control: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let one_line = ui.available_width() >= ONE_LINE_W;
    let lines = usize::from(!one_line && !desc.is_empty()) + 1 + usize::from(!meta.is_empty());
    let h = match lines {
        1 => 33.0,
        2 => 48.0,
        _ => 64.0,
    };
    let size = egui::vec2(ui.available_width(), h);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    // The whole line opens the details; the switch, added after, takes its own clicks.
    let id = ui.scope_id().with(("skill-line", key));
    let resp = ui.interact(rect, id, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, name));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(rect, 6.0, t.hover);
    }
    focus_ring(ui, &resp, rect);
    let inner = rect.shrink2(egui::vec2(6.0, 0.0));
    let mut c = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    control(&mut c);
    let right = (c.min_rect().left() - 12.0).max(inner.left() + 80.0);
    let chevron = if open {
        icons::Icon::ChevronDown
    } else {
        icons::Icon::ChevronRight
    };
    let left = inner.left() + 22.0;
    let cut = |text: &str, font: FontId, ink: Color32, width: f32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(20.0));
        ui.painter().layout_job(job)
    };
    let (name_w, desc_at) = if one_line {
        (NAME_W - 10.0, left + NAME_W)
    } else {
        (right - left, left)
    };
    let name = cut(name, semibold(crate::app::style::BODY), t.text, name_w);
    let font = FontId::proportional(crate::app::style::SMALL);
    let desc = cut(desc, font, t.secondary, right - desc_at);
    let middle = inner.center().y;
    // From the top: the name, what it does (beside the name on one line), `meta`.
    let ys: &[f32] = match lines {
        1 => &[middle],
        2 => &[middle - 9.0, middle + 10.0],
        _ => &[middle - 17.0, middle + 1.0, middle + 18.0],
    };
    let name_y = ys[0];
    let desc_y = if one_line { ys[0] } else { ys[1] };
    if !meta.is_empty() {
        let font = FontId::proportional(crate::app::style::SMALL);
        let meta = cut(meta, font, t.tertiary, right - left);
        let y = ys[ys.len() - 1];
        ui.painter()
            .galley(egui::pos2(left, y - meta.size().y / 2.0), meta, t.tertiary);
    }
    let p = ui.painter();
    let at = egui::Rect::from_center_size(
        egui::pos2(inner.left() + 8.0, name_y),
        egui::vec2(14.0, 14.0),
    );
    icons::paint(p, at, chevron, t.tertiary);
    p.galley(egui::pos2(left, name_y - name.size().y / 2.0), name, t.text);
    p.galley(
        egui::pos2(desc_at, desc_y - desc.size().y / 2.0),
        desc,
        t.secondary,
    );
    resp
}

/// One fact of an open skill: what it is about at the left, what there is to say at the right
/// (under it when the page is narrow).
pub(super) fn fact(ui: &mut egui::Ui, label: &str, t: &Tone, add: impl FnOnce(&mut egui::Ui)) {
    let label = RichText::new(label)
        .size(crate::app::style::SMALL)
        .color(t.tertiary);
    let say = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 3.0);
        ui.spacing_mut().interact_size.y = 0.0;
        add(ui);
    };
    if ui.available_width() < 420.0 {
        ui.label(label);
        ui.vertical(say);
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let left = ui.cursor().left();
            ui.label(label);
            ui.add_space((left + 128.0 - ui.cursor().left()).max(8.0));
            ui.vertical(say);
        });
    }
    ui.add_space(5.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_filters_and_the_search_keep_the_right_skills() {
        let pdf = Seen {
            on: true,
            new: true,
            uses: Some(0),
            words: ["pdf", "Lit et crée des PDF", "", "Écriture"],
        };
        assert!(Filter::EACH.map(|f| pdf.passes(f)) == [true, true, false, true, true]);
        let off = Seen { on: false, ..pdf };
        assert!(!off.passes(Filter::Unused), "off: nothing to tidy up");
        let unread = Seen { uses: None, ..pdf };
        assert!(!unread.passes(Filter::Unused), "the sessions aren't read");
        assert!(pdf.says("") && pdf.says("CRÉE pdf") && pdf.says("/pdf") && pdf.says("écriture"));
        assert!(!pdf.says("pdf word"));
    }

    struct S {
        draw: bool,
        on: bool,
        opened: usize,
        filter: Filter,
    }

    /// A click on the line opens the skill, one on its switch only switches it; a filter that
    /// keeps nothing isn't offered.
    #[test]
    fn a_line_opens_and_its_switch_switches() {
        for width in [760.0, 380.0] {
            let state = S {
                draw: false,
                on: false,
                opened: 0,
                filter: Filter::All,
            };
            let mut h = Harness::builder().with_size([width, 200.0]).build_ui_state(
                |ui, s: &mut S| {
                    if !s.draw {
                        return;
                    }
                    let dark = ui.visuals().dark_mode;
                    let (t, l) = (tone(dark), crate::app::settings::look(dark));
                    filters(ui, &mut s.filter, |f| usize::from(f != Filter::Off), &t);
                    let key = std::path::Path::new("/s/pdf");
                    let desc = "Lit et crée des PDF";
                    let on = &mut s.on;
                    let r = skill_row(ui, key, "pdf", desc, "", false, &t, |ui| {
                        skill_switch(ui, "pdf", on, true, &l);
                    });
                    s.opened += usize::from(r.clicked());
                },
                state,
            );
            setup_style(&h.ctx);
            setup_fonts(&h.ctx);
            h.run();
            h.state_mut().draw = true;
            h.run();
            h.get_by_label(crate::tr!(
                "Activer « pdf » pour tous les projets",
                "Switch « pdf » on for all projects"
            ))
            .click();
            h.run();
            assert_eq!((h.state().on, h.state().opened), (true, 0), "{width}");
            h.get_by_label("pdf").click();
            h.run();
            assert_eq!((h.state().on, h.state().opened), (true, 1), "{width}");
            let off = format!("{} 0", Filter::Off.label());
            assert!(h.query_by_label(&off).is_none());
            h.get_by_label(&format!("{} 1", Filter::On.label())).click();
            h.run();
            assert_eq!(h.state().filter, Filter::On);
        }
    }

    /// Where a skill comes from takes a line of its own, wide or narrow, and still opens it.
    #[test]
    fn the_source_takes_a_line_under_the_skill() {
        for (width, without, with) in [(760.0, 33.0, 48.0), (380.0, 48.0, 64.0)] {
            let mut h = Harness::builder().with_size([width, 200.0]).build_ui_state(
                |ui, (draw, heights): &mut (bool, Vec<f32>)| {
                    if !*draw {
                        return;
                    }
                    let t = tone(ui.visuals().dark_mode);
                    let key = std::path::Path::new("/s/pdf");
                    let desc = "Lit et crée des PDF";
                    heights.clear();
                    for meta in ["", "Source : acme/skills"] {
                        let r = skill_row(ui, key, "pdf", desc, meta, false, &t, |_| {});
                        heights.push(r.rect.height());
                    }
                },
                (false, Vec::new()),
            );
            setup_style(&h.ctx);
            setup_fonts(&h.ctx);
            h.ctx
                .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
            h.run();
            h.state_mut().0 = true;
            h.run();
            assert_eq!(h.state().1, vec![without, with], "{width}");
            assert!(
                h.query_by_label("Source : acme/skills").is_none(),
                "painted, not a widget"
            );
        }
    }

    /// The new interface's three tabs, with what each counts; a tab with nothing to count has
    /// no counter.
    #[test]
    fn the_three_tabs_switch_the_page() {
        let mut h = Harness::builder().with_size([760.0, 80.0]).build_ui_state(
            |ui, (draw, tab): &mut (bool, Tab)| {
                if *draw {
                    kit_tabs(ui, tab, 12, 0);
                }
            },
            (false, Tab::Yours),
        );
        setup_style(&h.ctx);
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().0 = true;
        h.run();
        assert!(h.query_by_label("Leçons à garder 0").is_none());
        h.get_by_label("Leçons à garder").click();
        h.run();
        assert_eq!(h.state().1, Tab::Lessons);
        h.get_by_label("Idées pour un projet").click();
        h.run();
        assert_eq!(h.state().1, Tab::Ideas);
        h.get_by_label("Les tiens 12").click();
        h.run();
        assert_eq!(h.state().1, Tab::Yours);
    }
}
