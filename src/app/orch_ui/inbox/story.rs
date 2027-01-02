//! A session in « Activité »: its one line in the list (what it worked on, its AI, its project,
//! how many messages), and its card on the right: its figures, « Voir le rapport », then what
//! happened, hour by hour. A message of it opens whole, with its buttons, and a way back.

use super::*;
use crate::activity::Story;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::model::InboxMsg;

/// The longest text of a message in the story, in characters.
const TEXT_MAX: usize = 220;
/// The hours' column.
const HOUR_W: f32 = 44.0;

/// What a session's line and card say of it.
pub(super) struct Said {
    pub title: String,
    pub ai: String,
    pub project: String,
}

impl Said {
    /// `latest`: its latest message, which names it once its runs are forgotten.
    pub(super) fn of(ws: &crate::model::Workspace, story: Option<&Story>, latest: &InboxMsg) -> Said {
        let page = ws.page(&latest.project);
        Said {
            title: story.map_or_else(|| latest.title.clone(), |s| s.title(ws)),
            ai: story.map(|s| s.last().tool.clone()).unwrap_or_default(),
            project: page.map(|p| p.display_title()).unwrap_or_default(),
        }
    }

    /// Under its title: « Claude Code · Orchestra · 4 messages ».
    pub(super) fn line(&self, messages: usize) -> String {
        let count = match messages {
            1 => crate::tr!("1 message", "1 message").to_string(),
            n => crate::trf!("{n} messages", "{n} messages"),
        };
        let parts = [self.ai.as_str(), self.project.as_str(), count.as_str()];
        let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        parts.join(" · ")
    }
}

/// « Réglé tout seul · 14:05 » for an error seen settled; None: not settled that way.
pub(super) fn settled_alone(m: &InboxMsg) -> Option<String> {
    (m.settled_alone && m.settled_at > 0).then(|| {
        crate::trf!("Réglé tout seul · {}", "Settled by itself · {}", when(m.settled_at, m.at))
    })
}

/// The hour of `at`, with its day when it isn't the day of `beside`.
fn when(at: u64, beside: u64) -> String {
    match auto::local_day(at) == auto::local_day(beside) {
        true => auto::hm(at),
        false => format!("{} · {}", auto::local_day(at), auto::hm(at)),
    }
}

/// The session's figures, name and value, those that say something only.
pub(super) fn figures(story: &Story) -> Vec<(&'static str, String)> {
    let (last, mut v) = (story.last(), vec![]);
    let first = story.runs[0];
    let day = format!("{} · {}", auto::local_day(first.started), auto::hm(first.started));
    v.push((crate::tr!("Début", "Start"), day));
    if story.worked() > 0 {
        v.push((crate::tr!("Durée", "Length"), screen::span(story.worked())));
    }
    if story.turns() > 0 {
        v.push((crate::tr!("Tours", "Turns"), story.turns().to_string()));
    }
    v.push((crate::tr!("Étapes finies", "Steps done"), story.steps_done().len().to_string()));
    let pct: f32 = story.runs.iter().map(|r| r.pct).sum();
    if pct >= 0.5 {
        let share = crate::trf!("{pct:.0} % d'une fenêtre de 5 h", "{pct:.0} % of a 5-hour window");
        v.push((crate::tr!("Abonnement", "Subscription"), share));
    }
    if story.runs.len() > 1 {
        v.push((crate::tr!("Reprises", "Restarts"), (story.runs.len() - 1).to_string()));
    }
    v.push(match last.outcome.as_str() {
        "" => (crate::tr!("État", "State"), crate::tr!("en cours", "running").to_string()),
        why => (crate::tr!("Arrêt", "Stopped"), why.to_string()),
    });
    if !last.branch.is_empty() {
        v.push((crate::tr!("Branche", "Branch"), last.branch.clone()));
    }
    if !last.closed.is_empty() {
        v.push((crate::tr!("Travail", "Work"), last.closed.clone()));
    }
    v
}

