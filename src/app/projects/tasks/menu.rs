//! The menus of the tasks (`kit::menu`): the one of a task, the same on
//! its card, its row and its line in a team's card, and the one of the tasks ticked.

use super::*;
use crate::app::icons::Icon;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit::menu::{self, Item, Menu};

/// What a task's menu asked for, done once its screen is drawn.
#[derive(Default)]
pub(in crate::app::projects) struct Picked {
    /// The task whose details to open.
    pub(in crate::app::projects) open: Option<String>,
    changes: Vec<Change>,
    actions: Vec<Action>,
}

impl Picked {
    /// The team asked for a task of `pr`, for the screens that say it with « Annuler ». Left
    /// out when the task waits for its merge: `apply` says who may take it out of there.
    pub(in crate::app::projects) fn take_team(
        &mut self,
        pr: &Project,
    ) -> Option<(String, Option<String>)> {
        let merges = |id: &str| pr.steps.iter().any(|s| s.id == id && s.awaiting_merge());
        let i = self
            .changes
            .iter()
            .position(|c| matches!(c, Change::Team(id, _) if !merges(id)))?;
        match self.changes.remove(i) {
            Change::Team(id, team) => Some((id, team)),
            _ => None,
        }
    }
}

/// The rows of task `s`, whose neighbours are `ids` (its column, its theme or its team, in the
/// order shown). True when its details are asked for.
#[allow(clippy::too_many_arguments)]
pub(super) fn rows(
    m: &mut Menu,
    c: &Ctx,
    s: &Step,
    ids: &[String],
    folder: &str,
    actions: &mut Vec<Action>,
    changes: &mut Vec<Change>,
) -> bool {
    let one = || vec![s.id.clone()];
    let open = s.status != StepStatus::Done;
    let details = Item::new(crate::tr!("Ouvrir le détail", "Open the details")).icon(Icon::Page);
    let asked = m.item(details);
    if s.mockups.is_some() {
        let label = if s.awaiting_choice() {
            crate::tr!("Choisir la maquette", "Choose the mockup")
        } else {
            crate::tr!("Voir les maquettes", "See the mockups")
        };
        if m.item(Item::new(label).icon(Icon::Board)) {
            actions.push(Action::ShowMockups(c.page_id.to_string(), s.id.clone()));
        }
    }
    launch_row(m, c, s, folder, actions);
    own_rows(m, c, s, folder);
    split_row(m, c, s, actions);
    m.separator();
    if let Some(st) = state_rows(m, Some(s.status)) {
        changes.push(Change::Status(one(), st));
    }
    if open {
        let locked = team_locked(c.sessions, s);
        if let Some(team) = team_rows(m, c.teams, Some(s.team_id.as_deref()), locked.as_deref()) {
            changes.push(Change::Team(s.id.clone(), team));
        }
        if let Some(p) = priority_rows(m, Some(s.priority)) {
            changes.push(Change::Priority(one(), p));
        }
    }
    m.separator();
    if let Some(i) = ids.iter().position(|x| *x == s.id).filter(|_| open && ids.len() > 1) {
        let mut go = |before: Option<&str>| {
            changes.extend(board::dropped(&s.id, s.status, s.status, ids, before));
        };
        if m.item(Item::new(crate::tr!("Monter", "Move up")).enabled(i > 0)) {
            go(Some(&ids[i - 1]));
        }
        if m.item(Item::new(crate::tr!("Descendre", "Move down")).enabled(i + 1 < ids.len())) {
            go(ids.get(i + 2).map(String::as_str));
        }
    }
    m.separator();
    if trash_row(m, 1) {
        changes.push(Change::Remove(one()));
    }
    asked
}

