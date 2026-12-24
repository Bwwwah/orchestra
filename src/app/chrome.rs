//! The window's frame beside the navigation: the strip over the screen (« Retour »,
//! « Suivant », and room to move the window) and the page bar ("Partagée", "Inviter", link, star, •••). The window buttons are in the bar of spaces.

use super::icons::{self, Icon};
use super::page_menu::PageFacts;
use super::*;

/// Orchestra's own violet, taken from the app icon.
pub fn violet(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(167, 139, 250)
    } else {
        Color32::from_rgb(109, 74, 222)
    }
}

/// The colours of the cards in the navigation column: the theme's, tinted violet.
pub fn side_tone(dark: bool) -> Tone {
    let mut t = tone(dark);
    let v = violet(dark);
    let tint = |a: u8| Color32::from_rgba_unmultiplied(v.r(), v.g(), v.b(), a);
    t.hover = tint(if dark { 22 } else { 16 });
    t.selected = tint(if dark { 40 } else { 30 });
    t.fill = tint(if dark { 34 } else { 24 });
    t.border = tint(if dark { 48 } else { 40 });
    t
}

/// Empty parts of the title area move the window (its title bar is hidden on macOS).
pub fn window_drag_area(ui: &mut egui::Ui, rect: egui::Rect, id: egui::Id) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let r = ui.interact(rect, id, egui::Sense::click_and_drag());
    if r.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if r.double_clicked() {
        let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
    }
}

/// Height of the strip a test version shows above its screens.
pub const TEST_BANNER_HEIGHT: f32 = 30.0;

/// A test version started by « ▶ TEST » (`test_copy::current`): an orange strip above the
/// screens, always there, says the window works on a copy and which branch it runs. Its empty
/// parts move the window like the strip below it.
pub fn test_banner(ui: &mut egui::Ui, m: &crate::test_copy::Marker) {
    let t = tone(ui.visuals().dark_mode);
    let orange = super::style::ORANGE;
    let full = ui.max_rect();
    ui.painter()
        .rect_filled(full, 0.0, orange.gamma_multiply(0.16));
    ui.painter().hline(
        full.x_range(),
        full.bottom() - 0.5,
        egui::Stroke::new(1.0, orange.gamma_multiply(0.6)),
    );
    window_drag_area(ui, full, egui::Id::unique("test-banner-drag"));
    let folder = crate::store::data_dir();
    let mut tip = crate::trf!(
        "Cette fenêtre est une version de test lancée par « ▶ TEST ». Elle travaille sur une copie de « Mon espace », refaite à chaque lancement dans {} : ce que vous y faites ne touche pas vos vraies pages et disparaît au prochain test. Aucune IA n'y est branchée.",
        "This window is a test version started by « ▶ TEST ». It works on a copy of « Mon espace », made afresh at each launch in {}: what you do here doesn't touch your real pages and is gone at the next test. No AI is plugged into it.",
        folder.display()
    );
    if !m.source.is_empty() {
        tip.push_str(&crate::trf!(
            "\n\nVos vraies données : {}",
            "\n\nYour real data: {}",
            m.source
        ));
    }
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(12.0);
        let mut title = crate::tr!("Version de test", "Test version").to_string();
        if !m.branch.is_empty() {
            title.push_str(&crate::trf!(" · branche {}", " · branch {}", m.branch));
        }
        ui.add(
            egui::Label::new(RichText::new(title).font(semibold(12.5)).color(orange))
                .sense(egui::Sense::hover()),
        )
        .on_hover_text(&tip);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Copie de « Mon espace » : vos vraies pages ne changent pas",
                    "Copy of « Mon espace »: your real pages don't change"
                ))
                .size(12.5)
                .color(t.secondary),
            )
            .truncate()
            .sense(egui::Sense::hover()),
        )
        .on_hover_text(&tip);
    });
}

/// Under this width, the page bar's buttons are icons alone.
const BAR_NARROW: f32 = 560.0;

