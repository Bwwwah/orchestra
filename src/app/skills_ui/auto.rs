//! « Qui choisit les skills dans … », on the screen Skills (`skills::picker`), and what
//! Orchestra does without being asked in a project on « Automatique » (`skills::auto`): the look
//! at it when the person opens it, off the UI thread, and its message in the inbox, with
//! « Ajouter » or « Annuler ».
//!
//! Only opening a project's page starts it: one received from another member is left alone
//! until then.

use super::clean::text;
use super::suggestions::{Asker, Brought, said_added, taken};
use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::model::InboxMsg;
use crate::skills::ProjectFolder;
use crate::skills::auto::{self, Item, Made, News, State};
use crate::skills::picker::{self, Picker};
use crate::skills::suggest::{self, Kept, Suggestion};
use crate::skills::{github, signals};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// A project counts as opened once its page stayed this long.
const OPEN_FOR: Duration = Duration::from_secs(5);
/// An open project is looked at again after this long: it may have changed much, or the
/// Internet be back.
const LOOK_EVERY: Duration = Duration::from_secs(3600);

/// The look at the project opened, as it goes.
#[derive(Default)]
pub(super) struct Auto {
    /// The project whose page is shown, and since when.
    open: Option<(String, Instant)>,
    /// When each project was last looked at.
    looked: HashMap<String, Instant>,
    running: bool,
    done: Arc<Mutex<Option<Looked>>>,
}

impl Auto {
    pub(super) fn busy(&self) -> bool {
        self.running
    }

    /// Whether the project `open` (its page id) is to be looked at now; asked each frame.
    fn due(&mut self, open: Option<&str>, now: Instant) -> bool {
        let Some(id) = open else {
            self.open = None;
            return false;
        };
        if self.open.as_ref().is_none_or(|(o, _)| o != id) {
            self.open = Some((id.to_string(), now));
        }
        let since = self.open.as_ref().map_or(now, |(_, at)| *at);
        let fresh = |at: &Instant| now.duration_since(*at) < LOOK_EVERY;
        !self.running
            && now.duration_since(since) >= OPEN_FOR
            && !self.looked.get(id).is_some_and(fresh)
    }
}

/// What a look at a project gave.
struct Looked {
    /// The space it is in.
    space: String,
    id: String,
    /// None: nothing to tell now, or the search failed.
    found: Option<Found>,
}

struct Found {
    made: Made,
    /// What the catalog just gave, to be kept; None: it wasn't asked.
    searched: Option<Vec<Kept>>,
    picked: Vec<Suggestion>,
}

/// Skills being switched on by Orchestra.
pub(super) struct Alone {
    made: Made,
    picked: Vec<Suggestion>,
}

/// Looks at `project`: what it is made of, and the skills that suit it if they are to be told.
fn look(
    project: &ProjectFolder,
    template: Option<crate::templates::Template>,
    teams: &[crate::model::Team],
) -> Option<Found> {
    let signals = signals::detect(&project.folder.to_string_lossy(), template);
    // An empty folder says nothing yet: its first look is still to come.
    if signals.languages.is_empty() && !signals.web && signals.template.is_none() {
        return None;
    }
    let made = Made::of(&signals);
    let all = suggest::load();
    if !all.to_tell(&project.id, &made) {
        return None;
    }
    let projects = vec![project.clone()];
    let installed = crate::skills::installed(&projects);
    let mut s = SkillAdd {
        suggested: all,
        ..Default::default()
    };
    s.read(projects, &github::store_dir());
    s.read_spots();
    let taken = taken(&s, &installed, &project.id);
    let searched = if s.suggested.due(&project.id) {
        Some(suggest::look(&signals, teams, &taken).ok()?)
    } else {
        None
    };
    let kept = s.suggested.of(&project.id).found;
    let kept = searched.as_ref().unwrap_or(&kept);
    let known = crate::skills::trust::load();
    let picked = suggest::pick(&signals, teams, &taken, &known, kept);
    Some(Found {
        made,
        searched,
        picked,
    })
}

/// Who chooses the skills of the project shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Who {
    pub(super) now: Picker,
    /// The project is read-only: its settings can't be changed.
    pub(super) locked: bool,
}