/// The first message of an AI the person opens on task `s`.
fn task_prompt(project: &str, s: &Step) -> String {
    let mut text = crate::trf!("Fais cette tâche : {}", "Do this task: {}", s.title.trim());
    if !s.description.trim().is_empty() {
        text.push_str("\n\n");
        text.push_str(s.description.trim());
    }
    text.push_str("\n\n");
    text.push_str(&crate::trf!(
        "Une fois la tâche finie et vérifiée, marque-la terminée avec l'outil update_step d'Orchestra (projet {project}, étape {}).",
        "Once the task is finished and checked, set it done with Orchestra's update_step tool (project {project}, step {}).",
        s.id
    ));
    text
}

/// The AIs added by hand, on this task: the command is confirmed each time.
fn own_rows(m: &mut Menu, c: &Ctx, s: &Step, folder: &str) {
    let at_work = c.sessions.iter().any(|x| x.step == s.id);
    if c.ro || c.own_ais.is_empty() || folder.is_empty() || at_work || s.status == StepStatus::Done {
        return;
    }
    let row = Item::new(crate::tr!("Ouvrir une autre IA", "Open another AI")).icon(Icon::Code);
    m.sub(row, |m| {
        for ai in c.own_ais {
            let go = crate::tr!("Lancer", "Run");
            if m.confirm(Item::new(&ai.name), &ai.question(true), go) {
                let task = task_prompt(c.page_id, s);
                crate::app::term_ui::request_own(m.ctx(), ai, folder, Some(&task));
            }
        }
    });
}

/// « Lancer une session » on this task alone, greyed out with why when it can't. Nothing when
/// a session is on it already, when its AI is someone else's to choose, or when only its merge
/// is left.
fn launch_row(m: &mut Menu, c: &Ctx, s: &Step, folder: &str, actions: &mut Vec<Action>) {
    if !session_offered(c, s) {
        return;
    }
    let waits = c.waits(s);
    if let Some((agent, model)) = crate::team_ai::by_hand(s, c.teams) {
        let why = waits.as_deref().or_else(|| folder.is_empty().then(|| LaunchBlock::NoFolder.why()));
        let label = crate::trf!("Ouvrir {} sur cette tâche", "Open {} on this task", agent.label());
        let row = Item::new(&label)
            .icon(Icon::Sparkle)
            .help(why.unwrap_or(crate::tr!(
                "Cette IA ne travaille pas seule : elle s'ouvre dans le terminal, dans le dossier du projet, avec la tâche comme premier message.",
                "This AI doesn't work alone: it opens in the terminal, in the project's folder, with the task as its first message."
            )))
            .enabled(why.is_none());
        if m.item(row) {
            let task = task_prompt(c.page_id, s);
            crate::app::term_ui::request_ai(m.ctx(), agent, folder, &model, &task);
        }
        return;
    }
    let why = session_block(c, s, folder);
    let why = why.as_deref();
    let planned = c.planned_line(s);
    let row = Item::new(crate::tr!("Lancer une session", "Start a session"))
        .icon(Icon::Sparkle)
        .help(why.or(planned.as_deref()).unwrap_or(crate::tr!(
            "Une IA travaille sur cette tâche seule, avec les réglages de ce projet.",
            "An AI works on this task alone, with this project's settings."
        )))
        .enabled(why.is_none());
    if m.item(row) {
        actions.push(Action::LaunchStep(c.page_id.to_string(), s.id.clone()));
    }
}

/// Whether a session on `s` alone makes sense: open, not only waiting for its merge or for the
/// choice of a mockup, without a session already, and its AI isn't someone else's to choose.
pub(super) fn session_offered(c: &Ctx, s: &Step) -> bool {
    !c.ro
        && c.autonomous
        && s.status != StepStatus::Done
        && !s.awaiting_merge()
        && !s.awaiting_choice()
        && !s.ai_reserved_from(c.me)
        && !(c.running && s.status == StepStatus::Doing)
        && !c.sessions.iter().any(|x| x.step == s.id)
}