/// The widths of the names in the page bar, whose natural ones are `natural`, in `room`: the
/// open page's, the last one, is cut after those that lead to it.
fn crumb_widths(natural: &[f32], room: f32) -> Vec<f32> {
    let total: f32 = natural.iter().sum();
    let Some((last, parents)) = natural.split_last() else {
        return vec![];
    };
    if total <= room {
        return natural.to_vec();
    }
    // Half the room at most for the parents, shared equally, never less than their icon.
    let spare = (room - last).max(room / 2.0);
    let each = (spare / parents.len().max(1) as f32).max(24.0);
    let mut out: Vec<f32> = parents.iter().map(|w| w.min(each)).collect();
    let used: f32 = out.iter().sum();
    out.push(last.min((room - used).max(48.0)));
    out
}

/// A button of the page bar made of an icon and a word (« Inviter »). `narrow`: the icon
/// alone, the word left to screen readers.
fn bar_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    narrow: bool,
    t: &Tone,
) -> egui::Response {
    let color = t.text;
    let shown = if narrow { "" } else { label };
    let g = ui
        .painter()
        .layout_no_wrap(shown.into(), FontId::proportional(14.0), color);
    let w = if narrow { 28.0 } else { g.size().x + 36.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, t.hover);
    }
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(14.0, 0.0),
            egui::vec2(14.0, 14.0),
        ),
        icon,
        color,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 26.0, rect.center().y - g.size().y / 2.0),
        g,
        color,
    );
    // For a screen reader and the tests: a painted button says nothing by itself.
    let name = label.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, &name));
    resp
}

/// The side panel, `open` on `tab`, shows the team discussion (not the AI conversation).
fn discussion_shown(open: bool, tab: u8) -> bool {
    open && tab == 0
}

/// The side panel (open, tab) after a click on the « people » icon: the discussion closes if
/// it was shown, else it opens, in place of the AI conversation if the panel had it.
fn toggle_discussion(open: bool, tab: u8) -> (bool, u8) {
    (!discussion_shown(open, tab), 0)
}

/// What was clicked in the strip over the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum StripPick {
    ShowColumn,
    Go { back: bool },
}

/// The strip's content: `hidden`, the navigation column is, so its button comes first;
/// `can_back` and `can_fwd`, whether the arrows lead somewhere.
fn strip(ui: &mut egui::Ui, hidden: bool, can_back: bool, can_fwd: bool) -> Option<StripPick> {
    let t = tone(ui.visuals().dark_mode);
    let full = ui.max_rect();
    let mut pick = None;
    let end_x = ui
        .horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut button = |ui: &mut egui::Ui, icon, on: bool, name: &str, what| {
                let color = if on { t.secondary } else { t.border };
                let hover = if on { t.hover } else { Color32::TRANSPARENT };
                let r = icons::button(ui, icon, 26.0, color, hover, name);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, on, name));
                if on && r.clicked() {
                    pick = Some(what);
                }
            };
            ui.add_space(6.0);
            if hidden {
                let name = crate::tr!(
                    "Afficher la barre latérale (Cmd/Ctrl+\\)",
                    "Show the sidebar (Cmd/Ctrl+\\)"
                );
                button(ui, Icon::Sidebar, true, name, StripPick::ShowColumn);
            }
            let name = crate::tr!("Retour (Cmd/Ctrl+[)", "Back (Cmd/Ctrl+[)");
            let back = StripPick::Go { back: true };
            button(ui, Icon::ChevronLeft, can_back, name, back);
            let name = crate::tr!("Suivant (Cmd/Ctrl+])", "Forward (Cmd/Ctrl+])");
            let fwd = StripPick::Go { back: false };
            button(ui, Icon::ChevronRight, can_fwd, name, fwd);
            ui.cursor().left()
        })
        .inner;
    let drag = egui::Rect::from_min_max(egui::pos2(end_x + 4.0, full.top()), full.max);
    window_drag_area(ui, drag, ui.scope_id().with("strip-drag"));
    pick
}

pub(super) fn relative_time(ms: u64) -> String {
    let now = now_ms();
    let d = now.saturating_sub(ms) / 1000;
    match d {
        0..=59 => crate::tr!("à l'instant", "just now").into(),
        60..=3599 => crate::trf!("il y a {} min", "{} min ago", d / 60),
        3600..=86_399 => crate::trf!("il y a {} h", "{} h ago", d / 3600),
        _ => crate::trf!("il y a {} j", "{} d ago", d / 86_400),
    }
}

