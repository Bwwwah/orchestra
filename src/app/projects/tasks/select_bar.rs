//! The bar of the tasks selected in « Par tâche » (task_select.rs), at the bottom of the
//! screen, beside the AI bubble: their team, their AI, their priority, the trash, a session.
//! A change is made to all of them at once and said with one « Annuler » (team_steps.rs). A
//! task that can no longer change (an AI took it, it was sent back, it waits for the merge) is
//! left as it is, and the message says so.

use super::*;
use crate::app::parts::kit::{self, menu::show};
use crate::app::parts::BALL_ROOM;
use crate::app::style::{palette, typo};

/// Under the bar, as under the AI bubble, which is as high as it.
const BOTTOM: f32 = 22.0;
const BUBBLE: f32 = crate::app::ai_bubble::SIZE;
/// Between the bar and what is over it.
const ABOVE: f32 = 12.0;
/// Below this width, the buttons go on several lines.
const ONE_LINE: f32 = 700.0;

/// What a click on the bar asks.
enum Pick {
    Team(Option<String>),
    Ai(Option<crate::auto::Agent>),
    Priority(StepPriority),
    Trash,
    /// A session on this task.
    Launch(String),
    /// These tasks, one after the other.
    Queue(Vec<String>),
    Close,
}

/// Why a task selected is left as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Left {
    Taken,
    SentBack,
    Merge,
    Done,
    /// Its AI is another member's to choose.
    Theirs,
}

impl Left {
    const ALL: [Left; 5] = [Left::Taken, Left::SentBack, Left::Merge, Left::Done, Left::Theirs];

    fn said(self, n: usize) -> String {
        match (self, n) {
            (Left::Taken, 1) => crate::tr!("1 prise par une IA", "1 taken by an AI").into(),
            (Left::Taken, _) => crate::trf!("{n} prises par une IA", "{n} taken by an AI"),
            (Left::SentBack, 1) => crate::tr!("1 renvoyée", "1 sent back").into(),
            (Left::SentBack, _) => crate::trf!("{n} renvoyées", "{n} sent back"),
            (Left::Merge, _) => crate::trf!("{n} en attente de fusion", "{n} waiting for the merge"),
            (Left::Done, 1) => crate::tr!("1 finie", "1 finished").into(),
            (Left::Done, _) => crate::trf!("{n} finies", "{n} finished"),
            (Left::Theirs, 1) => {
                crate::tr!("1 confiée à un autre membre", "1 given to another member").into()
            }
            (Left::Theirs, _) => {
                crate::trf!("{n} confiées à un autre membre", "{n} given to another member")
            }
        }
    }
}

/// Why nothing of `s` changes with the others now. None: it can.
fn fixed(sessions: &[StepSession], s: &Step) -> Option<Left> {
    if s.status == StepStatus::Done {
        Some(Left::Done)
    } else if at_work(sessions, s).is_some() {
        Some(Left::Taken)
    } else if s.awaiting_merge() {
        Some(Left::Merge)
    } else {
        s.sent_back.as_ref().map(|_| Left::SentBack)
    }
}

/// The tasks of `ids` that can change, and why each of the others is left. `ai`: for the person
/// `me` to choose their AI.
fn sort(
    pr: &Project,
    sessions: &[StepSession],
    ids: &[String],
    ai: Option<&str>,
) -> (Vec<String>, Vec<Left>) {
    let (mut free, mut left) = (vec![], vec![]);
    for s in pr.steps.iter().filter(|s| ids.contains(&s.id)) {
        let theirs = ai.is_some_and(|me| s.ai_reserved_from(me)).then_some(Left::Theirs);
        match fixed(sessions, s).or(theirs) {
            Some(why) => left.push(why),
            None => free.push(s.id.clone()),
        }
    }
    (free, left)
}