/// Why that session can't start now (None: it can).
pub(super) fn session_block(c: &Ctx, s: &Step, folder: &str) -> Option<String> {
    c.waits(s).or_else(|| session_missing(c, s, folder))
}

/// What a session on `s` lacks, whether or not its turn has come.
pub(super) fn session_missing(c: &Ctx, s: &Step, folder: &str) -> Option<String> {
    let held = s.held_by_other_computer(&crate::store::computer_id(), crate::model::now_ms());
    step_launch_block(c.can_launch, !folder.is_empty(), held).map(str::to_string)
}

/// « Découper avec l'IA »: sub-tasks are proposed at the top of the tab, nothing changes before
/// the person accepts them. Greyed out with why when it can't be done now. Nothing for a task
/// at work, finished, waiting for its merge or already split, nor in a space without teams.
fn split_row(m: &mut Menu, c: &Ctx, s: &Step, actions: &mut Vec<Action>) {
    if c.ro || c.teams.is_empty() || !s.can_split() || c.sessions.iter().any(|x| x.step == s.id) {
        return;
    }
    let why = if c.splitting.contains(&s.id) {
        Some(crate::tr!(
            "L'IA s'en occupe déjà : regarde en haut de l'onglet Tâches.",
            "The AI is already on it: look at the top of the Tasks tab."
        ))
    } else if s.sent_back.is_some() {
        // Splitting it would lose the refusal and its reason.
        Some(crate::tr!(
            "Cette tâche a été renvoyée : elle se corrige d'abord.",
            "This task was sent back: it is to be fixed first."
        ))
    } else {
        c.no_split.as_deref()
    };
    let row = Item::new(crate::tr!("Découper avec l'IA", "Split with the AI"))
        .icon(Icon::BulletList)
        .help(why.unwrap_or(crate::tr!(
            "L'IA propose une sous-tâche par équipe. Rien ne change avant ton accord.",
            "The AI proposes a sub-task per team. Nothing changes before you agree."
        )))
        .enabled(why.is_none());
    if m.item(row) {
        actions.push(Action::SplitStep(c.page_id.to_string(), s.id.clone()));
    }
}

/// « État »: the three states, `now` ticked (None: several tasks). The one picked, unless it
/// is `now`.
fn state_rows(m: &mut Menu, now: Option<StepStatus>) -> Option<StepStatus> {
    let row = Item::new(crate::tr!("État", "State"))
        .icon(Icon::TodoList)
        .value(now.map_or("", StepStatus::label));
    m.sub(row, |m| {
        let mut picked = None;
        for st in StepStatus::ALL {
            if pick(m, Item::new(st.label()), now.map(|n| n == st)) {
                picked = Some(st);
            }
        }
        picked
    })
    .flatten()
}

/// « Équipe »: none or one of `teams`, `now` ticked (None: several tasks). Greyed out when it is
/// `locked`, with why. Nothing in a space without teams.
fn team_rows(
    m: &mut Menu,
    teams: &[crate::model::Team],
    now: Option<Option<&str>>,
    locked: Option<&str>,
) -> Option<Option<String>> {
    if teams.is_empty() {
        return None;
    }
    let none = crate::tr!("Aucune", "None");
    let name = match now {
        None => "",
        Some(Some(crate::teams::MERGE)) => crate::tr!("Fusion", "Merge"),
        Some(id) => teams
            .iter()
            .find(|t| Some(t.id.as_str()) == id)
            .map_or(none, |t| t.name.as_str()),
    };
    let row = Item::new(crate::tr!("Équipe", "Team"))
        .icon(Icon::People)
        .value(name)
        .help(locked.unwrap_or_default())
        .enabled(locked.is_none());
    m.sub(row, |m| team_choices(m, teams, now)).flatten()
}

