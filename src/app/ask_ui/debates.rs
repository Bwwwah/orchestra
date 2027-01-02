//! « Débats » in « Demander à l'IA »: the second filter of the list holds every debate of the
//! space (`Workspace::debates`), whatever it was started from, and the button to start one
//! without a question. A debate opened has its own screen (debate_ui.rs).

use super::super::debate_ui::{project_of, status_color, turn_line};
use super::*;
use crate::debate::{Debate, Status, TEXT_MAX, start as origin};

/// What the list holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Listed {
    /// « Toutes »: the questions.
    #[default]
    Questions,
    Debates,
}

/// The debates to list: what waits for a decision first, then those going on, then the others,
/// the most recent first. `filter`: only this project's (`NO_PROJECT`: those about none, or
/// about one that is gone).
fn listed<'a>(ws: &'a Workspace, filter: Option<&str>) -> Vec<&'a Debate> {
    let project = |d: &Debate| project_of(d, ws).map_or(NO_PROJECT, |p| p.id.as_str());
    let kept = |d: &&Debate| filter.is_none_or(|f| f == project(d));
    let mut out: Vec<&Debate> = ws.debates.iter().filter(kept).collect();
    out.sort_by_key(|d| {
        let order = match d.status {
            Status::ToDecide => 0,
            Status::Debating => 1,
            Status::Accepted | Status::Dropped => 2,
        };
        (order, std::cmp::Reverse(d.updated))
    });
    out
}

/// « Toutes » and « Débats », with how many of these wait for a decision.
pub(super) fn filters(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) {
    let debates = listed(data.ws, state.listed());
    let waiting = debates.iter().filter(|d| data.ws.awaits_decision(d)).count();
    let n = waiting.to_string();
    let items = [
        kit::Tab {
            value: Listed::Questions,
            label: crate::tr!("Toutes", "All"),
            count: None,
        },
        kit::Tab {
            value: Listed::Debates,
            label: crate::tr!("Débats", "Debates"),
            count: (waiting > 0).then_some(n.as_str()),
        },
    ];
    kit::tabs(ui, &mut state.showing, &items);
}

/// The ways to start a debate, then the debates.
pub(super) fn list(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    let mut act = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(12.0);
        let new = crate::tr!("+ Nouveau débat", "+ New debate");
        let why = crate::tr!(
            "Écris une proposition : deux IA en débattent, puis tu tranches.",
            "Write a proposal: two AIs debate it, then you decide."
        );
        if !data.reader && hinted_button(ui, new, why) {
            state.show(Open::NewDebate);
        }
        let ideas = crate::tr!("Idées", "Ideas");
        let why = crate::tr!(
            "« Idées de fonctionnalités » : la base des idées, chacune peut être débattue.",
            "“Feature ideas”: the base of ideas, each one can be debated."
        );
        if hinted_button(ui, ideas, why) {
            act = Some(Act::Ideas);
        }
    });
    ui.add_space(8.0);
    let debates = listed(data.ws, state.listed());
    if debates.is_empty() {
        let none = crate::tr!("Aucun débat pour l'instant.", "No debate yet.");
        words(ui, none, typo::text(13.0), palette::TEXT_FAINT);
        return act;
    }
    let tab = state.scope.is_some();
    ui.spacing_mut().item_spacing.y = 4.0;
    egui::ScrollArea::vertical()
        .id_salt("ask-debates")
        .auto_shrink([false, false])
        .show_rows(ui, ROW_H, debates.len(), |ui, seen| {
            for d in &debates[seen] {
                let when = chrome::relative_time(d.updated);
                let project = project_of(d, data.ws).filter(|_| !tab);
                let under = match project {
                    Some(p) => format!("{} · {when}", p.display_title()),
                    None => when,
                };
                let foot = if (data.debating)(&d.id) {
                    crate::tr!("Une IA répond…", "An AI is answering…").to_string()
                } else {
                    let said = [Some(d.status.label().to_string()), turn_line(d)];
                    said.into_iter().flatten().collect::<Vec<_>>().join(" · ")
                };
                if row(ui, [&d.subject, &under, &foot], status_color(d.status), false) {
                    act = Some(Act::Debate(d.id.clone()));
                }
            }
        });
    act
}

/// The field of a debate without a question: the proposal, and the project it is about.
pub(super) fn new(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    let scroll = egui::ScrollArea::vertical()
        .id_salt("ask-new-debate")
        .auto_shrink([false, false]);
    scroll.show(ui, |ui| column(ui, |ui| form(ui, state, data))).inner
}