/// « Laissées telles quelles : 1 prise par une IA, 2 renvoyées. »; empty when none is.
fn left_line(left: &[Left]) -> String {
    let count = |w: Left| left.iter().filter(|x| **x == w).count();
    let each = Left::ALL.into_iter().filter(|w| count(*w) > 0);
    let each = each.map(|w| w.said(count(w))).collect::<Vec<_>>().join(", ");
    match left.len() {
        0 => String::new(),
        1 => crate::trf!("Laissée telle quelle : {each}.", "Left as it is: {each}."),
        _ => crate::trf!("Laissées telles quelles : {each}.", "Left as they are: {each}."),
    }
}

/// `done`, then why the others were left; « Rien n'a changé. » when all of them were.
fn message(done: String, n: usize, left: &[Left]) -> String {
    let done = if n == 0 { crate::tr!("Rien n'a changé.", "Nothing changed.").into() } else { done };
    format!("{done} {}", left_line(left)).trim_end().to_string()
}

/// Tasks changed together: each as it was, and as the change left it.
#[derive(Clone)]
pub(in crate::app::projects) struct Batch(Vec<(Step, Step)>);

impl Batch {
    pub(in crate::app::projects) fn len(&self) -> usize {
        self.0.len()
    }

    fn undoable(pr: &Project, sessions: &[StepSession], left: &Step) -> bool {
        let s = pr.steps.iter().find(|s| s.id == left.id);
        s.is_some_and(|s| s.same_choices(left) && fixed(sessions, s).is_none())
    }

    /// How many were changed again, or can't change any more: `undo` leaves them.
    pub(in crate::app::projects) fn changed_since(
        &self,
        pr: &Project,
        sessions: &[StepSession],
    ) -> usize {
        self.0.iter().filter(|(_, left)| !Self::undoable(pr, sessions, left)).count()
    }

    pub(in crate::app::projects) fn undo(&self, pr: &mut Project, sessions: &[StepSession]) {
        for (was, left) in &self.0 {
            if Self::undoable(pr, sessions, left) {
                pr.put_back_choices(was, left);
            }
        }
    }
}

/// Makes the change `make` of the tasks `ids` that can (`sort`). What to undo (None: none of
/// them could), how many changed, and why the others were left.
fn change(
    pr: &mut Project,
    c: (&[StepSession], &str, &[crate::model::Team]),
    ids: &[String],
    ai: bool,
    make: impl FnOnce(&[String]) -> Vec<Change>,
) -> (Option<Batch>, usize, Vec<Left>) {
    let (sessions, me, teams) = c;
    let (free, left) = sort(pr, sessions, ids, ai.then_some(me));
    let steps = |pr: &Project| -> Vec<Step> {
        pr.steps.iter().filter(|s| free.contains(&s.id)).cloned().collect()
    };
    let was = steps(pr);
    for ch in make(&free) {
        apply(pr, ch, me, teams);
    }
    let batch = Batch(was.into_iter().zip(steps(pr)).collect());
    let n = free.len();
    ((n > 0).then_some(batch), n, left)
}

/// The tasks of `ids` « Lancer » sends off, in the project's order: a task alone when it can
/// start now; several join the launch queue, where one that waits for another team keeps its
/// turn. Else why none can.
fn to_launch(c: &Ctx, pr: &Project, folder: &str, ids: &[String]) -> Result<Vec<String>, String> {
    let mut why = None;
    let mut ready = vec![];
    for s in pr.steps.iter().filter(|s| ids.contains(&s.id)) {
        if !menu::session_offered(c, s) {
            continue;
        }
        let block = if let Some(why) = by_hand_why(s, c.teams) {
            Some(why)
        } else if ids.len() > 1 {
            menu::session_missing(c, s, folder)
        } else {
            menu::session_block(c, s, folder)
        };
        match block {
            None => ready.push(s.id.clone()),
            Some(block) => why = why.or(Some(block)),
        }
    }
    if !ready.is_empty() {
        return Ok(ready);
    }
    Err(why.unwrap_or_else(|| {
        crate::tr!(
            "Aucune de ces tâches n'est libre pour une session.",
            "None of these tasks is free for a session."
        )
        .into()
    }))
}