/// What happened, oldest first: its hour, its kind in colour, its title, the start of its text,
/// and « Réglé tout seul ». `messages`: newest first, as the list has them. The message clicked.
pub(super) fn told(ui: &mut egui::Ui, inbox: &[InboxMsg], messages: &[usize]) -> Option<usize> {
    let mut clicked = None;
    let mut day = String::new();
    for &i in messages.iter().rev() {
        let m = &inbox[i];
        let today = auto::local_day(m.at);
        if today != day {
            ui.label(
                RichText::new(&today).font(typo::semibold(11.5)).color(palette::TEXT_FAINT),
            );
            day = today;
        }
        if moment(ui, m).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// One message of the story. The whole row is one button.
fn moment(ui: &mut egui::Ui, m: &InboxMsg) -> egui::Response {
    let (color, kind) = screen::kind_look(&m.kind);
    let row = egui::UiBuilder::new().id_salt(("story", &m.id)).sense(egui::Sense::click());
    let words = |ui: &mut egui::Ui, text: RichText| {
        ui.add(egui::Label::new(text).wrap().selectable(false));
    };
    let r = ui.scope_builder(row, |ui| {
        let hovered = ui.response().contains_pointer();
        egui::Frame::new()
            .fill(if hovered { palette::CARD_HOVER } else { Color32::TRANSPARENT })
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(8, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let hour = RichText::new(auto::hm(m.at))
                        .font(typo::code(12.0))
                        .color(palette::TEXT_FAINT);
                    ui.allocate_ui(egui::vec2(HOUR_W, 18.0), |ui| {
                        ui.set_width(HOUR_W);
                        screen::still(ui, hour);
                    });
                    // At the height of the title's first line.
                    let middle = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(egui::vec2(8.0, 18.0), middle, |ui| {
                        kit::status_dot(ui, color, kind);
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let title = RichText::new(&m.title).font(typo::medium(13.5));
                        words(ui, title.color(palette::TEXT));
                        let text = plain_text(split_analysis(&m.text).0);
                        let text = crate::richtext::one_line(&text, TEXT_MAX);
                        if !text.is_empty() && text != m.title.trim() {
                            let text = RichText::new(text).font(typo::text(13.0));
                            words(ui, text.color(palette::TEXT_SECOND));
                        }
                        if let Some(said) = settled_alone(m) {
                            let said = RichText::new(said).font(typo::semibold(typo::CAPTION));
                            words(ui, said.color(palette::DONE));
                        }
                    });
                });
            });
    });
    let named = || egui::WidgetInfo::labeled(egui::Role::Button, true, &m.title);
    r.response.widget_info(named);
    r.response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What the card of a session asks for.
pub(super) enum Asked {
    /// One of its messages, whole.
    Message(usize),
    /// Its project, or its report (a page).
    Page(String),
    /// The messages of it that wait, in « À traiter ».
    Waiting(usize),
    /// Every message of it in the activity, deleted.
    Remove,
}