fn form(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    let mut act = None;
    ui.add_space((ui.available_height() * 0.12).clamp(8.0, 100.0));
    let title = crate::tr!("Quelle proposition débattre ?", "Which proposal to debate?");
    words(ui, title, typo::title(22.0), palette::TEXT);
    let what = crate::tr!(
        "Deux IA aux rôles opposés en discutent, une synthèse suit, et tu tranches. Rien n'est demandé aux IA avant que tu lances le premier tour.",
        "Two AIs in opposite roles discuss it, a synthesis follows, and you decide. Nothing is asked of the AIs before you start the first round."
    );
    words(ui, what, typo::text(typo::TEXT), palette::TEXT_SECOND);
    ui.add_space(4.0);
    let key = state.debate_key();
    let project = data.target_of(state, &key);
    let name = data.name(&project).unwrap_or_default();
    let mut draft = state.drafts.remove(&key).unwrap_or_default();
    egui::Frame::new()
        .fill(palette::CARD)
        .stroke(egui::Stroke::new(1.0, palette::AI_BORDER))
        .corner_radius(kit::CARD_ROUND)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let hint = crate::tr!(
                "Écris la proposition… (Entrée pour lancer)",
                "Write the proposal… (Enter to start)"
            );
            let newline = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter);
            let edit = egui::ScrollArea::vertical()
                .id_salt(("debate-field", &key))
                .max_height(FIELD_MAX_H)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut draft)
                            .id_salt(("debate-draft", &key))
                            .hint_text(faces::hint(ui, hint))
                            .font(typo::text(typo::TEXT))
                            .text_color(palette::TEXT)
                            .frame(egui::Frame::NONE)
                            .return_key(newline)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    )
                })
                .inner;
            if std::mem::take(&mut state.focus) {
                edit.request_focus();
            }
            let enter =
                edit.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
            let n = draft.trim().chars().count();
            if n > TEXT_MAX {
                let why = crate::trf!(
                    "Texte trop long : {n} caractères, {TEXT_MAX} au plus.",
                    "Text too long: {n} characters, {TEXT_MAX} at most."
                );
                words(ui, &why, typo::text(typo::CAPTION), palette::DANGER);
            }
            let ready = (1..=TEXT_MAX).contains(&n);
            ui.horizontal_wrapped(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                if state.scope.is_none() {
                    act = project_choice(ui, state, data, &project, &name, &draft);
                }
                if !ready {
                    ui.disable();
                }
                let launch = crate::tr!("Lancer le débat", "Start the debate");
                if (kit::button(ui, launch, true).clicked() || enter) && ready {
                    let text = draft.trim().to_string();
                    act = Some(Act::StartDebate { project: project.clone(), text });
                }
            });
        });
    // Kept until the debate is there (`start_debate`): it may be refused.
    if !draft.is_empty() {
        state.drafts.insert(key, draft);
    }
    let others = crate::tr!(
        "Un débat se lance aussi depuis une réponse de l'IA, une idée, une question de la boîte de réception, une nouvelle tâche, ou avec « /débat » dans la discussion.",
        "A debate also starts from an answer of the AI, an idea, a question of the inbox, a new task, or with “/debate” in the discussion."
    );
    words(ui, others, typo::text(typo::CAPTION), palette::TEXT_FAINT);
    act
}

/// The debate on proposal `text` about `project` (`NO_PROJECT`: none); its id. Err: why not.
/// `reader`: the person only reads this space.
pub(super) fn start(
    ws: &mut Workspace,
    project: &str,
    text: &str,
    reader: bool,
) -> Result<String, String> {
    let pr = ws.page(project).and_then(|p| p.project.as_ref());
    if let Some(why) = proposal::refusal(pr, reader) {
        return Err(why.into());
    }
    origin::from_text(ws, text, project)
}

impl AskUi {
    /// The list on the debates, in place of the conversation in a narrow window.
    pub(super) fn show_debates(&mut self) {
        self.showing = Listed::Debates;
        self.list = true;
    }

    /// The name of the new debate's proposal among the drafts.
    pub(super) fn debate_key(&self) -> String {
        format!("debate-{}", self.new_key())
    }

    /// The list is on the debates.
    pub(in crate::app) fn on_debates(&self) -> bool {
        self.showing == Listed::Debates
    }
}

impl NotesApp {
    /// Every debate of the space: « Demander à l'IA », on its filter « Débats ».
    pub(in crate::app) fn show_debates(&mut self) {
        self.ask.filter = None;
        self.ask.show_debates();
        self.view = View::Ask;
    }

    /// The same, back from a debate about `project`: the filter by project stays when that debate
    /// is among those it lists.
    pub(in crate::app) fn back_to_debates(&mut self, project: &str) {
        let filter = self.ask.filter.take();
        self.show_debates();
        self.ask.filter = filter.filter(|f| f == project);
    }

    /// « Lancer le débat », here or in the tab of project `tab`: the debate, on its screen.
    pub(super) fn start_debate(&mut self, project: &str, text: &str, tab: Option<&str>) {
        let reader = self.reads_only();
        let made = start(&mut self.ws, project, text, reader);
        if made.is_ok() {
            let asker = self.asker(tab);
            let key = asker.debate_key();
            asker.open = Open::New;
            asker.project = None;
            self.ask.drafts.remove(&key);
        }
        self.show_started(made);
    }

    /// « Idées de fonctionnalités »: the base of ideas, made the first time.
    pub(super) fn open_ideas(&mut self, actions: &mut Vec<Action>) {
        let there = origin::ideas_page(&self.ws).map(|p| p.id.clone());
        let id = there.unwrap_or_else(|| {
            self.dirty_since.get_or_insert_with(Instant::now);
            origin::create_ideas(&mut self.ws)
        });
        actions.push(Action::Open(id));
    }
}
