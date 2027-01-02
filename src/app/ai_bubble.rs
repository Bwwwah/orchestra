//! The AI bubble: a violet round button at the bottom
//! right of the screens that have no field of their own to ask the AI, which opens a 360 px
//! panel to ask it a quick question about the screen shown. The panel says which AI answers and on what screen, offers two questions
//! that fit the screen, and keeps the answer private: a button shares it in the team
//! discussion of the project it was asked about. The question goes out like the ⌘K palette's
//! (`search::start_ask`), with the screen in it. The bubble stands in the room left to the
//! screen, so it moves left by the discussion's width when that panel is open.
//! On a project's pages, two buttons under the field: « Ouvrir en grand », the project's
//! « Demander à l'IA » tab with the text typed, and « Terminal », the project's AI in the
//! built-in terminal (`term_ui::terminal_click`), when it can open there.

use super::icons::Icon;
use super::parts::kit;
use super::style::{palette, typo};
use super::term_ui::TermClick;
use super::*;

/// The bubble's width, and its distance from the screen's edges.
pub(super) const SIZE: f32 = 56.0;
const GAP: f32 = 22.0;
/// The panel's width, and the room between it and the bubble.
pub(super) const PANEL_W: f32 = 360.0;
const PANEL_GAP: f32 = 12.0;
/// The panel never grows taller than this.
const PANEL_MAX_H: f32 = 560.0;
/// Room inside the panel.
const PAD: f32 = 16.0;
/// The field grows with its text up to this height.
const FIELD_MAX_H: f32 = 110.0;

/// The screen a question is asked from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Screen {
    Projects,
    Tasks,
    Sessions,
    Inbox,
    Trash,
    Debates,
    Skills,
    /// A project's page.
    Project,
    /// A page outside the projects.
    Wiki,
}

impl Screen {
    #[cfg(test)]
    pub const ALL: [Screen; 9] = [
        Screen::Projects,
        Screen::Tasks,
        Screen::Sessions,
        Screen::Inbox,
        Screen::Trash,
        Screen::Debates,
        Screen::Skills,
        Screen::Project,
        Screen::Wiki,
    ];

    /// Its name, as the navigation column says it.
    pub fn label(self) -> &'static str {
        match self {
            Screen::Projects => crate::tr!("Projets", "Projects"),
            Screen::Tasks => crate::tr!("Mes tâches", "My tasks"),
            Screen::Sessions => crate::tr!("Sessions IA", "AI sessions"),
            Screen::Inbox => crate::tr!("Boîte de réception", "Inbox"),
            Screen::Trash => crate::tr!("Corbeille", "Trash"),
            Screen::Debates => crate::tr!("Débats", "Debates"),
            Screen::Skills => crate::tr!("Skills", "Skills"),
            Screen::Project => crate::tr!("Projet", "Project"),
            Screen::Wiki => crate::tr!("Wiki", "Wiki"),
        }
    }

    /// The two questions the panel offers on this screen.
    pub fn suggestions(self) -> [&'static str; 2] {
        match self {
            Screen::Projects => [
                crate::tr!(
                    "Sur quel projet travailler en premier ?",
                    "Which project should I work on first?"
                ),
                crate::tr!(
                    "Quels projets ont des étapes bloquées ?",
                    "Which projects have blocked steps?"
                ),
            ],
            Screen::Tasks => [
                crate::tr!(
                    "Par quelle tâche commencer ?",
                    "Which task should I start with?"
                ),
                crate::tr!("Quelles tâches sont en retard ?", "Which tasks are late?"),
            ],
            Screen::Sessions => [
                crate::tr!(
                    "Que font les sessions en cours ?",
                    "What are the running sessions doing?"
                ),
                crate::tr!(
                    "Quelle session a besoin de moi ?",
                    "Which session needs me?"
                ),
            ],
            Screen::Inbox => [
                crate::tr!(
                    "Quelles questions attendent ma réponse ?",
                    "Which questions are waiting for my answer?"
                ),
                crate::tr!(
                    "Résume les derniers messages.",
                    "Sum up the latest messages."
                ),
            ],
            Screen::Trash => [
                crate::tr!(
                    "Qu'est-ce qui a été supprimé récemment ?",
                    "What was deleted lately?"
                ),
                crate::tr!(
                    "Une page de la corbeille est-elle encore utile ?",
                    "Is a page in the trash still useful?"
                ),
            ],
            // The AI reads the projects, not the debates: questions it can answer.
            Screen::Debates => [
                crate::tr!(
                    "Quelle fonctionnalité mériterait un débat ?",
                    "Which feature would be worth a debate?"
                ),
                crate::tr!(
                    "Quelles décisions ont été prises récemment ?",
                    "Which decisions were made lately?"
                ),
            ],
            // The same: it reads the projects, not the skills.
            Screen::Skills => [
                crate::tr!(
                    "Quelle tâche mériterait un skill ?",
                    "Which task would be worth a skill?"
                ),
                crate::tr!(
                    "Quelles erreurs reviennent dans mes projets ?",
                    "Which mistakes come back in my projects?"
                ),
            ],
            Screen::Project => [
                crate::tr!("Où en est ce projet ?", "Where does this project stand?"),
                crate::tr!(
                    "Quelle est la prochaine étape à faire ?",
                    "What is the next step to do?"
                ),
            ],
            Screen::Wiki => [
                crate::tr!(
                    "Résume cette page en trois points.",
                    "Sum up this page in three points."
                ),
                crate::tr!(
                    "Quelles autres pages parlent du même sujet ?",
                    "Which other pages are about the same thing?"
                ),
            ],
        }
    }
}