/// None or one of `teams`, `now` ticked (None: several tasks).
pub(super) fn team_choices(
    m: &mut Menu,
    teams: &[crate::model::Team],
    now: Option<Option<&str>>,
) -> Option<Option<String>> {
    let mut picked = None;
    if pick(m, Item::new(crate::tr!("Aucune", "None")), now.map(|n| n.is_none())) {
        picked = Some(None);
    }
    for t in teams {
        let row = Item::new(&t.name).dot(NavTeam::of(t).color);
        if pick(m, row, now.map(|n| n == Some(t.id.as_str()))) {
            picked = Some(Some(t.id.clone()));
        }
    }
    picked
}

/// « Priorité », `now` ticked (None: several tasks).
fn priority_rows(m: &mut Menu, now: Option<StepPriority>) -> Option<StepPriority> {
    let row = Item::new(crate::tr!("Priorité", "Priority"))
        .icon(Icon::Sliders)
        .value(now.map_or("", |p| p.label()));
    m.sub(row, |m| priority_choices(m, now)).flatten()
}

/// The priorities, `now` ticked (None: several tasks).
pub(super) fn priority_choices(m: &mut Menu, now: Option<StepPriority>) -> Option<StepPriority> {
    let mut picked = None;
    for p in StepPriority::ALL {
        if pick(m, Item::new(p.label()), now.map(|n| n == p)) {
            picked = Some(p);
        }
    }
    picked
}

/// Any AI (Some(None)), or one of those that can work alone.
pub(in crate::app) fn ai_choices(m: &mut Menu) -> Option<Option<crate::auto::Agent>> {
    let any = m.item(Item::new(crate::tr!("N'importe quelle IA", "Any AI")));
    let mut picked = any.then_some(None);
    for a in crate::auto::Agent::ALL.into_iter().filter(|a| a.ready()) {
        if m.item(Item::new(a.label())) {
            picked = Some(Some(a));
        }
    }
    picked
}

/// A choice, `on` or not; a plain row when there is no current one (None: several tasks, which
/// may differ). False when the one picked is the current one.
fn pick(m: &mut Menu, row: Item, on: Option<bool>) -> bool {
    match on {
        Some(on) => m.choice(row, on) && !on,
        None => m.item(row),
    }
}

/// « Mettre à la corbeille » for `n` tasks, confirmed first.
fn trash_row(m: &mut Menu, n: usize) -> bool {
    let label = trash_label();
    m.confirm(Item::new(label).icon(Icon::Trash).danger(), &trash_question(n), label)
}

pub(super) fn trash_label() -> &'static str {
    crate::tr!("Mettre à la corbeille", "Move to trash")
}

/// What is asked before `n` tasks go to the trash.
pub(super) fn trash_question(n: usize) -> String {
    if n == 1 {
        crate::tr!(
            "Mettre cette tâche à la corbeille ? Tu pourras la restaurer pendant 30 jours.",
            "Move this task to the trash? You can restore it for 30 days."
        )
        .to_string()
    } else {
        crate::trf!(
            "Mettre ces {n} tâches à la corbeille ? Tu pourras les restaurer pendant 30 jours.",
            "Move these {n} tasks to the trash? You can restore them for 30 days."
        )
    }
}