/// The card « Qui choisit les skills dans … » of the project `title`, and what the choice made
/// does; the new one when clicked.
pub(super) fn choice(ui: &mut egui::Ui, title: &str, who: Who) -> Option<Picker> {
    let mut chosen = who.now;
    let card = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let name = cut_chars(title, 60);
        let head = crate::trf!(
            "Qui choisit les skills dans « {name} »",
            "Who chooses the skills in « {name} »"
        );
        let head = RichText::new(head)
            .font(typo::title(typo::CARD_TITLE))
            .color(palette::TEXT);
        ui.add(egui::Label::new(head).wrap());
        let items = [
            (Picker::Auto, crate::tr!("Automatique", "Automatic")),
            (Picker::Manual, crate::tr!("Manuel", "Manual")),
        ];
        let pick = |ui: &mut egui::Ui| kit::segmented(ui, &mut chosen, &items).changed();
        let changed = ui.add_enabled_ui(!who.locked, pick).inner;
        let said = match who.now {
            Picker::Auto => crate::tr!(
                "Pour chaque tâche, l'IA prend ceux qui servent parmi les skills allumés ici. Quand tu ouvres ce projet, Orchestra peut en ajouter jusqu'à trois, seulement d'auteurs connus et si le contrôle ne relève rien : un message te le dit, avec « Annuler ». Allumer un skill toi-même vaut accord pour les IA qui travaillent seules, sans outil de plus.",
                "For each task, the AI takes those that help among the skills switched on here. When you open this project, Orchestra may add up to three, only from known authors and if the check finds nothing: a message says so, with « Undo ». Switching a skill on yourself is your consent for the AIs working alone, with no extra tool."
            ),
            Picker::Manual => crate::tr!(
                "Chaque équipe utilise les skills que tu lui donnes. Rien n'est ajouté sans ton clic. Allumer un skill toi-même vaut accord pour les IA qui travaillent seules, sans outil de plus.",
                "Each team uses the skills you give it. Nothing is added without your click. Switching a skill on yourself is your consent for the AIs working alone, with no extra tool."
            ),
        };
        text(ui, said, typo::CAPTION, palette::TEXT_FAINT);
        if who.locked {
            let said = crate::tr!(
                "Ce projet est en lecture seule : décoche-la dans le menu du projet, sous Visibilité, pour changer ce réglage.",
                "This project is read-only: untick it in the project's menu, under Visibility, to change this setting."
            );
            text(ui, said, typo::CAPTION, palette::BLOCKED);
        }
        changed
    };
    let changed = kit::card(ui, card).inner;
    changed.then_some(chosen)
}

/// What the person asked for on a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum NewsAsked {
    Add,
    Undo,
}

/// Under a message about skills: « Ajouter », or what was added with « Annuler ». `busy`: an
/// addition runs.
pub(in crate::app) fn news(ui: &mut egui::Ui, n: &News, busy: bool) -> Option<NewsAsked> {
    match n.state {
        State::Proposed => {
            let label = match n.skills.len() {
                0 => return None,
                1 => crate::tr!("Ajouter", "Add").to_string(),
                k => crate::trf!("Ajouter les {k}", "Add all {k}"),
            };
            let b = ui.add_enabled_ui(!busy, |ui| kit::button(ui, &label, true));
            b.inner.clicked().then_some(NewsAsked::Add)
        }
        State::Added | State::Alone => {
            let on = n.skills.iter().filter(|k| !k.dir.is_empty());
            let on: Vec<String> = on.map(|k| k.name.clone()).collect();
            let said = super::suggestions::done_label(&on);
            kit::done_message(ui, &said).then_some(NewsAsked::Undo)
        }
        State::Undone => {
            let said = crate::tr!(
                "C'est annulé : rien n'est resté dans ce projet, et Orchestra ne le proposera plus ici.",
                "Undone: nothing is left in this project, and it won't be suggested there again."
            );
            text(ui, said, 13.0, palette::TEXT_SECOND);
            None
        }
    }
}