/// What the panel knows of the screen shown.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Here {
    pub screen: Screen,
    /// What the screen is about: the page's or the project's title, else the space's name.
    pub place: String,
    /// The page open, if any.
    pub page: Option<String>,
    /// The project whose discussion an answer can be shared in.
    pub project: Option<String>,
}

impl Here {
    /// « Wiki · orchestra ».
    pub fn line(&self) -> String {
        if self.place.trim().is_empty() {
            self.screen.label().to_string()
        } else {
            format!("{} · {}", self.screen.label(), self.place.trim())
        }
    }
}

type Reply = std::sync::Arc<std::sync::Mutex<Option<Result<crate::sync::QuestionReply, String>>>>;

/// The bubble's state.
#[derive(Default)]
pub struct Bubble {
    pub open: bool,
    draft: String,
    /// The question asked and its answer, in the same way as the palette's.
    ask: search::Ask,
    /// The answer on its way, filled by the background thread.
    reply: Reply,
    /// The project's conversation the question and its answer are kept in, by its id; empty:
    /// asked about no project.
    chat: String,
    /// Where the question was asked: shown over the answer, and where it can be shared.
    asked: Option<Here>,
    /// An answer arrived while the panel was closed.
    unread: bool,
    /// The answer went to the discussion.
    shared: bool,
    /// Put the cursor in the field at the next frame.
    focus: bool,
    /// The field's height at the last frame: the answer over it leaves it its room.
    field_h: f32,
}

/// What the bubble is told besides its own state.
struct Around<'a> {
    /// The AI that answers.
    ai: Option<&'static str>,
    /// No AI of this computer can answer.
    none_plugged: bool,
    /// The search window is open: Escape is for it.
    searching: bool,
    /// What the « Terminal » button does on the project's pages; None: no such button.
    terminal: &'a dyn Fn() -> Option<TermClick>,
}

/// Where the bubble stands in `room`, what the side panel, the terminal and the columns leave
/// to the screen. None when it would stick out over them.
pub(super) fn bubble_spot(room: egui::Rect) -> Option<egui::Rect> {
    let spot = egui::Rect::from_min_size(
        room.right_bottom() - egui::Vec2::splat(SIZE + GAP),
        egui::Vec2::splat(SIZE),
    );
    room.contains_rect(spot.expand(GAP)).then_some(spot)
}

/// Where the panel's bottom-right corner is, over the bubble at `spot`, and the most height it
/// may take in `room`.
pub(super) fn panel_anchor(room: egui::Rect, spot: egui::Rect) -> (egui::Pos2, f32) {
    let corner = egui::pos2(spot.right(), spot.top() - PANEL_GAP);
    let room_h = corner.y - room.top() - GAP;
    (corner, room_h.clamp(120.0, PANEL_MAX_H))
}

/// The panel's width in `room`: 360 px, less on a narrow screen.
pub(super) fn panel_width(room: egui::Rect) -> f32 {
    PANEL_W.min(room.width() - 2.0 * GAP).max(220.0)
}

/// What the AI is asked: the question, the screen it comes from and what it may read.
pub(super) fn prompt(q: &str, here: &Here, folder: &str) -> String {
    let line = here.line();
    let page = here
        .page
        .as_deref()
        .map(|id| {
            crate::trf!(
                "\nLa page ouverte a l'id « {id} » (read_page).",
                "\nThe open page's id is « {id} » (read_page)."
            )
        })
        .unwrap_or_default();
    crate::trf!(
        "Question rapide posée depuis Orchestra (le tableau de bord de projets de l'utilisateur), sur l'écran « {line} » : « {q} »{page}\n\
         Pour y répondre, tu peux consulter son espace avec les outils MCP du serveur orchestra \
         (search_pages, read_page, list_projects, get_project_state…) et lire les fichiers du dossier « {folder} ». \
         Ne modifie rien. Réponds en français, en quelques phrases au plus, en Markdown simple (pas de tableau).",
        "Quick question asked from Orchestra (the user's project dashboard), on the screen « {line} »: « {q} »{page}\n\
         To answer, you may look at their workspace with the orchestra MCP server's tools \
         (search_pages, read_page, list_projects, get_project_state…) and read the files of the folder « {folder} ». \
         Don't change anything. Answer in English, in a few sentences at most, in simple Markdown (no table)."
    )
}

/// The message an answer becomes in the discussion: the question, the answer and who gave
/// it, cut to what the others receive.
pub(super) fn shared_text(question: &str, answer: &str, by: &str) -> String {
    let head = crate::trf!(
        "**Question à {by}** : « {} »",
        "**Question to {by}**: « {} »",
        question.trim()
    );
    let text = format!("{head}\n\n{}", answer.trim());
    let max = crate::project::RECEIVED_CHAT_MAX;
    if text.chars().count() > max {
        text.chars().take(max - 1).collect::<String>() + "…"
    } else {
        text
    }
}

/// The dot on the bubble, with the panel closed: red once an answer waits there, else the
/// accent's light tone while the AI answers.
fn bubble_dot(open: bool, running: bool, unread: bool) -> Option<Color32> {
    if open {
        None
    } else if unread {
        Some(palette::SENT_BACK)
    } else if running {
        Some(palette::ACCENT_LIGHT)
    } else {
        None
    }
}

/// What a click on the bubble does, said in words.
fn bubble_tip(open: bool, running: bool, unread: bool) -> &'static str {
    if open {
        crate::tr!("Fermer la question à l'IA", "Close the question to the AI")
    } else if unread {
        crate::tr!(
            "L'IA a répondu : lire sa réponse",
            "The AI has answered: read its answer"
        )
    } else if running {
        crate::tr!("L'IA répond…", "The AI is answering…")
    } else {
        crate::tr!(
            "Poser une question rapide à l'IA",
            "Ask the AI a quick question"
        )
    }
}