impl NotesApp {
    /// The strip over the screen: the hidden column's button, « Retour », « Suivant », and the
    /// rest moves the window.
    pub(super) fn top_strip(&mut self, ui: &mut egui::Ui) {
        let hidden = self.ws.settings.sidebar_hidden;
        match strip(ui, hidden, self.can_go(true), self.can_go(false)) {
            Some(StripPick::ShowColumn) => self.ws.settings.sidebar_hidden = false,
            Some(StripPick::Go { back }) => self.go(back),
            None => {}
        }
    }

    /// Bar above the page: breadcrumb, "Privée" / "Partagée", then "Inviter", link, star, •••.
    pub(super) fn page_top_bar(
        &mut self,
        ui: &mut egui::Ui,
        cur: &str,
        path: &[String],
        move_choices: &[(String, String)],
        actions: &mut Vec<Action>,
    ) {
        let t = tone(ui.visuals().dark_mode);
        // Only shared projects leave this computer: everything else is private.
        let in_project = self
            .ws
            .project_of(cur)
            .map(|p| p.project.as_ref().is_some_and(|x| x.shared));
        let shared =
            in_project == Some(true) && self.ws.settings.collab.connector != ConnectorKind::None;
        let live_on = self.live.is_some() && in_project == Some(true);
        let here = self.peers_on(cur);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.set_height(32.0);
            // A narrow bar keeps its buttons' icons only; the names are cut to what is left.
            let bar = ui.available_width();
            let narrow = bar < BAR_NARROW;
            ui.add_space(12.0);
            let mut taken = 4.0 * 32.0 + 12.0 + here.len().min(4) as f32 * 24.0;
            if in_project.is_some() {
                taken += 32.0;
            }
            if !narrow {
                taken += 60.0;
            }
            if shared || live_on {
                taken += 112.0;
            }
            if self.ws.is_locked(cur) {
                taken += 100.0;
            }
            let labels: Vec<(String, String)> = path
                .iter()
                .filter_map(|pid| self.ws.page(pid).map(|p| (pid.clone(), format!("{}  {}", page_icon(p), p.display_title()))))
                .collect();
            let natural: Vec<f32> = labels
                .iter()
                .map(|(_, l)| ui.painter().layout_no_wrap(l.clone(), FontId::proportional(14.0), t.text).size().x)
                .collect();
            // Each name's button has its padding, and a « / » before the next.
            let room = bar - 16.0 - taken - labels.len() as f32 * 30.0;
            let widths = crumb_widths(&natural, room);
            for (i, (pid, label)) in labels.into_iter().enumerate() {
                if i > 0 {
                    ui.label(RichText::new("/").size(14.0).color(t.tertiary));
                }
                let mut job = egui::text::LayoutJob::single_section(label.clone(), egui::TextFormat::simple(FontId::proportional(14.0), t.text));
                job.wrap = egui::text::TextWrapping::truncate_at_width(widths[i] + 0.5);
                let g = ui.fonts_mut(|f| f.layout_job(job));
                let cut = g.elided;
                let r = ui.add(egui::Button::new(g).frame_when_inactive(false));
                let r = if cut { r.on_hover_text(label) } else { r };
                if r.clicked() {
                    actions.push(Action::Open(pid));
                }
            }
            ui.add_space(4.0);
            // « Partagée » or « En direct » when the page leaves this computer; a private page
            // says nothing here (« Inviter », on the right, opens the same menu).
            if shared || live_on {
            let label = if live_on { crate::tr!("En direct", "Live") } else { crate::tr!("Partagée", "Shared") };
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(if live_on { 108.0 } else { 104.0 }, 26.0), egui::Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rect, 6.0, t.hover);
            }
            icons::paint(ui.painter(), egui::Rect::from_center_size(rect.left_center() + egui::vec2(12.0, 0.0), egui::vec2(15.0, 15.0)), if shared { Icon::People } else { Icon::Lock }, t.tertiary);
            ui.painter().text(rect.left_center() + egui::vec2(24.0, 0.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(14.0), if live_on { super::style::GREEN } else { t.tertiary });
            icons::paint(ui.painter(), egui::Rect::from_center_size(rect.right_center() - egui::vec2(10.0, 0.0), egui::vec2(11.0, 11.0)), Icon::ChevronDown, t.tertiary);
            let resp = resp.on_hover_text(crate::tr!("Qui voit cette page", "Who sees this page"));
            super::invite_ui::popup(&resp).show(|ui| self.invite_menu(ui, cur, actions));
            }
            // Why nothing can be edited here; unticked in the project's « … » menu.
            if self.ws.is_locked(cur) {
                ui.add_space(6.0);
                ui.label(RichText::new(crate::tr!("Lecture seule", "Read-only")).size(14.0).color(super::projects::ORANGE))
                    .on_hover_text(crate::tr!("Se décoche dans le menu « … » de la page du projet", "Untick it in the “…” menu of the project's page"));
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space(8.0);
                // Named, so it isn't mistaken for the « Actions du projet » of a project's head.
                let name = crate::tr!("Options de la page", "Page options");
                // A repository's README lives where its file is: not moved, copied nor trashed here.
                let readme = super::wiki::repo_readme(&self.ws, cur);
                let locked = self.ws.is_locked(cur);
                // Gone meanwhile (deleted from another window or by an AI): nothing to show.
                let Some(page) = self.ws.page_mut(cur) else { return };
                // A project has one menu, on its head (`project_menu`).
                let more = page.project.is_none().then(|| {
                    let more = icons::button(ui, Icon::More, 28.0, t.text, t.hover, name);
                    more.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name));
                    more
                });
                let mut asked = None;
                if let Some(more) = &more {
                    let f = PageFacts { page, locked, readme, move_to: move_choices };
                    asked = super::parts::kit::menu::show(more, |m| super::page_menu::rows(m, &f)).and_then(|r| r.inner);
                }
                let fav = page.favorite;
                if icons::button(ui, if fav { Icon::StarFilled } else { Icon::Star }, 28.0, if fav { Color32::from_rgb(232, 179, 52) } else { t.text }, t.hover, crate::tr!("Ajouter aux favoris", "Add to favorites")).clicked() {
                    page.favorite = !fav;
                }
                if let Some(ask) = asked {
                    self.page_asked(cur, ask, actions);
                }
                if icons::button(ui, Icon::Link, 28.0, t.text, t.hover, crate::tr!("Copier le lien (Cmd/Ctrl+L)", "Copy link (Cmd/Ctrl+L)")).clicked() {
                    ui.ctx().copy_text(format!("orchestra://page/{cur}"));
                    self.ack(crate::tr!("Lien copié.", "Link copied."));
                }
                let resp = bar_button(ui, Icon::Plus, crate::tr!("Inviter", "Invite"), narrow, &t).on_hover_text(crate::tr!("Inviter quelqu'un à travailler avec vous", "Invite someone to work with you"));
                super::invite_ui::popup(&resp).show(|ui| self.invite_menu(ui, cur, actions));
                // The team discussion, in the side panel. The AI has the floating ball (`ai_button`).
                if in_project.is_some() {
                    let on = discussion_shown(self.side_open, self.side_tab);
                    let btn = icons::button(ui, Icon::People, 28.0, if on { super::style::BLUE } else { t.text }, t.hover, crate::tr!("Discussion du projet", "Project discussion"));
                    if btn.clicked() {
                        (self.side_open, self.side_tab) = toggle_discussion(self.side_open, self.side_tab);
                    }
                }
                // Faces of the people looking at this page right now.
                if !here.is_empty() {
                    ui.add_space(6.0);
                    let bg = ui.visuals().panel_fill;
                    if let Some(name) = live_ui::clickable_faces(ui, &here, bg) {
                        self.jump_to_peer(cur, &name);
                    }
                }
            });
        });
    }

    /// Shares the project with the team, or makes it private again.
    pub(super) fn set_project_shared(&mut self, pid: &str, shared: bool) {
        let Some(page) = self.ws.page_mut(pid) else {
            return;
        };
        if let Some(x) = page.project.as_mut() {
            x.shared = shared;
        }
        page.updated = crate::model::now_ms();
        let title = page.display_title();
        self.dirty_since.get_or_insert_with(std::time::Instant::now);
        if shared {
            self.send_everything();
            self.ack(crate::trf!(
                "« {title} » est partagé.",
                "« {title} » is shared."
            ));
        } else {
            self.ack(crate::trf!(
                "« {title} » est redevenu privé.",
                "« {title} » is private again."
            ));
        }
    }

}