/// The frame of the bar of the tasks selected, over the bottom of the screen, as wide as `room`
/// less the AI bubble's place. `add` is given its width. Returns the height it takes.
pub(in crate::app) fn bar_frame(
    ui: &egui::Ui,
    id: egui::Id,
    room: egui::Rangef,
    add: impl FnOnce(&mut egui::Ui, f32),
) -> f32 {
    let seen = ui.clip_rect();
    let x = room.min.max(seen.left());
    let w = (room.max.min(seen.right() - BALL_ROOM) - x).max(200.0);
    let area = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .fixed_pos(egui::pos2(x, seen.bottom() - BOTTOM))
        .show(ui.ctx(), |ui| {
            let frame = egui::Frame::new()
                .fill(palette::AI_ROW)
                .stroke(egui::Stroke::new(1.0, palette::SELECT_BORDER))
                .corner_radius(kit::CARD_ROUND)
                .inner_margin(egui::Margin::symmetric(14, 9));
            frame.show(ui, |ui| {
                ui.set_width(w - 30.0);
                ui.spacing_mut().item_spacing = egui::Vec2::splat(8.0);
                add(ui, w);
            });
        });
    area.response.rect.height()
}

/// « 3 tâches choisies », at the start of the bar.
pub(in crate::app) fn chosen_count(ui: &mut egui::Ui, n: usize) {
    let said = match n {
        1 => crate::tr!("1 tâche choisie", "1 task chosen").to_string(),
        n => crate::trf!("{n} tâches choisies", "{n} tasks chosen"),
    };
    let said = RichText::new(said).font(typo::semibold(typo::TEXT));
    ui.label(said.color(palette::TEXT));
}

/// « Lancer », or « Lancer les 3 ».
pub(in crate::app) fn launch_label(n: usize) -> String {
    match n {
        1 => crate::tr!("Lancer", "Start").to_string(),
        _ => crate::trf!("Lancer les {n}", "Start the {n}"),
    }
}

/// The bar, while tasks are selected in the project of `cx`. Returns the height it takes at the
/// bottom of the screen, 0 without it.
pub(in crate::app::projects) fn select_bar(ui: &mut egui::Ui, cx: &mut Cx) -> f32 {
    let page_id = cx.page_id;
    let on = task_select::load(ui.ctx(), page_id).filter(|s| !s.ids.is_empty());
    let Some(mut selection) = on else {
        return 0.0;
    };
    // Gone since the cards were drawn.
    selection.keep(cx.pr);
    let ids: Vec<String> = selection.ids.iter().cloned().collect();
    let c = Ctx::of(cx);
    let ready = c.autonomous.then(|| to_launch(&c, cx.pr, cx.pr.folder.trim(), &ids));
    let (free, left) = sort(cx.pr, c.sessions, &ids, None);

    let mut picked = None;
    let id = egui::Id::unique(("task-select-bar", page_id));
    let h = bar_frame(ui, id, ui.max_rect().x_range(), |ui, w| {
        let mut buttons = |ui: &mut egui::Ui| {
            picked = bar_buttons(ui, c.teams, &free, &left, ids.len(), ready.as_ref());
        };
        if w < ONE_LINE {
            chosen_count(ui, ids.len());
            ui.horizontal_wrapped(buttons);
            return;
        }
        // As high as its buttons from the start: the count is centred on them.
        let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
        let row = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(size, row, |ui| {
            chosen_count(ui, ids.len());
            // Pushed to the right: as wide as they were at the last pass.
            let key = egui::Id::unique(("task-select-bar-buttons", page_id));
            let wide: f32 = ui.data(|d| d.get_temp(key)).unwrap_or_default();
            ui.add_space((ui.available_width() - wide).max(0.0));
            let start = ui.cursor().left();
            buttons(ui);
            let got = ui.min_rect().right() - start;
            if (got - wide).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(key, got));
                ui.ctx().request_discard("the selection bar's buttons moved");
            }
        });
    });
    // The page already keeps the room of the AI bubble at its end: a bar as high needs no more
    // for the last card to be scrolled over it.
    ui.add_space((h - BUBBLE).max(0.0));
    let over = h + ABOVE;

    let ctx = ui.ctx().clone();
    match picked {
        None => {}
        Some(Pick::Close) => task_select::store(&ctx, page_id, None),
        Some(Pick::Launch(id)) => {
            selection.ids.remove(&id);
            task_select::store(&ctx, page_id, Some(selection));
            cx.actions.push(Action::LaunchStep(page_id.to_string(), id));
        }
        Some(Pick::Queue(tasks)) => {
            let left = ids.len() - tasks.len();
            selection.ids.retain(|id| !tasks.contains(id));
            task_select::store(&ctx, page_id, Some(selection));
            cx.actions.push(Action::QueueTasks(page_id.to_string(), tasks, left));
        }
        Some(Pick::Trash) => {
            let n = free.len();
            let said = match n {
                1 => crate::tr!("1 tâche est à la corbeille.", "1 task is in the trash.").into(),
                _ => crate::trf!("{n} tâches sont à la corbeille.", "{n} tasks are in the trash."),
            };
            let said = message(said, n, &left);
            cx.actions.push(Action::TrashSelected(page_id.to_string(), free, said));
        }
        Some(pick) => {
            let who = (cx.step_sessions.as_slice(), cx.team.me.as_str(), cx.teams.as_slice());
            let (batch, said) = change_all(cx.pr, who, &ids, pick);
            team_steps::note_batch(&ctx, page_id, batch, said);
        }
    }
    over
}