/// The round button itself.
fn bubble_button(
    ctx: &egui::Context,
    spot: egui::Rect,
    dot: Option<Color32>,
    tip: &str,
    icon: Icon,
) -> egui::Response {
    egui::Area::new(egui::Id::unique("ai-bubble"))
        .fixed_pos(spot.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(spot.size(), egui::Sense::click());
            super::tutorial::mark(ui, "bubble:ai", rect);
            let (p, c, r) = (ui.painter(), rect.center(), SIZE / 2.0);
            p.circle_filled(c + egui::vec2(0.0, 4.0), r, Color32::from_black_alpha(120));
            p.circle_filled(c, r, palette::ACCENT);
            if resp.hovered() || resp.has_focus() {
                p.circle_filled(c, r, Color32::from_white_alpha(30));
            }
            if resp.has_focus() {
                p.circle_stroke(c, r + 2.0, egui::Stroke::new(2.0, palette::TEXT));
            }
            icons::paint(p, rect.shrink(16.0), icon, Color32::WHITE);
            if let Some(color) = dot {
                let at = c + egui::vec2(r, -r) * std::f32::consts::FRAC_1_SQRT_2;
                p.circle_filled(at, 8.0, palette::BG);
                p.circle_filled(at, 5.5, color);
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tip)
        })
        .inner
}

/// A question offered by the panel: a row in a light frame. True when clicked.
fn suggestion(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let w = ui.available_width();
    let g = ui.painter().layout(
        text.to_string(),
        typo::text(13.0),
        palette::TEXT,
        w - 2.0 * 12.0 - 18.0,
    );
    let h = g.size().y + 16.0;
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), sense);
    let fill = if enabled && resp.hovered() {
        palette::CARD_HOVER
    } else {
        palette::BG
    };
    let p = ui.painter();
    p.rect_filled(rect, 10.0, fill);
    p.rect_stroke(
        rect,
        10.0,
        egui::Stroke::new(1.0, palette::BORDER),
        egui::StrokeKind::Inside,
    );
    icons::paint(
        p,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 12.0 + 7.0, rect.top() + 8.0 + 8.0),
            egui::Vec2::splat(14.0),
        ),
        Icon::Sparkle,
        palette::ACCENT_LIGHT,
    );
    let color = if enabled {
        palette::TEXT
    } else {
        palette::TEXT_FAINT
    };
    p.galley(rect.min + egui::vec2(12.0 + 18.0, 8.0), g, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        false
    }
}

/// A small text button of the panel, in the accent when `main`.
fn link(ui: &mut egui::Ui, text: &str, main: bool, enabled: bool) -> egui::Response {
    let color = match (enabled, main) {
        (false, _) => palette::TEXT_FAINT,
        (true, true) => palette::ACCENT_LIGHT,
        (true, false) => palette::TEXT_SECOND,
    };
    let r = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).font(typo::medium(12.5)).color(color))
            .fill(Color32::TRANSPARENT)
            .stroke(egui::Stroke::new(1.0, palette::BORDER))
            .corner_radius(8.0),
    );
    if enabled {
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        r
    }
}

/// A link in faint text, at the panel's foot.
fn faint_link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let r = ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(typo::text(11.5))
                .color(palette::TEXT_FAINT),
        )
        .sense(egui::Sense::click()),
    );
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, text));
    r
}

/// What a click in the panel asks for.
#[derive(Debug, Default, PartialEq)]
struct Out {
    send: Option<String>,
    close: bool,
    share: bool,
    again: bool,
    plug: bool,
    /// The conversation of a page outside the projects.
    conversation: bool,
    /// The project's « Demander à l'IA » tab, with the text typed.
    big: bool,
    terminal: Option<TermClick>,
}

impl NotesApp {
    /// The screen shown, as the panel tells it. None where the bubble isn't drawn: the
    /// settings but for the skills, the Design team's, the mockups to choose, which it would
    /// cover, « Aperçu », whose web view it would hide, the dashboard and « Demander à l'IA »
    /// (the screen and a project's tab), which have their own field.
    pub(super) fn bubble_here(&self) -> Option<Here> {
        let space = |s: Screen| Here {
            screen: s,
            place: self.listed_name(&crate::space::current()),
            page: None,
            project: None,
        };
        if self.settings_shown() {
            return self.skills_shown().then(|| space(Screen::Skills));
        }
        Some(match self.view {
            View::Home
            | View::Ask
            | View::Browser
            | View::DesignTeam
            | View::Mockups => return None,
            View::Projects => space(Screen::Projects),
            View::Tasks => space(Screen::Tasks),
            View::Orchestra => space(Screen::Sessions),
            View::Inbox => space(Screen::Inbox),
            View::Trash => space(Screen::Trash),
            View::Debates => match self.debate_shown() {
                Some(d) => Here {
                    screen: Screen::Debates,
                    place: d.subject.clone(),
                    page: None,
                    project: self.ws.project_of(&d.project).map(|p| p.id.clone()),
                },
                // « Demander à l'IA » takes its place (`debates_screen`).
                None => return None,
            },
            View::Page => {
                let cur = self.current.as_deref()?;
                let page = self.ws.page(cur)?;
                if page.project.is_some() && projects::asks_ai(&self.ctx, cur) {
                    return None;
                }
                match self.ws.project_of(cur) {
                    Some(pr) => Here {
                        screen: Screen::Project,
                        place: pr.display_title(),
                        page: Some(cur.to_string()),
                        project: Some(pr.id.clone()),
                    },
                    None => Here {
                        screen: Screen::Wiki,
                        place: page.display_title(),
                        page: Some(cur.to_string()),
                        project: None,
                    },
                }
            }
        })
    }