/// The rows of the tasks ticked, `ids`; `branches`: the folder's branch, the others here and
/// those only on the remote. True when they go to the trash.
pub(super) fn ticked_rows(
    m: &mut Menu,
    ids: &[String],
    teams: &[crate::model::Team],
    branches: Option<&(String, Vec<String>, Vec<String>)>,
    changes: &mut Vec<Change>,
) -> bool {
    if let Some(st) = state_rows(m, None) {
        changes.push(Change::Status(ids.to_vec(), st));
    }
    if let Some(team) = team_rows(m, teams, None, None) {
        changes.extend(ids.iter().map(|id| Change::Team(id.clone(), team.clone())));
    }
    let ai = m.sub(Item::new(crate::tr!("IA", "AI")).icon(Icon::Sparkle), ai_choices);
    if let Some(a) = ai.flatten() {
        changes.push(Change::Assign(ids.to_vec(), a, String::new()));
    }
    if let Some(p) = priority_rows(m, None) {
        changes.push(Change::Priority(ids.to_vec(), p));
    }
    if let Some((current, local, remote)) = branches {
        m.sub(Item::new(crate::tr!("Branche", "Branch")).icon(Icon::Code), |m| {
            let folders = crate::trf!("Celle du dossier ({current})", "The folder's ({current})");
            if m.item(Item::new(&folders)) {
                changes.push(Change::Branch(ids.to_vec(), String::new()));
            }
            m.separator();
            for b in local.iter().chain(remote) {
                if m.item(Item::new(b)) {
                    changes.push(Change::Branch(ids.to_vec(), b.clone()));
                }
            }
        });
    }
    m.separator();
    let gone = trash_row(m, ids.len());
    if gone {
        changes.push(Change::Remove(ids.to_vec()));
    }
    gone
}

/// The menu of task `s` of the project of `cx`, shown in `popup`, for the screens other than
/// the Tasks card: what it asks goes in `out`, for `apply_picked`.
pub(in crate::app::projects) fn step_menu(
    popup: egui::Popup<'_>,
    cx: &Cx,
    s: &Step,
    ids: &[String],
    out: &mut Picked,
) {
    let folder = cx.pr.folder.trim();
    let open = menu::show_in(popup, |m| {
        // Only for the menu that is open: it goes through all the tasks.
        let c = Ctx::of(cx);
        rows(m, &c, s, ids, folder, &mut out.actions, &mut out.changes)
    });
    if open.is_some_and(|r| r.inner) {
        out.open = Some(s.id.clone());
    }
}