/// Gives the tasks `ids` the team, the AI or the priority picked: what to undo, and what to say.
fn change_all(
    pr: &mut Project,
    c: (&[StepSession], &str, &[crate::model::Team]),
    ids: &[String],
    pick: Pick,
) -> (Option<Batch>, String) {
    match pick {
        Pick::Team(team) => {
            let name = c.2.iter().find(|t| Some(&t.id) == team.as_ref()).map(|t| t.name.as_str());
            let (batch, n, left) = change(pr, c, ids, false, |ids| {
                ids.iter().map(|id| Change::Team(id.clone(), team.clone())).collect()
            });
            let said = match (name, n) {
                (Some(t), 1) => crate::trf!("1 tâche passe à l'équipe {t}.", "1 task goes to the {t} team."),
                (Some(t), _) => crate::trf!("{n} tâches passent à l'équipe {t}.", "{n} tasks go to the {t} team."),
                (None, 1) => crate::tr!("1 tâche n'a plus d'équipe.", "1 task no longer has a team.").into(),
                (None, _) => crate::trf!("{n} tâches n'ont plus d'équipe.", "{n} tasks no longer have a team."),
            };
            (batch, message(said, n, &left))
        }
        Pick::Ai(ai) => {
            let (batch, n, left) = change(pr, c, ids, true, |ids| {
                vec![Change::Assign(ids.to_vec(), ai, String::new())]
            });
            let said = match (ai.map(|a| a.label()), n) {
                (Some(a), 1) => crate::trf!("1 tâche est confiée à {a}.", "1 task is given to {a}."),
                (Some(a), _) => crate::trf!("{n} tâches sont confiées à {a}.", "{n} tasks are given to {a}."),
                (None, 1) => crate::tr!("1 tâche est ouverte à toutes les IA.", "1 task is open to any AI.").into(),
                (None, _) => crate::trf!("{n} tâches sont ouvertes à toutes les IA.", "{n} tasks are open to any AI."),
            };
            (batch, message(said, n, &left))
        }
        Pick::Priority(p) => {
            let (batch, n, left) = change(pr, c, ids, false, |ids| {
                vec![Change::Priority(ids.to_vec(), p)]
            });
            let p = p.label().to_lowercase();
            let said = match n {
                1 => crate::trf!("1 tâche passe en priorité {p}.", "1 task now has {p} priority."),
                _ => crate::trf!("{n} tâches passent en priorité {p}.", "{n} tasks now have {p} priority."),
            };
            (batch, message(said, n, &left))
        }
        Pick::Trash | Pick::Launch(_) | Pick::Queue(_) | Pick::Close => (None, String::new()),
    }
}