    /// The AI bubble at the bottom right of `room`, and its panel when open. True when the
    /// bubble is drawn.
    pub(super) fn ai_bubble(&mut self, ctx: &egui::Context, room: egui::Rect) -> bool {
        // Take a finished answer in, even with the panel closed.
        if self.bubble.ask.running {
            let got = self.bubble.reply.lock_or_recover().take();
            if let Some(r) = got {
                if let Ok(r) = &r {
                    self.bubble_keep(r);
                }
                let shown = r.map(|r| (r.answer, r.tool.label().to_string()));
                self.bubble.ask.answer = Some(shown);
                self.bubble.ask.running = false;
                self.bubble.unread = !self.bubble.open;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
        let Some(here) = self.bubble_here() else {
            return false;
        };
        let mut bubble = std::mem::take(&mut self.bubble);
        let ai = self.ask_ai_name();
        let around = Around {
            ai,
            none_plugged: self.ais.none_plugged() || ai.is_none(),
            searching: self.search_open,
            terminal: &|| here.project.as_deref().and_then(|p| self.terminal_click(p)),
        };
        let out = bubble.show(ctx, room, &here, &around);
        self.bubble = bubble;
        let Some(out) = out else {
            return false;
        };
        self.bubble_apply(ctx, out, here);
        true
    }
}

impl Bubble {
    /// Its panel is open: Escape closes it.
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    /// The button at the bottom right of `room`, which opens and closes the panel, and the
    /// panel. None without the room for them.
    fn show(
        &mut self,
        ctx: &egui::Context,
        room: egui::Rect,
        here: &Here,
        around: &Around,
    ) -> Option<Out> {
        let spot = bubble_spot(room)?;
        let dot = bubble_dot(self.open, self.ask.running, self.unread);
        let tip = bubble_tip(self.open, self.ask.running, self.unread);
        let icon = if self.open { Icon::Close } else { Icon::Sparkle };
        if bubble_button(ctx, spot, dot, tip, icon).clicked() {
            self.open = !self.open;
            self.focus = self.open;
        }
        if self.open && !around.searching && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.open = false;
        }
        if !self.open {
            return Some(Out::default());
        }
        self.unread = false;
        Some(self.panel(ctx, room, spot, here, around))
    }

    fn panel(
        &mut self,
        ctx: &egui::Context,
        room: egui::Rect,
        spot: egui::Rect,
        here: &Here,
        around: &Around,
    ) -> Out {
        let (corner, max_h) = panel_anchor(room, spot);
        let width = panel_width(room);
        let (ai, none_plugged) = (around.ai, around.none_plugged);
        let mut out = Out::default();
        let b = self;
        egui::Area::new(egui::Id::unique("ai-bubble-panel"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(corner)
            .constrain(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette::CARD)
                    .stroke(egui::Stroke::new(1.0, palette::BORDER))
                    .corner_radius(kit::CARD_ROUND)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 14],
                        blur: 40,
                        spread: 0,
                        color: Color32::from_black_alpha(140),
                    })
                    .inner_margin(egui::Margin::same(PAD as i8))
                    .show(ui, |ui| {
                        let inner = width - 2.0 * PAD;
                        ui.set_width(inner);
                        ui.set_max_height(max_h - 2.0 * PAD);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        // The AI that answers, and the close button.
                        ui.horizontal(|ui| {
                            let name = ai.unwrap_or(crate::tr!("Aucune IA", "No AI"));
                            let color = match ai {
                                Some("Codex") => palette::CODEX,
                                Some(_) => palette::CLAUDE,
                                None => palette::TEXT_FAINT,
                            };
                            kit::member_chip(
                                ui,
                                &kit::Member {
                                    name,
                                    ai: Some(color),
                                },
                                22.0,
                            );
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(name)
                                        .font(typo::semibold(13.5))
                                        .color(palette::TEXT),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(here.line())
                                            .font(typo::text(11.5))
                                            .color(palette::TEXT_FAINT),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (r, resp) = ui.allocate_exact_size(
                                    egui::Vec2::splat(24.0),
                                    egui::Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(r, 6.0, palette::RAISED);
                                }
                                icons::paint(
                                    ui.painter(),
                                    r.shrink(5.0),
                                    Icon::Close,
                                    palette::TEXT_SECOND,
                                );
                                let tip = crate::tr!("Fermer", "Close");
                                resp.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::Role::Button, true, tip)
                                });
                                if resp.on_hover_text(tip).clicked() {
                                    out.close = true;
                                }
                            });
                        });
                        let line = ui
                            .allocate_exact_size(egui::vec2(inner, 1.0), egui::Sense::hover())
                            .0;
                        ui.painter().rect_filled(line, 0.0, palette::BORDER);

                        if b.ask.running || b.ask.answer.is_some() {
                            answer(ui, b, &mut out, inner, here);
                        } else if none_plugged {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(crate::tr!(
                                        "Branche une IA pour lui poser une question.",
                                        "Plug in an AI to ask it a question."
                                    ))
                                    .font(typo::text(13.0))
                                    .color(palette::TEXT_SECOND),
                                )
                                .wrap(),
                            );
                            out.plug = link(
                                ui,
                                crate::tr!("Brancher une IA", "Plug in an AI"),
                                true,
                                true,
                            )
                            .clicked();
                        } else {
                            ui.label(
                                RichText::new(
                                    crate::tr!("Questions suggérées", "Suggested questions")
                                        .to_uppercase(),
                                )
                                .font(typo::semibold(10.5))
                                .color(palette::TEXT_FAINT),
                            );
                            for s in here.screen.suggestions() {
                                if suggestion(ui, s, true) {
                                    out.send = Some(s.to_string());
                                }
                            }
                        }

                        // The field: always there, a new question replaces the answer.
                        ui.add_space(2.0);
                        let ready = !none_plugged && !b.ask.running;
                        egui::Frame::new()
                            .fill(palette::BG)
                            .stroke(egui::Stroke::new(1.0, palette::BORDER))
                            .corner_radius(10.0)
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    // Without the frame's margins and its border.
                                    let width = inner - 22.0;
                                    ui.set_width(width);
                                    let hint = crate::tr!(
                                        "Pose ta question…",
                                        "Ask your question…"
                                    );
                                    let newline = egui::KeyboardShortcut::new(
                                        egui::Modifiers::SHIFT,
                                        Key::Enter,
                                    );
                                    let field = egui::ScrollArea::vertical()
                                        .id_salt("ai-bubble-scroll")
                                        .max_width(width - 34.0)
                                        .max_height(FIELD_MAX_H)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            ui.add_enabled(
                                                !none_plugged,
                                                egui::TextEdit::multiline(&mut b.draft)
                                                    .id_salt("ai-bubble-field")
                                                    .hint_text(faces::hint(ui, hint))
                                                    .font(typo::text(13.5))
                                                    .text_color(palette::TEXT)
                                                    .frame(egui::Frame::NONE)
                                                    .return_key(newline)
                                                    .desired_rows(2)
                                                    .desired_width(f32::INFINITY),
                                            )
                                        });
                                    let edit = field.inner;
                                    // `inner_rect` is the room offered, not what the text takes.
                                    b.field_h = field.content_size.y.clamp(26.0, FIELD_MAX_H);
                                    if std::mem::take(&mut b.focus) && !none_plugged {
                                        edit.request_focus();
                                    }
                                    let enter = edit.has_focus()
                                        && ui.input(|i| {
                                            i.key_pressed(Key::Enter) && !i.modifiers.shift
                                        });
                                    let over = super::side::too_long(&b.draft);
                                    let filled = over.is_none() && !b.draft.trim().is_empty();
                                    if let Some(why) = over {
                                        let why = RichText::new(why)
                                            .font(typo::text(typo::CAPTION))
                                            .color(palette::DANGER);
                                        ui.add(egui::Label::new(why).wrap());
                                    }
                                    // Beside the field, at its foot however tall it is.
                                    let foot = egui::pos2(
                                        ui.max_rect().right(),
                                        field.inner_rect.top() + b.field_h,
                                    );
                                    let r = egui::Rect::from_min_max(
                                        foot - egui::Vec2::splat(26.0),
                                        foot,
                                    );
                                    let resp = ui.interact(
                                        r,
                                        egui::Id::unique("ai-bubble-send"),
                                        if ready && filled {
                                            egui::Sense::click()
                                        } else {
                                            egui::Sense::hover()
                                        },
                                    );
                                    let fill = if ready && filled {
                                        palette::ACCENT
                                    } else {
                                        palette::RAISED
                                    };
                                    ui.painter().circle_filled(r.center(), 13.0, fill);
                                    icons::paint(
                                        ui.painter(),
                                        r.shrink(6.0),
                                        Icon::ChevronRight,
                                        Color32::WHITE,
                                    );
                                    let says = crate::tr!("Envoyer", "Send");
                                    resp.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            ready && filled,
                                            says,
                                        )
                                    });
                                    let clicked = resp.on_hover_text(says).clicked();
                                    if ready && filled && (enter || clicked) {
                                        out.send = Some(std::mem::take(&mut b.draft).trim().into());
                                    }
                                });
                            });
                        let answered = b.ask.answer.is_some();
                        if here.page.is_some() || answered {
                            ui.horizontal(|ui| {
                                if here.screen == Screen::Project {
                                    out.big = link(
                                        ui,
                                        crate::tr!("Ouvrir en grand", "Open full size"),
                                        true,
                                        true,
                                    )
                                    .on_hover_text(crate::tr!(
                                        "Continuer dans l'onglet « Demander à l'IA » du projet, avec le texte déjà tapé.",
                                        "Go on in the project's « Ask the AI » tab, with the text already typed."
                                    ))
                                    .clicked();
                                    if let Some(t) = (around.terminal)() {
                                        let label = crate::tr!("Terminal", "Terminal");
                                        if link(ui, label, false, true)
                                            .on_hover_text(t.tip())
                                            .clicked()
                                        {
                                            out.terminal = Some(t);
                                        }
                                    }
                                } else if here.page.is_some() {
                                    out.conversation = faint_link(
                                        ui,
                                        crate::tr!(
                                            "Ouvrir la conversation de la page",
                                            "Open the page's conversation"
                                        ),
                                    )
                                    .on_hover_text(crate::tr!(
                                        "Pour un échange plus long, avec son historique, dans le volet de droite.",
                                        "For a longer exchange, with its history, in the right-hand panel."
                                    ))
                                    .clicked();
                                }
                                if answered {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            out.again = faint_link(
                                                ui,
                                                crate::tr!("Nouvelle question", "New question"),
                                            )
                                            .on_hover_text(crate::tr!(
                                                "Efface la réponse et revient aux questions suggérées.",
                                                "Clears the answer and goes back to the suggested questions."
                                            ))
                                            .clicked();
                                        },
                                    );
                                }
                            });
                        }
                    });
            });
        out
    }
}

