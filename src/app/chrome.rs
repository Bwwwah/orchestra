//! The window's frame beside the navigation: the tab strip above the page only and the page
//! bar ("Partagée", "Inviter", link, star, •••). The window buttons are in the bar of spaces.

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

/// Height of the strip a test version shows above its tabs.
pub const TEST_BANNER_HEIGHT: f32 = 30.0;

/// A test version started by « ▶ TEST » (`test_copy::current`): an orange strip above the
/// tabs, always there, says the window works on a copy and which branch it runs. Its empty
/// parts move the window like the tab strip.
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

/// The name of a view that isn't a page, for the open tab's title.
fn view_label(v: View) -> Option<&'static str> {
    match v {
        View::Page => None,
        View::Home => Some(crate::tr!("Accueil", "Home")),
        View::Trash => Some(crate::tr!("Corbeille", "Trash")),
        View::Projects => Some(crate::tr!("Projets", "Projects")),
        View::Tasks => Some(crate::tr!("Mes tâches", "My tasks")),
        View::Orchestra => Some(crate::tr!("Sessions IA", "AI sessions")),
        View::Inbox => Some(crate::tr!("Boîte de réception", "Inbox")),
        View::Debates => Some(crate::tr!("Débats", "Debates")),
        View::Skills => Some("Skills"),
        View::Browser => Some(crate::tr!("Aperçu", "Preview")),
    }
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
    /// The tab strip: back/forward, Firefox-like tabs (the open one is a rounded card joining the page),
    /// "+", and the rest of the strip moves the window.
    pub(super) fn tab_strip(&mut self, ui: &mut egui::Ui) {
        let t = tone(ui.visuals().dark_mode);
        let full = ui.max_rect();
        let mut select = None;
        let mut close = None;
        let mut add = false;
        let mut end_x = full.left();
        let mut active_span: Option<egui::Rangef> = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if self.ws.settings.sidebar_hidden {
                ui.add_space(4.0);
                if icons::button(
                    ui,
                    Icon::Sidebar,
                    26.0,
                    t.secondary,
                    t.hover,
                    crate::tr!(
                        "Afficher la barre latérale (Cmd/Ctrl+\\)",
                        "Show the sidebar (Cmd/Ctrl+\\)"
                    ),
                )
                .clicked()
                {
                    self.ws.settings.sidebar_hidden = false;
                }
            }
            ui.add_space(6.0);
            let can_back = self
                .tabs
                .get(self.active_tab)
                .map(|t| !t.back.is_empty())
                .unwrap_or(false);
            let can_fwd = self
                .tabs
                .get(self.active_tab)
                .map(|t| !t.fwd.is_empty())
                .unwrap_or(false);
            if icons::button(
                ui,
                Icon::ChevronLeft,
                26.0,
                if can_back { t.secondary } else { t.border },
                t.hover,
                crate::tr!("Retour (Cmd/Ctrl+[)", "Back (Cmd/Ctrl+[)"),
            )
            .clicked()
            {
                self.go_back();
            }
            if icons::button(
                ui,
                Icon::ChevronRight,
                26.0,
                if can_fwd { t.secondary } else { t.border },
                t.hover,
                crate::tr!("Suivant (Cmd/Ctrl+])", "Forward (Cmd/Ctrl+])"),
            )
            .clicked()
            {
                self.go_forward();
            }
            ui.add_space(8.0);
            let n = self.tabs.len().max(1) as f32;
            let avail = (ui.available_width() - 60.0).max(40.0);
            let w = (avail / n).clamp(original::TAB_MIN_WIDTH, original::TAB_MAX_WIDTH);
            // Firefox-like tabs: the open one is a card with rounded top corners that
            // joins the page; the others stay flat, with short separators between them.
            let mut spans: Vec<(egui::Rect, bool)> = Vec::new();
            for i in 0..self.tabs.len() {
                let page = if i == self.active_tab {
                    self.current.clone()
                } else {
                    self.tabs[i].page.clone()
                };
                // The open tab shows the view on screen (Accueil, Projets…) rather than the
                // page it last held: the title always says what is shown.
                let view_title = if i == self.active_tab && self.settings_shown() {
                    // As the column's button names them.
                    Some(crate::tr!("Réglages", "Settings"))
                } else if i == self.active_tab {
                    view_label(self.view)
                } else {
                    None
                };
                let (icon, title) = match view_title {
                    Some(v) => ("".to_string(), v.to_string()),
                    None => page
                        .and_then(|id| {
                            self.ws
                                .page(&id)
                                .map(|p| (page_icon(p).to_string(), p.display_title()))
                        })
                        .unwrap_or_else(|| {
                            ("".into(), crate::tr!("Nouvel onglet", "New tab").into())
                        }),
                };
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(w, full.height()), egui::Sense::click());
                let active = i == self.active_tab;
                // The close button covers part of the tab: the tab itself is no longer
                // "hovered" under it, so test the pointer against the tab's rect.
                let over = ui.rect_contains_pointer(rect);
                let card = egui::Rect::from_min_max(
                    egui::pos2(rect.left(), full.top() + 6.0),
                    egui::pos2(rect.right(), full.bottom()),
                );
                // Text sits in the middle of the card; quiet tabs centre it above the gap left at the bottom.
                let mid_y = if active {
                    card.center().y
                } else {
                    card.center().y - 2.5
                };
                if active {
                    ui.painter().rect_filled(
                        card,
                        egui::CornerRadius {
                            nw: 8,
                            ne: 8,
                            sw: 0,
                            se: 0,
                        },
                        t.border,
                    );
                    let inner = egui::Rect::from_min_max(
                        card.min + egui::vec2(1.0, 1.0),
                        egui::pos2(card.right() - 1.0, card.bottom() + 1.0),
                    );
                    ui.painter().rect_filled(
                        inner,
                        egui::CornerRadius {
                            nw: 7,
                            ne: 7,
                            sw: 0,
                            se: 0,
                        },
                        ui.visuals().panel_fill,
                    );
                    active_span = Some(card.x_range());
                } else if over {
                    let pill = egui::Rect::from_min_max(
                        card.min + egui::vec2(2.0, 0.0),
                        egui::pos2(card.right() - 2.0, card.bottom() - 5.0),
                    );
                    ui.painter().rect_filled(pill, 7.0, t.hover);
                }
                spans.push((card, active || over));
                let color = if active { t.text } else { t.secondary };
                let label = if icon.is_empty() {
                    title.clone()
                } else {
                    format!("{icon}  {title}")
                };
                let mut job = egui::text::LayoutJob::single_section(
                    label,
                    egui::TextFormat::simple(FontId::proportional(14.0), color),
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(w - 40.0);
                let g = ui.fonts_mut(|f| f.layout_job(job));
                ui.painter().galley(
                    egui::pos2(rect.left() + 12.0, mid_y - g.size().y / 2.0),
                    g,
                    color,
                );
                if over && (self.tabs.len() > 1 || self.current.is_some()) {
                    let cr = egui::Rect::from_center_size(
                        egui::pos2(rect.right() - 16.0, mid_y),
                        egui::vec2(18.0, 18.0),
                    );
                    let c = ui.interact(
                        cr,
                        ui.scope_id().with(("tab-close", i)),
                        egui::Sense::click(),
                    );
                    if c.hovered() {
                        ui.painter().rect_filled(cr, 4.0, t.hover);
                    }
                    icons::paint(ui.painter(), cr.shrink(3.0), Icon::Close, t.secondary);
                    if c.clicked() {
                        close = Some(i);
                    }
                }
                if resp.middle_clicked() {
                    close = Some(i);
                } else if resp.clicked() && close.is_none() {
                    select = Some(i);
                }
                resp.on_hover_text(title);
            }
            // Separators only between two quiet tabs, as in Firefox.
            for pair in spans.windows(2) {
                let ((a, a_lit), (_, b_lit)) = (pair[0], pair[1]);
                if !a_lit && !b_lit {
                    let c = a.center().y - 2.5;
                    ui.painter().vline(
                        a.right() + 1.0,
                        egui::Rangef::new(c - 8.0, c + 8.0),
                        egui::Stroke::new(1.0, t.border),
                    );
                }
            }
            ui.add_space(6.0);
            if icons::button(
                ui,
                Icon::Plus,
                28.0,
                t.secondary,
                t.hover,
                crate::tr!("Nouvel onglet (Cmd/Ctrl+T)", "New tab (Cmd/Ctrl+T)"),
            )
            .clicked()
            {
                add = true;
            }
            end_x = ui.cursor().left();
        });
        // Bottom line, open under the active tab so it joins the page.
        let y = full.bottom() - 0.5;
        let stroke = egui::Stroke::new(1.0, t.border);
        match active_span {
            Some(span) => {
                ui.painter()
                    .hline(egui::Rangef::new(full.left(), span.min - 1.0), y, stroke);
                ui.painter()
                    .hline(egui::Rangef::new(span.max + 1.0, full.right()), y, stroke);
            }
            None => {
                ui.painter().hline(full.x_range(), y, stroke);
            }
        }
        let drag = egui::Rect::from_min_max(
            egui::pos2(end_x + 4.0, full.top()),
            egui::pos2(full.right(), full.bottom() - 1.0),
        );
        window_drag_area(ui, drag, ui.scope_id().with("tab-drag"));
        if let Some(i) = select {
            self.select_tab(i);
        }
        if let Some(i) = close {
            self.close_tab(i);
        }
        if add {
            self.new_tab();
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