/// Marks in `n` the skills `brought` as added.
fn mark_added(n: &mut News, brought: &[Brought]) {
    for k in &mut n.skills {
        let Some(b) = brought.iter().find(|b| k.is(&b.fetched)) else {
            continue;
        };
        let folder = b.dir.file_name().unwrap_or_default();
        k.dir = folder.to_string_lossy().into_owned();
        k.fresh = b.fresh;
    }
}

/// Removes from `inbox` the unread messages that still propose skills for the project `id`: a
/// new one takes their place. Their ids.
fn drop_former(inbox: &mut Vec<InboxMsg>, id: &str) -> Vec<String> {
    let former = |m: &InboxMsg| {
        let waits = |n: &News| n.state == State::Proposed;
        m.project == id && !m.read && m.skills.as_ref().is_some_and(waits)
    };
    let gone = inbox.iter().filter(|m| former(m)).map(|m| m.id.clone());
    let gone = gone.collect();
    inbox.retain(|m| !former(m));
    gone
}

impl NotesApp {
    /// The choice on the screen Skills, for the project `id`: on « Automatique », it is looked
    /// at again the next time it is opened.
    pub(super) fn choose_picker(&mut self, id: &str, choice: Picker) {
        if !picker::choose(&mut self.ws, id, choice) {
            return;
        }
        self.dirty_since.get_or_insert_with(Instant::now);
        if choice == Picker::Auto {
            self.skill_add.auto.looked.remove(id);
            if let Err(e) = suggest::look_again(id) {
                self.fail(e);
            }
            self.skill_add.suggested = suggest::load();
        }
    }

    /// Who chooses the skills of the project `id`; « Manuel » when it is gone: nothing is to
    /// be added there.
    pub(super) fn skill_picker_of(&self, id: &str) -> Picker {
        let page = self.ws.page(id).and_then(|p| p.project.as_ref());
        page.map_or(Picker::Manual, |pr| pr.skills_picked_by())
    }

    /// What the card « Qui choisit les skills dans … » shows for the project `id`.
    pub(super) fn who_picks(&self, id: &str) -> Option<Who> {
        let pr = self.ws.page(id)?.project.as_ref()?;
        Some(Who {
            now: pr.skills_picked_by(),
            locked: pr.read_only,
        })
    }

    /// Whether skills are being added: nothing else can be meanwhile.
    pub(in crate::app) fn skills_adding(&self) -> bool {
        self.skill_add.busy || self.skill_add.bringing.is_some()
    }

    /// The project whose page, or one under it, is shown.
    fn project_open(&self) -> Option<&str> {
        let current = self
            .current
            .as_deref()
            .filter(|_| self.view == View::Page)?;
        Some(self.ws.project_of(current)?.id.as_str())
    }

    /// Looks at the project opened when it is due, and tells what suits it. Each frame,
    /// whatever the screen.
    pub(in crate::app) fn skill_auto_tick(&mut self, ctx: &egui::Context) {
        // An addition running first: `skills_looked` may start one.
        if !self.skills_adding() {
            let got = self.skill_add.auto.done.lock_or_recover().take();
            if let Some(got) = got {
                self.skill_add.auto.running = false;
                self.skills_looked(ctx, got);
            }
        }
        if self.skill_add.looking.running.is_some() {
            return;
        }
        let automatic = |id: &&str| self.skill_picker_of(id) == Picker::Auto;
        let open = self.project_open().filter(automatic).map(str::to_string);
        let now = Instant::now();
        if self.skill_add.auto.due(open.as_deref(), now) {
            if let Some(id) = open {
                self.skill_add.auto.looked.insert(id.clone(), now);
                self.look_at_opened(ctx, &id);
            }
        } else if open.is_some() {
            ctx.request_repaint_after(OPEN_FOR);
        }
    }

    fn look_at_opened(&mut self, ctx: &egui::Context, id: &str) {
        let project = self.project_folders().into_iter().find(|p| p.id == id);
        let Some(project) = project.filter(|p| p.folder.is_dir()) else {
            return;
        };
        let page = self.ws.page(id).and_then(|p| p.project.as_ref());
        let Some(pr) = page.filter(|pr| pr.status != crate::project::ProjectStatus::Done) else {
            return;
        };
        let (template, teams) = (pr.template, self.ws.teams.clone());
        let space = crate::store::space_id();
        let a = &mut self.skill_add.auto;
        a.running = true;
        let (done, c) = (a.done.clone(), ctx.clone());
        std::thread::spawn(move || {
            let found = look(&project, template, &teams);
            *done.lock_or_recover() = Some(Looked {
                space,
                id: project.id,
                found,
            });
            c.request_repaint();
        });
    }