impl NotesApp {
    fn bubble_apply(&mut self, ctx: &egui::Context, out: Out, here: Here) {
        if out.close {
            self.bubble.open = false;
        }
        if out.big
            && let Some(pid) = &here.project
        {
            self.bubble.open = false;
            let typed = std::mem::take(&mut self.bubble.draft);
            let chat = self.bubble.chat.clone();
            self.open_ask_tab_with(pid, &chat, &typed);
        }
        if let Some(t) = out.terminal {
            self.bubble.open = false;
            self.apply_terminal_click(ctx, t);
        }
        if out.again {
            self.bubble.ask.answer = None;
            self.bubble.asked = None;
            self.bubble.chat.clear();
            self.bubble.focus = true;
        }
        if out.plug {
            self.bubble.open = false;
            self.open_settings(SettingsTab::Ai);
        }
        if out.conversation {
            self.bubble.open = false;
            if let Some(pid) = here
                .page
                .as_deref()
                .and_then(|cur| super::conversation::talk_page(&self.ws, cur))
            {
                self.show_conversation(&pid);
            }
        }
        if out.share {
            let shared = self.bubble.asked.as_ref().and_then(|h| h.project.clone());
            if let (Some(pid), Some(Ok((text, by)))) = (shared, self.bubble.ask.answer.clone()) {
                let msg = shared_text(&self.bubble.ask.question, &text, &by);
                self.post_chat(ctx, &pid, msg);
                self.bubble.shared = true;
                // On that project's page, the discussion opens to show it.
                if here.project.as_deref() == Some(pid.as_str()) {
                    self.side_open = true;
                    self.side_tab = 0;
                }
            }
        }
        if let Some(q) = out.send {
            self.bubble_ask(ctx, q, here);
        }
    }