/// The buttons of the bar for `n` tasks: those `free` to change, and why the others are `left`.
/// `ready`: the tasks « Lancer » sends off, else why it is greyed out (None: no button, in a
/// project without autonomous sessions).
fn bar_buttons(
    ui: &mut egui::Ui,
    teams: &[crate::model::Team],
    free: &[String],
    left: &[Left],
    n: usize,
    ready: Option<&Result<Vec<String>, String>>,
) -> Option<Pick> {
    let mut picked = None;
    if !teams.is_empty() {
        let r = kit::button(ui, crate::tr!("Équipe", "Team"), false);
        let team = show(&r, |m| menu::team_choices(m, teams, None));
        picked = picked.or(team.and_then(|r| r.inner).map(Pick::Team));
    }
    let r = kit::button(ui, crate::tr!("IA", "AI"), false);
    let ai = show(&r, menu::ai_choices);
    picked = picked.or(ai.and_then(|r| r.inner).map(Pick::Ai));

    let r = kit::button(ui, crate::tr!("Priorité", "Priority"), false);
    let priority = show(&r, |m| menu::priority_choices(m, None));
    picked = picked.or(priority.and_then(|r| r.inner).map(Pick::Priority));

    let r = kit::button(ui, crate::tr!("Corbeille", "Trash"), false);
    let gone = show(&r, |m| {
        if free.is_empty() {
            m.note(&left_line(left));
            return false;
        }
        m.ask(&menu::trash_question(free.len()), menu::trash_label(), true)
    });
    if gone.is_some_and(|r| r.inner) {
        picked = Some(Pick::Trash);
    }

    if let Some(ready) = ready {
        // Those that can't start stay chosen, and the button says it.
        let label = match ready {
            Ok(go) if go.len() < n => {
                let go = go.len();
                crate::trf!("Lancer {go} sur {n}", "Start {go} of {n}")
            }
            _ => launch_label(n),
        };
        let r = ui.add_enabled_ui(ready.is_ok(), |ui| kit::button(ui, &label, true)).inner;
        let r = match ready {
            Err(why) => r.on_disabled_hover_text(why),
            Ok(_) if n == 1 => r.on_hover_text(crate::tr!(
                "Une IA travaille sur cette tâche seule, avec les réglages de ce projet.",
                "An AI works on this task alone, with this project's settings."
            )),
            Ok(_) => r.on_hover_text(crate::tr!(
                "Elles partent l'une après l'autre, dans l'ordre du projet : la suivante démarre quand le travail de la précédente est fusionné.",
                "They start one after the other, in the project's order: the next one starts once the work of the one before is merged."
            )),
        };
        if let (true, Ok(tasks)) = (r.clicked(), ready) {
            picked = Some(match &tasks[..] {
                [one] if n == 1 => Pick::Launch(one.clone()),
                _ => Pick::Queue(tasks.clone()),
            });
        }
    }
    if kit::button(ui, crate::tr!("Fermer", "Close"), false).clicked() {
        picked = Some(Pick::Close);
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto::Agent;

    /// « a » to « f »: free, taken by an AI, sent back, waiting for the merge, finished, and
    /// another member's.
    fn project() -> (Project, Vec<String>, Vec<StepSession>) {
        let mut pr = Project::default();
        let ids: Vec<String> = ["a", "b", "c", "d", "e", "f"].map(|t| pr.add_step(t, "moi")).into();
        pr.steps[2].sent_back = Some(Default::default());
        pr.set_step_team(&ids[3], Some(crate::teams::MERGE));
        pr.set_step_status(&ids[4], StepStatus::Done);
        pr.steps[5].assignee = "bob".into();
        let taken = StepSession { step: ids[1].clone(), ..Default::default() };
        (pr, ids, vec![taken])
    }

    /// The titles of the steps for which `is` holds.
    fn titles(pr: &Project, is: impl Fn(&Step) -> bool) -> String {
        pr.steps.iter().filter(|s| is(s)).map(|s| s.title.as_str()).collect()
    }

    #[test]
    fn what_can_t_change_any_more_is_left_and_said() {
        let teams = crate::teams::defaults();
        let (mut pr, ids, sessions) = project();
        let before = pr.steps.clone();
        let who = (&sessions[..], "me", &teams[..]);
        let high = Pick::Priority(StepPriority::High);
        let (batch, said) = change_all(&mut pr, who, &ids, high);
        assert_eq!(titles(&pr, |s| s.priority == StepPriority::High), "af");
        assert_eq!(
            said,
            "2 tâches passent en priorité haute. Laissées telles quelles : 1 prise par une IA, \
             1 renvoyée, 1 en attente de fusion, 1 finie."
        );
        batch.unwrap().undo(&mut pr, &sessions);
        assert!(pr.steps.iter().zip(&before).all(|(s, was)| s.same_choices(was)));

        // The AI of another member's task is theirs.
        let (_, said) = change_all(&mut pr, who, &ids, Pick::Ai(Some(Agent::Codex)));
        assert_eq!(titles(&pr, |s| s.agent == Some(Agent::Codex)), "a");
        assert!(said.starts_with("1 tâche est confiée à Codex."), "{said}");
        assert!(said.ends_with("1 confiée à un autre membre."), "{said}");
    }

    /// Another member's task, or one an AI has, stays behind.
    #[test]
    fn the_button_says_how_many_really_start() {
        use egui_kittest::kittest::Queryable;
        let all = vec!["a", "b", "c"];
        for (goes, label) in [
            (all.clone(), "Lancer les 3"),
            (all[..2].to_vec(), "Lancer 2 sur 3"),
            (all[..1].to_vec(), "Lancer 1 sur 3"),
        ] {
            let ready = Ok(goes.into_iter().map(str::to_string).collect());
            let mut h = egui_kittest::Harness::new_ui(move |ui| {
                if crate::app::fonts_ready(ui) {
                    ui.horizontal(|ui| bar_buttons(ui, &[], &[], &[], 3, Some(&ready)));
                }
            });
            h.run_steps(3);
            h.get_by_label(label);
        }
    }

    #[test]
    fn nothing_to_undo_when_none_can_change() {
        let teams = crate::teams::defaults();
        let (mut pr, ids, sessions) = project();
        let team = Pick::Team(Some("tests".into()));
        let who = (&sessions[..], "me", &teams[..]);
        let (batch, said) = change_all(&mut pr, who, &ids[1..2], team);
        assert!(batch.is_none());
        assert_eq!(said, "Rien n'a changé. Laissée telle quelle : 1 prise par une IA.");
    }

    #[test]
    fn undo_gives_back_the_ai_its_model_and_the_priority() {
        let teams = crate::teams::defaults();
        let (mut pr, ids, _) = project();
        pr.set_step_agent(&ids[0], Some(Agent::ClaudeCode));
        pr.steps[0].model = "opus".into();
        let who = (&[][..], "me", &teams[..]);
        let (batch, _) = change_all(&mut pr, who, &ids[..2], Pick::Ai(None));
        let batch = batch.unwrap();
        assert_eq!((pr.steps[0].agent, pr.steps[0].model.as_str()), (None, ""));
        // Changed again since: only that one is left.
        pr.set_step_priority(&ids[1], StepPriority::Low);
        assert_eq!((batch.changed_since(&pr, &[]), batch.len()), (1, 2));
        batch.undo(&mut pr, &[]);
        assert_eq!(pr.steps[0].agent, Some(Agent::ClaudeCode));
        assert_eq!(pr.steps[0].model, "opus");
        assert_eq!(pr.steps[1].priority, StepPriority::Low);
    }
}