#[cfg(test)]
mod bar_tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// The page bar's « Inviter » is a named button, also as an icon alone on a narrow bar, and
    /// it answers a click.
    #[test]
    fn a_bar_button_is_named_and_answers_a_click() {
        let t = tone(false);
        let mut h = Harness::builder().with_size([300.0, 60.0]).build_ui_state(
            move |ui, (narrow, clicks): &mut (bool, usize)| {
                if bar_button(ui, Icon::Plus, "Inviter", *narrow, &t).clicked() {
                    *clicks += 1;
                }
            },
            (false, 0),
        );
        h.run();
        let node = h.get_by_label("Inviter");
        assert_eq!(node.accesskit_node().role(), egui::accesskit::Role::Button);
        assert!(node.rect().width() > 28.0);
        node.click();
        h.run();
        assert_eq!(h.state().1, 1);
        h.state_mut().0 = true;
        h.run();
        assert_eq!(h.get_by_label("Inviter").rect().width(), 28.0);
    }

    /// The strip over the screen: the arrows answer only when they lead somewhere, and the
    /// column's button is there only while the column is hidden.
    #[test]
    fn the_strip_goes_back_and_shows_the_column_again() {
        type S = ((bool, bool, bool), Option<StripPick>);
        let mut h = Harness::builder().with_size([400.0, 36.0]).build_ui_state(
            |ui, (s, pick): &mut S| {
                if let Some(p) = strip(ui, s.0, s.1, s.2) {
                    *pick = Some(p);
                }
            },
            ((false, false, false), None),
        );
        let (back, fwd) = ("Retour (Cmd/Ctrl+[)", "Suivant (Cmd/Ctrl+])");
        let column = "Afficher la barre latérale (Cmd/Ctrl+\\)";
        h.run();
        assert!(h.query_by_label(column).is_none());
        let left = h.get_by_label(back).rect();
        assert!(left.left() < 20.0 && left.right() < h.get_by_label(fwd).rect().left());
        h.get_by_label(back).click();
        h.run();
        assert_eq!(h.state().1, None, "nowhere to go back to");

        h.state_mut().0 = (true, true, true);
        h.run_steps(24);
        for (name, what) in [
            (back, StripPick::Go { back: true }),
            (fwd, StripPick::Go { back: false }),
            (column, StripPick::ShowColumn),
        ] {
            h.get_by_label(name).click();
            h.run_steps(24);
            assert_eq!(h.state_mut().1.take(), Some(what));
        }
    }

    /// The « people » icon only ever opens the discussion, and is lit only while it shows.
    #[test]
    fn the_people_icon_opens_only_the_discussion() {
        assert_eq!(toggle_discussion(false, 0), (true, 0));
        assert_eq!(toggle_discussion(true, 0), (false, 0));
        // The panel last showed the AI conversation, or shows it now.
        assert_eq!(toggle_discussion(false, 1), (true, 0));
        assert_eq!(toggle_discussion(true, 1), (true, 0));
        assert!(discussion_shown(true, 0));
        assert!(!discussion_shown(true, 1) && !discussion_shown(false, 0));
    }

    /// The names of the page bar never take more than the room left by the buttons.
    #[test]
    fn the_page_bar_cuts_its_names_to_the_room_left() {
        assert_eq!(crumb_widths(&[80.0, 120.0], 300.0), [80.0, 120.0]);
        let w = crumb_widths(&[80.0, 200.0], 160.0);
        assert!(w.iter().sum::<f32>() <= 160.0 && w[1] >= 80.0, "{w:?}");
        assert_eq!(crumb_widths(&[300.0], 120.0), [120.0]);
        // Short parents leave their room to the open page.
        assert_eq!(crumb_widths(&[30.0, 300.0], 200.0), [30.0, 170.0]);
        assert!(crumb_widths(&[], 100.0).is_empty());
    }
}