/// Does what `step_menu` was asked, but for the details to open.
pub(in crate::app::projects) fn apply_picked(cx: &mut Cx, picked: Picked) {
    let me = cx.team.me.clone();
    commit(cx.pr, cx.page_id, picked.changes, &me, &cx.teams, cx.actions);
    cx.actions.extend(picked.actions);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Tested {
        pr: Project,
        teams: Vec<crate::model::Team>,
        /// The tasks ticked; empty: the menu is the second task's.
        ticked: Vec<String>,
        sessions: Vec<StepSession>,
        splitting: Vec<String>,
        own_ais: Vec<crate::own_ai::OwnAi>,
        no_split: Option<String>,
        opened: bool,
        gone: bool,
        actions: Vec<Action>,
        fonts: bool,
    }

    fn click(h: &mut Harness<'static, Tested>, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    fn seen(h: &Harness<'static, Tested>, label: &str) -> bool {
        h.query_by_label(label).is_some()
    }

    fn titles(h: &Harness<'static, Tested>) -> String {
        h.state().pr.steps.iter().map(|s| s.title.as_str()).collect()
    }

    /// Three tasks, A, B and C, and the menu open under « Plus »: B's, or that of the tasks
    /// ticked by `change`.
    fn opened(change: impl FnOnce(&mut Tested)) -> Harness<'static, Tested> {
        let mut pr = Project::new("/tmp");
        for title in ["A", "B", "C"] {
            pr.add_step(title, "moi");
        }
        let mut s = Tested {
            pr,
            teams: crate::teams::defaults(),
            ticked: vec![],
            sessions: vec![],
            splitting: vec![],
            own_ais: vec![],
            no_split: None,
            opened: false,
            gone: false,
            actions: vec![],
            fonts: false,
        };
        change(&mut s);
        let mut h = Harness::builder().with_size([600.0, 700.0]).build_ui_state(
            |ui, s: &mut Tested| {
                if !s.fonts {
                    crate::app::setup_fonts(ui.ctx());
                    s.fonts = true;
                    return;
                }
                let more = ui.button("Plus");
                let t = crate::app::tone(true);
                let mut changes = vec![];
                if s.ticked.is_empty() {
                    let c = Ctx {
                        away: HashSet::new(),
                        page_id: "p",
                        t: &t,
                        ro: false,
                        me: "",
                        running: false,
                        can_launch: true,
                        autonomous: true,
                        sessions: &s.sessions,
                        runs: &[],
                        teams: &s.teams,
                        planned: &[],
                        skills: None,
                        own_ais: &s.own_ais,
                        waiting: waiting(&s.pr, &s.teams),
                        splitting: s.splitting.clone(),
                        no_split: s.no_split.clone(),
                    };
                    let ids: Vec<String> = s.pr.steps.iter().map(|s| s.id.clone()).collect();
                    let step = s.pr.steps.iter().find(|s| s.title == "B").unwrap();
                    let r = menu::show(&more, |m| {
                        rows(m, &c, step, &ids, "/tmp", &mut s.actions, &mut changes)
                    });
                    s.opened |= r.is_some_and(|r| r.inner);
                } else {
                    let branches = ("main".to_string(), vec!["dev".to_string()], vec![]);
                    let r = menu::show(&more, |m| {
                        ticked_rows(m, &s.ticked, &s.teams, Some(&branches), &mut changes)
                    });
                    s.gone |= r.is_some_and(|r| r.inner);
                }
                commit(&mut s.pr, "p", changes, "", &s.teams, &mut s.actions);
            },
            s,
        );
        h.run();
        click(&mut h, "Plus");
        h
    }

    /// The rows in the mockup's order, the trash last.
    #[test]
    fn a_task_has_the_mockups_rows() {
        let mut h = opened(|_| {});
        let tops: Vec<f32> = [
            "Ouvrir le détail",
            "Lancer une session",
            "Découper avec l'IA",
            "État : À faire",
            "Équipe : Aucune",
            "Priorité : Normale",
            "Monter",
            "Descendre",
            "Mettre à la corbeille",
        ]
        .iter()
        .map(|l| h.get_by_label(l).rect().top())
        .collect();
        assert!(tops.is_sorted_by(|a, b| a < b), "{tops:?}");
        click(&mut h, "Ouvrir le détail");
        assert!(h.state().opened);
        click(&mut h, "Plus");
        click(&mut h, "Lancer une session");
        assert!(matches!(&h.state().actions[..], [Action::LaunchStep(p, _)] if p == "p"));
    }

    /// A team whose only AI can't work alone: opened by the person, on the task.
    #[test]
    fn a_task_of_opencode_opens_in_the_terminal() {
        let mut h = opened(|s| {
            let mut team = crate::teams::defaults().remove(1);
            team.members.clear();
            team.add_ai("opencode");
            let b = s.pr.steps.iter_mut().find(|s| s.title == "B").unwrap();
            b.team_id = Some(team.id.clone());
            s.teams = vec![team];
        });
        assert!(!seen(&h, "Lancer une session"));
        click(&mut h, "Ouvrir OpenCode sur cette tâche");
        let asked = crate::app::term_ui::asked(&h.ctx).unwrap();
        assert!(asked.cmd.unwrap().starts_with("opencode --prompt "));
    }

    /// An AI added by hand runs on a task only once its command is confirmed.
    #[test]
    fn an_ai_added_by_hand_is_confirmed_before_it_runs() {
        let own = crate::own_ai::OwnAi {
            id: "a".into(),
            name: "Mon IA".into(),
            command: "monia".into(),
            one_run: "monia run {consigne}".into(),
            ..Default::default()
        };
        let asked = |h: &Harness<'static, Tested>| crate::app::term_ui::asked(&h.ctx);
        let mut h = opened(|s| s.own_ais = vec![own]);
        click(&mut h, "Ouvrir une autre IA");
        click(&mut h, "Mon IA");
        assert!(asked(&h).is_none(), "not confirmed yet");
        click(&mut h, "Lancer");
        let r = asked(&h).unwrap();
        assert!(r.once && r.cwd == "/tmp");
        assert!(r.cmd.unwrap().starts_with("monia run "));
        assert!(!seen(&opened(|_| {}), "Ouvrir une autre IA"));
    }

    #[test]
    fn a_task_changes_from_its_menu() {
        let mut h = opened(|_| {});
        let b = |h: &Harness<'static, Tested>| {
            h.state().pr.steps.iter().find(|s| s.title == "B").unwrap().clone()
        };
        click(&mut h, "Priorité : Normale");
        click(&mut h, "Haute");
        assert_eq!(b(&h).priority, StepPriority::High);
        let team = h.state().teams[1].clone();
        click(&mut h, "Plus");
        click(&mut h, "Équipe : Aucune");
        click(&mut h, &team.name);
        assert_eq!(b(&h).team_id, Some(team.id));
        click(&mut h, "Plus");
        click(&mut h, "État : À faire");
        click(&mut h, "En cours");
        assert_eq!(b(&h).status, StepStatus::Doing);
    }

    #[test]
    fn a_task_moves_among_its_neighbours() {
        let mut h = opened(|_| {});
        click(&mut h, "Monter");
        assert_eq!(titles(&h), "BAC");
        click(&mut h, "Plus");
        click(&mut h, "Monter");
        assert_eq!(titles(&h), "BAC", "already the first");
        click(&mut h, "Descendre");
        assert_eq!(titles(&h), "ABC");
        click(&mut h, "Plus");
        click(&mut h, "Descendre");
        assert_eq!(titles(&h), "ACB");
    }

    /// Nothing goes to the trash on one click.
    #[test]
    fn the_trash_is_confirmed() {
        let mut h = opened(|_| {});
        click(&mut h, "Mettre à la corbeille");
        h.get_by_label_contains("pendant 30 jours");
        assert!(h.state().actions.is_empty());
        click(&mut h, "Mettre à la corbeille");
        let b = h.state().pr.steps[1].id.clone();
        assert!(matches!(&h.state().actions[..], [Action::TrashSteps(_, ids)] if *ids == [b]));
    }

    /// No second session on a task, and none on one that only waits for its merge.
    #[test]
    fn a_session_starts_only_on_a_free_task() {
        let h = opened(|s| {
            let step = s.pr.steps[1].id.clone();
            s.sessions.push(StepSession { step, ..Default::default() });
        });
        assert!(!seen(&h, "Lancer une session"));
        let h = opened(|s| {
            let id = s.pr.steps[1].id.clone();
            s.pr.set_step_team(&id, Some(crate::teams::MERGE));
        });
        assert!(seen(&h, "Équipe : Fusion") && !seen(&h, "Lancer une session"));
    }

    /// « Découper avec l'IA » only on a task nobody has started, greyed out with why.
    #[test]
    fn a_task_is_split_only_when_it_can_be() {
        const ROW: &str = "Découper avec l'IA";
        let mut h = opened(|_| {});
        click(&mut h, ROW);
        let b = h.state().pr.steps[1].id.clone();
        assert!(matches!(&h.state().actions[..], [Action::SplitStep(p, s)] if p == "p" && *s == b));
        assert_eq!(h.state().pr.steps.len(), 3, "nothing changes yet");

        let absent: [fn(&mut Tested); 6] = [
            |s| s.teams.clear(),
            |s| s.pr.steps[1].status = StepStatus::Doing,
            |s| s.pr.steps[1].status = StepStatus::Done,
            |s| s.pr.steps[1].team_id = Some(crate::teams::MERGE.into()),
            |s| {
                let (id, g) = (s.pr.steps[1].id.clone(), s.pr.add_group("Demande", None));
                assert!(s.pr.set_step_group(&id, Some(&g), &[]));
            },
            |s| {
                let step = s.pr.steps[1].id.clone();
                s.sessions.push(StepSession { step, ..Default::default() });
            },
        ];
        for (i, change) in absent.into_iter().enumerate() {
            assert!(!seen(&opened(change), ROW), "case {i}");
        }
        let greyed: [fn(&mut Tested); 3] = [
            |s| s.no_split = Some("Aucune IA disponible".into()),
            |s| s.splitting.push(s.pr.steps[1].id.clone()),
            |s| s.pr.steps[1].sent_back = Some(Default::default()),
        ];
        for (i, change) in greyed.into_iter().enumerate() {
            let mut h = opened(change);
            click(&mut h, ROW);
            assert!(h.state().actions.is_empty(), "case {i}");
        }
        // Why, on hover.
        let mut h = opened(greyed[0]);
        h.get_by_label(ROW).hover();
        h.run_steps(60);
        h.get_by_label_contains("Aucune IA disponible");
    }

    /// The team doesn't change under an AI at work: the row is there, greyed out.
    #[test]
    fn a_task_an_ai_is_at_work_on_keeps_its_team() {
        for busy in [true, false] {
            let mut h = opened(|s| {
                let step = s.pr.steps[usize::from(busy)].id.clone();
                s.sessions.push(StepSession { step, ..Default::default() });
            });
            click(&mut h, "Équipe : Aucune");
            let team = h.state().teams[0].name.clone();
            assert_eq!(seen(&h, &team), !busy, "the submenu opens, busy: {busy}");
        }
    }

    /// A sub-task whose turn hasn't come: the row is there, greyed out.
    #[test]
    fn a_session_waits_for_the_sub_tasks_before() {
        let relay = |done: bool| {
            opened(move |s| {
                let ids: Vec<String> = s.pr.steps.iter().map(|s| s.id.clone()).collect();
                let g = s.pr.add_group("Demande", None);
                s.pr.set_step_team(&ids[0], Some("design"));
                assert!(s.pr.set_step_group(&ids[0], Some(&g), &[]));
                assert!(s.pr.set_step_group(&ids[1], Some(&g), &ids[..1]));
                let says = waiting(&s.pr, &s.teams);
                assert_eq!(says.len(), 1);
                assert_eq!(says[0].1, "Cette tâche attend Design.");
                if done {
                    s.pr.finish_step(&ids[0]);
                }
            })
        };
        for (done, starts) in [(false, 0), (true, 1)] {
            let mut h = relay(done);
            click(&mut h, "Lancer une session");
            assert_eq!(h.state().actions.len(), starts, "Design finished: {done}");
        }
    }

    #[test]
    fn the_tasks_ticked_change_together() {
        let mut h = opened(|s| s.ticked = s.pr.steps[..2].iter().map(|s| s.id.clone()).collect());
        for row in ["État", "Équipe", "IA", "Priorité", "Branche", "Mettre à la corbeille"] {
            assert!(seen(&h, row), "{row}");
        }
        let of = |h: &Harness<'static, Tested>, f: fn(&Step) -> bool| {
            h.state().pr.steps.iter().map(f).collect::<Vec<_>>()
        };
        click(&mut h, "Priorité");
        click(&mut h, "Basse");
        assert_eq!(of(&h, |s| s.priority == StepPriority::Low), [true, true, false]);
        click(&mut h, "Plus");
        click(&mut h, "Équipe");
        let team = h.state().teams[0].name.clone();
        click(&mut h, &team);
        assert_eq!(of(&h, |s| s.team_id.is_some()), [true, true, false]);
        click(&mut h, "Plus");
        click(&mut h, "Branche");
        click(&mut h, "dev");
        assert_eq!(of(&h, |s| s.branch == "dev"), [true, true, false]);
        click(&mut h, "Plus");
        click(&mut h, "Mettre à la corbeille");
        assert!(!h.state().gone);
        click(&mut h, "Mettre à la corbeille");
        assert!(h.state().gone);
        assert!(matches!(&h.state().actions[..], [Action::TrashSteps(_, ids)] if ids.len() == 2));
    }
}