    /// Keeps what a look gave, then switches on what may be, or proposes it all.
    fn skills_looked(&mut self, ctx: &egui::Context, got: Looked) {
        let Some(found) = got.found else { return };
        // Another space was opened, or the person chose otherwise meanwhile.
        if got.space != crate::store::space_id() || self.skill_picker_of(&got.id) == Picker::Manual
        {
            return;
        }
        let Found {
            made,
            searched,
            picked,
        } = found;
        let id = got.id;
        if let Some(kept) = searched
            && let Err(e) = suggest::keep(&id, kept)
        {
            self.fail(e);
        }
        self.skill_add.suggested = suggest::load();
        if picked.is_empty() {
            self.skills_told(&id, &made, false);
            return;
        }
        let page = self.ws.page(&id).and_then(|p| p.project.as_ref());
        // In a project only to be read, nothing changes without a click.
        let may = page.is_some_and(|pr| !pr.read_only);
        let already = self.skill_add.suggested.of(&id).by_itself.len();
        let chosen = if may {
            auto::to_switch_on(&picked, already)
        } else {
            Vec::new()
        };
        if chosen.is_empty() {
            self.propose_skills(&id, &made, &picked);
            return;
        }
        let wanted = chosen.iter().map(|k| &k.record);
        let wanted = wanted.map(|r| (r.repo.clone(), r.path.clone())).collect();
        // Nothing shown before: only what the check finds clean once fetched is added.
        let asker = Asker::Alone(Alone { made, picked });
        self.fetch_to_add(ctx, &id, wanted, Vec::new(), asker);
    }

    fn skills_told(&mut self, id: &str, made: &Made, sent: bool) {
        if let Err(e) = suggest::told(id, made, sent) {
            self.fail(e);
        }
        self.skill_add.suggested = suggest::load();
    }

    fn propose_skills(&mut self, id: &str, made: &Made, picked: &[Suggestion]) {
        let title = self.ws.page(id).map(|p| p.display_title());
        let (title, text) = auto::proposal(&title.unwrap_or_default(), picked);
        let skills = picked.iter().map(|k| Item::of(&k.record)).collect();
        let state = State::Proposed;
        self.send_skills(id, title, text, News { skills, state });
        self.skills_told(id, made, true);
    }

    fn send_skills(&mut self, id: &str, title: String, text: String, news: News) {
        self.inbox_removed
            .extend(drop_former(&mut self.ws.inbox, id));
        self.ws.push_inbox(InboxMsg {
            id: crate::model::new_id(),
            at: now_ms(),
            kind: auto::KIND.into(),
            project: id.into(),
            title,
            text,
            skills: Some(news),
            ..Default::default()
        });
        self.dirty_since.get_or_insert_with(Instant::now);
    }

    /// Orchestra just switched `brought` on in the project `id`: a message says so.
    pub(super) fn switched_on_alone(&mut self, id: &str, a: Alone, brought: Vec<Brought>) {
        let of = |b: &Brought| {
            let same = |k: &&Suggestion| Item::of(&k.record).is(&b.fetched);
            let s = a.picked.iter().find(same)?.clone();
            Some((s, b.fetched.commit.clone()))
        };
        let told: Vec<(Suggestion, String)> = brought.iter().filter_map(of).collect();
        let title = self.ws.page(id).map(|p| p.display_title());
        let more = a.picked.len() > told.len();
        let (title, text) = auto::switched_on(&title.unwrap_or_default(), &told, more);
        let mut news = News {
            skills: brought.iter().map(|b| Item::of(&b.fetched)).collect(),
            state: State::Alone,
        };
        mark_added(&mut news, &brought);
        self.send_skills(id, title, text, news);
        let names: Vec<String> = brought.into_iter().map(|b| b.fetched.name).collect();
        if let Err(e) = suggest::switched_on(id, &names) {
            self.fail(e);
        }
        self.skills_told(id, &a.made, true);
    }