    /// Keeps the question and its answer among the conversations of the project it was asked
    /// about, to go on with it there.
    fn bubble_keep(&mut self, r: &crate::sync::QuestionReply) {
        let asked = self.bubble.asked.as_ref().and_then(|h| h.project.clone());
        // Gone, or of a space left since.
        let Some(pid) = asked.filter(|p| self.ws.project_of(p).is_some()) else {
            return;
        };
        self.bubble.chat = self.keep_quick(&pid, &self.bubble.ask.question.clone(), r.clone());
    }

    /// Sends question `q`, asked on screen `here`, to the AI.
    fn bubble_ask(&mut self, ctx: &egui::Context, q: String, here: Here) {
        let ai = self.ask_ai_name();
        if ai.is_none() {
            return;
        }
        let folder = self.ask_folder();
        let prompt = prompt(&q, &here, &folder);
        let b = &mut self.bubble;
        b.ask.question = q;
        b.ask.folder = folder.clone();
        b.ask.running = true;
        b.ask.answer = None;
        b.asked = Some(here);
        b.chat.clear();
        b.shared = false;
        // A new slot: an answer still on its way for an older question is dropped.
        b.reply = Default::default();
        let (slot, c) = (b.reply.clone(), ctx.clone());
        let prefer = search::ask_tool(ai);
        std::thread::spawn(move || {
            let r = crate::sync::ask_quick(&folder, &prompt, prefer);
            *slot.lock_or_recover() = Some(r);
            c.request_repaint();
        });
    }
}