/// The card of the session whose messages in the activity are `messages` (newest first).
/// `waiting`: the first of those « À traiter », and how many.
pub(super) fn card(
    ui: &mut egui::Ui,
    ws: &crate::model::Workspace,
    messages: &[usize],
    waiting: Option<(usize, usize)>,
    t: &Tone,
) -> Option<Asked> {
    let latest = &ws.inbox[messages[0]];
    let story = Story::of(ws, &latest.session);
    let said = Said::of(ws, story.as_ref(), latest);
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        screen::pill(ui, crate::tr!("Session", "Session"), palette::DONE);
        if !said.ai.is_empty() {
            ui.label(RichText::new(&said.ai).font(typo::text(typo::TEXT)).color(palette::TEXT_SECOND));
        }
        if !said.project.is_empty()
            && super::projects::quiet_link(ui, &said.project, t)
                .on_hover_text(crate::tr!("Ouvrir le projet", "Open the project"))
                .clicked()
        {
            out = Some(Asked::Page(latest.project.clone()));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let hint = crate::tr!("Supprimer les messages de cette session", "Delete this session's messages");
            let again = crate::tr!(
                "Cliquer encore pour supprimer ces messages. Le rapport reste.",
                "Click again to delete these messages. The report stays."
            );
            if delete_asked_twice(ui, &latest.session, t, hint, again) {
                out = Some(Asked::Remove);
            }
        });
    });
    let title = RichText::new(&said.title).font(typo::title(20.0)).color(palette::TEXT);
    ui.add(egui::Label::new(title).wrap().selectable(true));
    if let Some((first, n)) = waiting {
        let s = crate::i18n::plural(n);
        let label = crate::trf!(
            "{n} message{s} de cette session à traiter",
            "{n} message{s} of this session to deal with"
        );
        if super::projects::action_link(ui, &label).clicked() {
            out = Some(Asked::Waiting(first));
        }
    }
    if let Some(s) = &story {
        screen::facts_card(ui, &figures(s));
    }
    // Its runs forgotten, the message of its end still has it.
    let ended = messages.iter().map(|&i| &ws.inbox[i]).find(|m| m.kind == "fin");
    let report = story.as_ref().and_then(Story::report);
    let report = report.or(ended.and_then(|m| m.page.as_deref()));
    if let Some(page) = report.filter(|p| ws.page(p).is_some())
        && kit::button(ui, screen::see_report(), true).clicked()
    {
        out = Some(Asked::Page(page.to_string()));
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(crate::tr!("Déroulé", "What happened"))
            .font(typo::semibold(typo::CAPTION))
            .color(palette::TEXT_FAINT),
    );
    if let Some(i) = told(ui, &ws.inbox, messages) {
        out = Some(Asked::Message(i));
    }
    if let Some(s) = &story {
        let checks: Vec<&str> = s.runs.iter().flat_map(|r| &r.checks).map(String::as_str).collect();
        screen::run_lists(ui, &s.steps_done(), &checks, t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, RunRecord, Workspace};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const AT: u64 = 1_700_000_000_000;
    const MIN: u64 = 60_000;

    fn msg(id: &str, kind: &str, min: u64) -> InboxMsg {
        InboxMsg {
            session: "s".into(),
            project: "p".into(),
            at: AT + min * MIN,
            ..InboxMsg::new(kind, "p", &format!("Titre {id}"), &format!("Texte {id}"))
        }
    }

    /// A session stopped by a limit, then started again.
    fn workspace() -> Workspace {
        let mut page = Page::new("Site", None);
        page.id = "p".into();
        let mut report = Page::new("Rapport", None);
        report.id = "rapport".into();
        let run = |id: &str, goes_on: &str| RunRecord {
            id: id.into(),
            goes_on: goes_on.into(),
            project: "p".into(),
            title: "Site".into(),
            tool: "Claude Code".into(),
            started: AT,
            ended: AT + 30 * MIN,
            turns: 3,
            pct: 4.0,
            steps_done: vec!["Faire le menu".into()],
            outcome: "plus d'étape ouverte".into(),
            report: Some("rapport".into()),
            ..Default::default()
        };
        let mut failed = msg("échec", "erreur", 1);
        failed.settle(AT + 5 * MIN);
        failed.settled_alone = true;
        Workspace {
            pages: vec![page, report],
            runs: vec![run("s", ""), run("s2", "s")],
            inbox: vec![failed, msg("reprise", "info", 3), msg("fin", "fin", 9)],
            ..Default::default()
        }
    }

    #[test]
    fn a_session_says_its_ai_its_project_and_its_messages() {
        let ws = workspace();
        let story = Story::of(&ws, "s").unwrap();
        let said = Said::of(&ws, Some(&story), &ws.inbox[2]);
        assert_eq!(said.title, "Faire le menu");
        assert_eq!(said.line(3), "Claude Code · Site · 3 messages");
        assert_eq!(said.line(1), "Claude Code · Site · 1 message");
        // Its runs forgotten: its latest message names it.
        let said = Said::of(&ws, None, &ws.inbox[2]);
        assert_eq!((said.title.as_str(), said.line(2).as_str()), ("Titre fin", "Site · 2 messages"));
        let figures = figures(&story);
        let value = |name: &str| figures.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_str());
        assert_eq!(value("Durée"), Some("1 h 00"));
        assert_eq!((value("Tours"), value("Reprises")), (Some("6"), Some("1")));
        assert_eq!((value("Étapes finies"), value("Branche")), (Some("1"), None));
        assert_eq!(value("Abonnement"), Some("8 % d'une fenêtre de 5 h"));
    }

    #[test]
    fn an_error_says_it_was_settled_alone_and_when() {
        let ws = workspace();
        let said = settled_alone(&ws.inbox[0]).unwrap();
        assert_eq!(said, format!("Réglé tout seul · {}", auto::hm(AT + 5 * MIN)));
        let mut late = ws.inbox[0].clone();
        late.settled_at = AT + 3 * 86_400_000;
        assert!(settled_alone(&late).unwrap().contains(&auto::local_day(late.settled_at)));
        // By the person: nothing is claimed.
        late.settle(AT);
        assert_eq!(settled_alone(&late), None);
    }

    #[test]
    fn the_card_tells_the_messages_in_order_and_opens_them() {
        let t = tone(true);
        let ws = workspace();
        let mut h = Harness::builder().with_size([640.0, 900.0]).build_ui_state(
            move |ui, (ready, out): &mut (bool, Option<String>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                match card(ui, &ws, &[2, 1, 0], Some((0, 1)), &t) {
                    Some(Asked::Message(i)) => *out = Some(format!("message {i}")),
                    Some(Asked::Page(p)) => *out = Some(p),
                    Some(Asked::Waiting(i)) => *out = Some(format!("attend {i}")),
                    Some(Asked::Remove) => *out = Some("supprimer".into()),
                    None => {}
                }
            },
            (false, None),
        );
        h.run_steps(3);
        let top = |h: &Harness<'_, _>, label: &str| h.get_by_label(label).rect().top();
        assert!(top(&h, "Titre échec") < top(&h, "Titre reprise"));
        assert!(top(&h, "Titre reprise") < top(&h, "Titre fin"));
        for (label, asked) in [
            ("Titre échec", "message 0"),
            ("Voir le rapport", "rapport"),
            ("1 message de cette session à traiter", "attend 0"),
            ("Site", "p"),
        ] {
            h.get_by_label(label).click();
            h.run_steps(24);
            assert_eq!(h.state().1.as_deref(), Some(asked));
        }
    }
}