    /// Does what was `asked` on the message `id` of the inbox.
    pub(in crate::app) fn skills_news_asked(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        asked: NewsAsked,
    ) {
        let msg = self.ws.inbox.iter_mut().find(|m| m.id == id);
        let Some((project, news)) = msg.and_then(|m| {
            m.read = true;
            Some((m.project.clone(), m.skills.clone()?))
        }) else {
            return;
        };
        self.dirty_since.get_or_insert_with(Instant::now);
        match asked {
            NewsAsked::Add if self.skills_adding() => {}
            NewsAsked::Add => {
                let wanted = news.skills.into_iter().map(|k| (k.repo, k.path)).collect();
                let asker = Asker::Message(id.into());
                self.fetch_to_add(ctx, &project, wanted, Vec::new(), asker);
            }
            NewsAsked::Undo => self.undo_news(id, &project, news),
        }
    }

    /// « Ajouter » on the message `id` added `brought`.
    pub(super) fn added_from_message(&mut self, id: &str, brought: &[Brought]) {
        // The message itself says it when it is on the screen.
        if self.view != View::Inbox {
            self.ack(said_added(brought));
        }
        let msg = self.ws.inbox.iter_mut().find(|m| m.id == id);
        if let Some(n) = msg.and_then(|m| m.skills.as_mut()) {
            mark_added(n, brought);
            n.state = State::Added;
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// « Annuler » on the message `id`: its skills leave the `project`. Switched on by
    /// Orchestra, they aren't suggested there any more.
    fn undo_news(&mut self, id: &str, project: &str, mut news: News) {
        let store = github::store_dir();
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let at = |k: &Item| store.join(&k.dir);
        // Another skill may have taken its folder since.
        let still = |k: &&Item| {
            let mut added = self.skill_add.added.iter();
            !k.dir.is_empty() && added.any(|a| a.dir == at(k) && k.is(&a.fetched))
        };
        let on = news.skills.iter().filter(still);
        let mut left: Vec<(PathBuf, bool)> = on.map(|k| (at(k), k.fresh)).collect();
        let done = self.take_back_skills(project, &mut left);
        if done && news.state == State::Alone {
            for k in news.skills.iter().filter(|k| !k.dir.is_empty()) {
                if let Err(e) = suggest::refuse(project, &k.name) {
                    self.fail(e);
                }
            }
            self.skill_add.suggested = suggest::load();
        }
        for k in &mut news.skills {
            if !left.iter().any(|(dir, _)| *dir == store.join(&k.dir)) {
                k.dir.clear();
                k.fresh = false;
            }
        }
        if done {
            news.state = match news.state {
                State::Alone => State::Undone,
                _ => State::Proposed,
            };
        }
        if let Some(m) = self.ws.inbox.iter_mut().find(|m| m.id == id) {
            m.skills = Some(news);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn item(name: &str, dir: &str) -> Item {
        Item {
            name: name.into(),
            repo: "anthropics/skills".into(),
            path: format!("skills/{name}"),
            dir: dir.into(),
            fresh: !dir.is_empty(),
        }
    }

    type State_ = (bool, News, bool, Option<NewsAsked>);

    fn harness(news: News, busy: bool) -> Harness<'static, State_> {
        let mut h = Harness::builder().with_size([700.0, 200.0]).build_ui_state(
            |ui, (ready, n, busy, asked): &mut State_| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                if let Some(a) = super::news(ui, n, *busy) {
                    *asked = Some(a);
                }
            },
            (false, news, busy, None),
        );
        h.run_steps(4);
        h
    }

    fn click(h: &mut Harness<'static, State_>, label: &str) -> Option<NewsAsked> {
        h.get_by_label(label).click();
        h.run_steps(4);
        h.state().3
    }

    #[test]
    fn a_message_adds_its_skills_and_takes_them_back() {
        let mut news = News {
            skills: vec![item("pdf", ""), item("docx", "")],
            state: State::Proposed,
        };
        let mut h = harness(news.clone(), false);
        assert_eq!(click(&mut h, "Ajouter les 2"), Some(NewsAsked::Add));
        let mut h = harness(news.clone(), true);
        assert_eq!(click(&mut h, "Ajouter les 2"), None);
        // Only one could be added.
        news.skills[0].dir = "pdf".into();
        for state in [State::Added, State::Alone] {
            news.state = state;
            let mut h = harness(news.clone(), false);
            h.get_by_label("« pdf » est ajouté et actif dans ce projet.");
            assert_eq!(click(&mut h, "Annuler"), Some(NewsAsked::Undo));
        }
        news.state = State::Undone;
        let h = harness(news, false);
        assert!(h.query_by_label("Annuler").is_none());
        assert!(h.query_by_label("Ajouter les 2").is_none());
        h.get_by_label("C'est annulé : rien n'est resté dans ce projet, et Orchestra ne le proposera plus ici.");
    }

    #[test]
    fn a_new_message_replaces_only_the_one_waiting_for_the_same_project() {
        let msg = |id: &str, project: &str, read, state| InboxMsg {
            id: id.into(),
            project: project.into(),
            read,
            skills: Some(News {
                skills: Vec::new(),
                state,
            }),
            ..Default::default()
        };
        let mut inbox = vec![
            msg("old", "p", false, State::Proposed),
            msg("read", "p", true, State::Proposed),
            msg("alone", "p", false, State::Alone),
            msg("other", "q", false, State::Proposed),
            InboxMsg {
                id: "words".into(),
                project: "p".into(),
                ..Default::default()
            },
        ];
        assert_eq!(drop_former(&mut inbox, "p"), ["old"]);
        let left: Vec<&str> = inbox.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(left, ["read", "alone", "other", "words"]);
    }

    /// Nothing before the page stayed open, then once an hour, whatever is opened in between.
    #[test]
    fn a_project_is_looked_at_once_opened() {
        let mut a = Auto::default();
        let t = Instant::now();
        assert!(!a.due(None, t));
        assert!(!a.due(Some("p"), t));
        assert!(!a.due(Some("p"), t + OPEN_FOR / 2));
        assert!(!a.due(Some("q"), t + OPEN_FOR), "another page");
        assert!(a.due(Some("q"), t + OPEN_FOR * 2));
        a.looked.insert("q".into(), t + OPEN_FOR * 2);
        assert!(!a.due(Some("q"), t + OPEN_FOR * 3));
        assert!(a.due(Some("q"), t + OPEN_FOR * 2 + LOOK_EVERY));
        a.running = true;
        assert!(!a.due(Some("q"), t + OPEN_FOR * 2 + LOOK_EVERY));
    }

    #[test]
    fn the_choice_is_made_and_explained() {
        const MANUAL: &str =
            "Chaque équipe utilise les skills que tu lui donnes. Rien n'est ajouté sans ton clic. Allumer un skill toi-même vaut accord pour les IA qui travaillent seules, sans outil de plus.";
        const RADIO: egui::accesskit::Role = egui::accesskit::Role::RadioButton;
        // Wide, then narrow.
        for width in [700.0, 320.0] {
            let mut h = Harness::builder().with_size([width, 400.0]).build_ui_state(
                |ui, who: &mut Who| {
                    if crate::app::fonts_ready(ui)
                        && let Some(c) = choice(ui, "Site", *who)
                    {
                        who.now = c;
                    }
                },
                Who::default(),
            );
            h.run_steps(4);
            h.get_by_label("Qui choisit les skills dans « Site »");
            assert!(h.query_by_label(MANUAL).is_none());
            for (label, wanted) in [("Manuel", Picker::Manual), ("Automatique", Picker::Auto)] {
                h.get_by_role_and_label(RADIO, label).click();
                h.run_steps(24);
                assert_eq!(h.state().now, wanted);
                assert_eq!(h.query_by_label(MANUAL).is_some(), wanted == Picker::Manual);
            }
            // A read-only project.
            h.state_mut().locked = true;
            h.run_steps(24);
            h.get_by_role_and_label(RADIO, "Manuel").click();
            h.run_steps(24);
            assert_eq!(h.state().now, Picker::Auto);
            h.get_by_label_contains("Ce projet est en lecture seule");
        }
    }
}