/// The question asked, then the answer (or the wait, or why there is none), and what can be
/// done with it.
fn answer(ui: &mut egui::Ui, b: &mut Bubble, out: &mut Out, inner: f32, here: &Here) {
    // Asked on another screen: said, since the head tells the screen shown.
    if let Some(h) = b.asked.as_ref().filter(|h| h.line() != here.line()) {
        ui.label(
            RichText::new(h.line())
                .font(typo::text(11.0))
                .color(palette::TEXT_FAINT),
        );
    }
    ui.add(
        egui::Label::new(
            RichText::new(format!("« {} »", b.ask.question))
                .font(typo::medium(13.0))
                .color(palette::TEXT_SECOND),
        )
        .wrap(),
    );
    match &b.ask.answer {
        None => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0).color(palette::ACCENT_LIGHT));
                ui.label(
                    RichText::new(crate::tr!("L'IA cherche…", "The AI is looking…"))
                        .font(typo::text(13.0))
                        .color(palette::TEXT_SECOND),
                );
            });
        }
        Some(Err(e)) => {
            let why = if e == crate::sync::AUTH_ERROR {
                crate::sync::auth_error_text().to_string()
            } else {
                crate::trf!("Pas de réponse : {e}", "No answer: {e}")
            };
            ui.add(
                egui::Label::new(
                    RichText::new(why)
                        .font(typo::text(13.0))
                        .color(palette::SENT_BACK),
                )
                .wrap(),
            );
        }
        Some(Ok((text, by))) => {
            // What is left for the answer once the rest of the panel is drawn.
            let room = (ui.available_height() - 140.0 - b.field_h).max(80.0);
            egui::ScrollArea::vertical()
                .id_salt("ai-bubble-answer")
                .max_height(room)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(inner - 8.0);
                    super::rich::markdown(ui, text, 13.5, &tone(true));
                });
            ui.horizontal(|ui| {
                let lock = ui
                    .allocate_exact_size(egui::Vec2::splat(12.0), egui::Sense::hover())
                    .0;
                icons::paint(
                    ui.painter(),
                    lock,
                    if b.shared { Icon::People } else { Icon::Lock },
                    palette::TEXT_FAINT,
                );
                let says = if b.shared {
                    crate::trf!(
                        "Réponse de {by} · partagée dans la discussion",
                        "Answer from {by} · shared in the discussion"
                    )
                } else {
                    crate::trf!(
                        "Réponse de {by} · visible par toi seul",
                        "Answer from {by} · seen by you alone"
                    )
                };
                ui.label(
                    RichText::new(says)
                        .font(typo::text(11.5))
                        .color(palette::TEXT_FAINT),
                );
            });
            let project = b.asked.as_ref().and_then(|h| h.project.as_ref()).is_some();
            ui.horizontal_wrapped(|ui| {
                let r = link(
                    ui,
                    crate::tr!("Partager dans la discussion", "Share in the discussion"),
                    true,
                    project && !b.shared,
                );
                let r = if project {
                    r.on_hover_text(crate::tr!(
                        "Envoie la question et la réponse dans la discussion d'équipe du projet.",
                        "Sends the question and the answer to the project's team discussion."
                    ))
                } else {
                    r.on_disabled_hover_text(crate::tr!(
                        "La discussion d'équipe est celle d'un projet : pose la question depuis la page d'un projet pour la partager.",
                        "The team discussion is a project's: ask from a project's page to share it."
                    ))
                };
                out.share = r.clicked();
                if link(ui, crate::tr!("Copier", "Copy"), false, true).clicked() {
                    ui.ctx().copy_text(text.clone());
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here(screen: Screen, place: &str) -> Here {
        Here {
            screen,
            place: place.into(),
            page: None,
            project: None,
        }
    }

    #[test]
    fn every_screen_offers_two_different_questions() {
        for s in Screen::ALL {
            let [a, b] = s.suggestions();
            assert!(!a.is_empty() && !b.is_empty() && a != b, "{s:?}");
        }
    }

    #[test]
    fn the_context_line_names_the_screen_then_what_it_is_about() {
        assert_eq!(here(Screen::Wiki, "orchestra").line(), "Wiki · orchestra");
        assert_eq!(here(Screen::Tasks, " ").line(), "Mes tâches");
    }

    #[test]
    fn the_bubble_moves_left_by_the_discussion_width() {
        let screen = egui::Rect::from_min_size(egui::pos2(300.0, 40.0), egui::vec2(1100.0, 800.0));
        let a = bubble_spot(screen).unwrap();
        assert_eq!(a.size(), egui::Vec2::splat(SIZE));
        assert_eq!(a.right(), screen.right() - GAP);
        assert_eq!(a.bottom(), screen.bottom() - GAP);
        // The discussion takes 360 px on the right: what is left to the screen shrinks.
        let mut beside = screen;
        beside.max.x -= 360.0;
        let b = bubble_spot(beside).unwrap();
        assert_eq!(a.left() - b.left(), 360.0);
        assert_eq!(a.top(), b.top());
        // No room: no bubble.
        let tiny = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 80.0));
        assert!(bubble_spot(tiny).is_none());
    }

    #[test]
    fn the_panel_stands_over_the_bubble_inside_the_screen() {
        let screen = egui::Rect::from_min_size(egui::pos2(300.0, 40.0), egui::vec2(1100.0, 800.0));
        let spot = bubble_spot(screen).unwrap();
        let (corner, h) = panel_anchor(screen, spot);
        assert_eq!(corner.x, spot.right());
        assert!(corner.y < spot.top());
        assert!(corner.y - h >= screen.top());
        assert_eq!(h, PANEL_MAX_H);
        assert_eq!(panel_width(screen), PANEL_W);
        // A narrow screen gets a narrower panel, inside it.
        let narrow = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(330.0, 500.0));
        assert!(panel_width(narrow) <= narrow.width() - 2.0 * GAP);
    }

    #[test]
    fn the_question_tells_the_ai_where_it_was_asked() {
        let mut h = here(Screen::Project, "Orchestra");
        h.page = Some("p1".into());
        let p = prompt("Où en est-on ?", &h, "/code/orchestra");
        assert!(p.contains("Projet · Orchestra"));
        assert!(p.contains("Où en est-on ?"));
        assert!(p.contains("« p1 »"));
        assert!(p.contains("/code/orchestra"));
        assert!(!prompt("?", &here(Screen::Inbox, "x"), "/h").contains("read_page)."));
    }

    #[test]
    fn a_shared_answer_says_the_question_and_fits_what_others_receive() {
        let t = shared_text(" Où ? ", "Ici.", "Claude Code");
        assert!(t.starts_with("**Question à Claude Code** : « Où ? »"));
        assert!(t.ends_with("\n\nIci."));
        let long = shared_text("q", &"x".repeat(9000), "Codex");
        assert_eq!(long.chars().count(), crate::project::RECEIVED_CHAT_MAX);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn the_dot_says_an_answer_waits_only_while_the_panel_is_closed() {
        assert_eq!(bubble_dot(true, true, true), None);
        assert_eq!(bubble_dot(false, false, true), Some(palette::SENT_BACK));
        assert_eq!(bubble_dot(false, true, false), Some(palette::ACCENT_LIGHT));
        assert_eq!(bubble_dot(false, false, false), None);
    }

    use crate::auto::Agent;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct S {
        ready: bool,
        bubble: Bubble,
        here: Here,
        /// What the project's terminal button would do; None: no such button.
        terminal: Option<TermClick>,
        out: Out,
    }

    const ROOM: egui::Vec2 = egui::vec2(900.0, 700.0);

    fn harness(here: Here, terminal: Option<TermClick>) -> Harness<'static, S> {
        let s = S {
            ready: false,
            bubble: Bubble::default(),
            here,
            terminal,
            out: Out::default(),
        };
        let mut h = Harness::builder().with_size(ROOM).build_ui_state(
            |ui, s: &mut S| {
                if !s.ready {
                    crate::app::setup_fonts(ui.ctx());
                    s.ready = true;
                    return;
                }
                let around = Around {
                    ai: Some("Claude Code"),
                    none_plugged: false,
                    searching: false,
                    terminal: &|| s.terminal.clone(),
                };
                let room = egui::Rect::from_min_size(egui::Pos2::ZERO, ROOM);
                let out = s.bubble.show(ui.ctx(), room, &s.here, &around);
                let out = out.expect("room for the bubble");
                if out != Out::default() {
                    s.out = out;
                }
            },
            s,
        );
        h.run_steps(6);
        h
    }

    fn click(h: &mut Harness<'static, S>, name: &str) {
        h.get_by_role_and_label(egui::Role::Button, name).click();
        h.run_steps(24);
    }

    /// Opens the panel with one click on the bubble.
    fn ask(h: &mut Harness<'static, S>) {
        click(h, "Poser une question rapide à l'IA");
        assert!(h.state().bubble.open);
        assert_eq!(h.state().out, Out::default(), "a click only asks");
    }

    fn has(h: &Harness<'static, S>, name: &str) -> bool {
        h.query_by_role_and_label(egui::Role::Button, name).is_some()
    }

    fn write(h: &mut Harness<'static, S>, text: &str) {
        h.get_by_role(egui::Role::MultilineTextInput).focus();
        h.run_steps(3);
        h.get_by_role(egui::Role::MultilineTextInput)
            .type_text(text);
        h.run_steps(3);
    }

    fn project() -> Here {
        Here {
            page: Some("p1".into()),
            project: Some("p1".into()),
            ..here(Screen::Project, "Orchestra")
        }
    }

    #[test]
    fn in_a_code_project_a_click_asks_and_a_button_opens_the_terminal() {
        let open = TermClick::Open(Agent::ClaudeCode, "/code/orchestra".into());
        let mut h = harness(project(), Some(open.clone()));
        ask(&mut h);
        assert!(has(&h, "Ouvrir en grand"));
        click(&mut h, "Terminal");
        assert_eq!(h.state().out.terminal, Some(open));
    }

    #[test]
    fn a_project_without_a_terminal_only_opens_the_question_in_full() {
        let mut h = harness(project(), None);
        ask(&mut h);
        assert!(!has(&h, "Terminal"));
        write(&mut h, "Un thème clair ?");
        click(&mut h, "Ouvrir en grand");
        assert!(h.state().out.big);
        // Kept for the tab, not sent.
        assert_eq!(h.state().bubble.draft, "Un thème clair ?");
        assert_eq!(h.state().out.send, None);
    }

    #[test]
    fn elsewhere_a_click_asks_without_the_project_buttons() {
        for s in Screen::ALL.into_iter().filter(|s| *s != Screen::Project) {
            // A debate is about a project, but isn't its page.
            let place = Here {
                project: (s == Screen::Debates).then(|| "p1".to_string()),
                ..here(s, "Orchestra")
            };
            let mut h = harness(place, Some(TermClick::Hide));
            ask(&mut h);
            assert!(!has(&h, "Terminal") && !has(&h, "Ouvrir en grand"), "{s:?}");
        }
    }

    #[test]
    fn the_field_takes_several_lines_and_enter_sends() {
        let mut h = harness(project(), None);
        ask(&mut h);
        write(&mut h, "Une ligne");
        h.key_press_modifiers(egui::Modifiers::SHIFT, Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().out.send, None);
        write(&mut h, "puis une autre");
        h.key_press(Key::Enter);
        h.run_steps(3);
        let sent = Some("Une ligne\npuis une autre".to_string());
        assert_eq!(h.state().out.send, sent);
        assert_eq!(h.state().bubble.draft, "");
    }

    #[test]
    fn the_field_is_as_tall_as_its_text_up_to_a_limit() {
        let mut h = harness(project(), None);
        ask(&mut h);
        let room = |h: &Harness<'static, S>| h.state().bubble.field_h;
        let two_lines = room(&h);
        assert!((30.0..50.0).contains(&two_lines), "{two_lines}");
        h.state_mut().bubble.draft = "Une\nDeux\nTrois\nQuatre".into();
        h.run_steps(6);
        let four_lines = room(&h);
        assert!(four_lines > two_lines && four_lines < FIELD_MAX_H, "{four_lines}");
        h.state_mut().bubble.draft = "Une\n".repeat(30);
        h.run_steps(6);
        assert_eq!(room(&h), FIELD_MAX_H);
        // And back, once sent.
        h.state_mut().bubble.draft.clear();
        h.run_steps(6);
        assert_eq!(room(&h), two_lines);
    }

    /// A long question under a long answer: the head of the panel stays on screen.
    #[test]
    fn the_panel_stays_in_the_room_whatever_is_written() {
        let mut h = harness(project(), Some(TermClick::Hide));
        ask(&mut h);
        let b = &mut h.state_mut().bubble;
        b.ask.question = "Où en est-on ?".into();
        b.ask.answer = Some(Ok(("Une phrase.\n\n".repeat(80), "Claude Code".into())));
        b.draft = "Une ligne\n".repeat(30);
        h.run_steps(12);
        let spot = bubble_spot(egui::Rect::from_min_size(egui::Pos2::ZERO, ROOM)).unwrap();
        let head = h.get_by_role_and_label(egui::Role::Button, "Fermer").rect();
        let foot = h.get_by_role_and_label(egui::Role::Button, "Terminal").rect();
        assert!(foot.bottom() < spot.top(), "{foot:?}");
        assert!(foot.bottom() - head.top() <= PANEL_MAX_H, "{head:?} {foot:?}");
        assert!(h.query_by_label("Nouvelle question").is_some());
    }
}
