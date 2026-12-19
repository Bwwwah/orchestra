//! Settings › AI › Skills: the skills of this computer and of Orchestra, adding one (GitHub,
//! a folder, the skills.sh catalog, packs), switching it on for all projects or one, making it
//! usable in autonomous sessions, updating and removing it. The rows and controls come from
//! `settings`.

use super::settings::{Look, button, cancel_button, dropdown, field, named, row};
use super::*;

mod list;

/// Settings › Skills: how often the skill folders are read again while shown.
const SKILLS_REFRESH_SECS: u64 = 10;
/// Settings › Skills: the skills of the AIs shown before « Show all ».
const SKILLS_SHOWN: usize = 8;
/// Settings › Skills: how long what a project is made of is kept before it is read again.
const SIGNALS_SECS: u64 = 300;

/// At the left of the greyed switch of a skill an AI reads from its own folder: who manages
/// it, and the project it is in when it isn't for all projects.
fn managed_by(s: &crate::skills::Skill) -> String {
    let agents = s
        .agents
        .iter()
        .map(|a| a.label())
        .collect::<Vec<_>>()
        .join(", ");
    match &s.scope {
        crate::skills::Scope::Global => {
            crate::trf!("géré par {agents}", "managed by {agents}")
        }
        crate::skills::Scope::Project { title, .. } => {
            let title = cut_chars(title, 24);
            crate::trf!(
                "géré par {agents} · projet « {title} »",
                "managed by {agents} · project « {title} »"
            )
        }
    }
}

/// The AIs that read a skill, and who put it there when it's not the person.
fn skill_where(s: &crate::skills::Skill) -> String {
    use crate::skills::Origin;
    let mut out = s
        .agents
        .iter()
        .map(|a| a.label())
        .collect::<Vec<_>>()
        .join(" · ");
    match s.origin {
        Origin::Installed => {}
        Origin::BuiltIn => out.push_str(crate::tr!(" · fourni avec l'IA", " · shipped with the AI")),
        Origin::Synced => out.push_str(crate::tr!(
            " · depuis votre compte Claude",
            " · from your Claude account"
        )),
    }
    out
}

/// « utilisé 3 fois en 60 jours »: a skill's uses in the sessions read (`sessions::skill_uses`).
fn skill_uses_line(n: u32) -> String {
    let days = crate::sessions::MAX_AGE_DAYS;
    match n {
        0 => crate::trf!("pas utilisé en {days} jours", "not used in {days} days"),
        1 => crate::trf!("utilisé 1 fois en {days} jours", "used once in {days} days"),
        _ => crate::trf!("utilisé {n} fois en {days} jours", "used {n} times in {days} days"),
    }
}

/// A skill's uses, under where it stands; `project`: only its project's sessions counted.
fn skill_uses_label(ui: &mut egui::Ui, n: u32, project: bool, t: &Tone) {
    let days = crate::sessions::MAX_AGE_DAYS;
    let whose = if project {
        crate::tr!("les sessions de ce projet", "this project's sessions")
    } else {
        crate::tr!("toutes les sessions", "all the sessions")
    };
    ui.label(
        RichText::new(skill_uses_line(n))
            .size(super::style::SMALL)
            .color(t.tertiary),
    )
    .on_hover_text(crate::trf!(
        "Compté par son nom dans {whose} de Claude Code et de Codex sur cet ordinateur, des {days} derniers jours : chaque fois que l'IA l'a chargé ou que vous l'avez demandé (/nom) dans Claude Code, chaque fois que Codex a ouvert ses instructions. Les sessions de Copilot et de Gemini ne sont pas comptées.",
        "Counted by its name in {whose} of Claude Code and Codex on this computer, over the last {days} days: each time the AI loaded it or you asked for it (/name) in Claude Code, each time Codex opened its instructions. Copilot and Gemini sessions are not counted."
    ));
}

/// Settings › AI › Skills: the GitHub address typed, the fetch (or the copy of a folder)
/// running off the UI thread and what the last one gave.
#[derive(Default)]
pub(super) struct SkillAdd {
    url: String,
    busy: bool,
    /// Where the running or last addition comes from: its spinner and its result are shown
    /// there.
    from: AddFrom,
    done: std::sync::Arc<
        std::sync::Mutex<Option<Result<crate::skills::github::Pending, String>>>,
    >,
    /// The skills fetched or copied, shown with their files and what they can run until the
    /// person installs them or not. Dropping it removes the staged copies.
    pending: Option<crate::skills::github::Pending>,
    /// The skills of `pending` whose detail (files, what they run, the scan) is open, by index.
    details_open: std::collections::HashSet<usize>,
    /// All the skills of `pending` are shown, not only the first ones.
    pending_all: bool,
    /// The last result, as (it worked, sentence).
    note: Option<(bool, String)>,
    /// The skills in Orchestra's folder, read with the AIs' ones.
    added: Vec<crate::skills::github::Added>,
    /// Where each of `added` stands in the AIs' folders for all projects (`link::spots`), by
    /// its folder.
    spots: std::collections::HashMap<std::path::PathBuf, Spots>,
    /// The projects with a folder, where a skill can be switched on for that project only.
    projects: Vec<crate::skills::ProjectFolder>,
    /// Where each of `added` stands in each project's folders (`link::project_roots`), by its
    /// folder, then by project id in `projects` order.
    project_spots: std::collections::HashMap<std::path::PathBuf, Vec<(String, Spots)>>,
    /// The skill of `added`, by folder, whose scan found a danger and that the person asked to
    /// switch on, with where (None: all projects, or a project's id): confirmed or not under its
    /// row.
    confirm: Option<(std::path::PathBuf, Option<String>)>,
    /// Under a skill of `added`, by folder: what switching it on or off gave, as (it worked,
    /// sentence).
    switch_note: Option<(std::path::PathBuf, bool, String)>,
    /// The skill of `added`, by folder, the person asked to remove from Orchestra: confirmed or
    /// not under its row.
    remove: Option<std::path::PathBuf>,
    /// What the last removal gave, as (it worked, sentence), above the list.
    removed_note: Option<(bool, String)>,
    /// The words searched in the skills.sh catalog.
    query: String,
    searching: bool,
    searched: SearchSlot,
    /// The last search, as (its words, the skills found or why not).
    found: Option<(String, Result<Vec<crate::skills::catalog::Found>, String>)>,
    /// All the skills found are shown, not only the first ones.
    found_all: bool,
    /// Where each of `added` stands against its origin (`update::check`), by folder.
    updates: std::collections::HashMap<
        std::path::PathBuf,
        Result<crate::skills::update::Status, String>,
    >,
    /// The check for new versions running off the UI thread, and when the last one started.
    checking: bool,
    checked: UpdateSlot,
    checked_at: Option<Instant>,
    /// The page scrolls down to the packs of skills once (asked from a project template).
    reveal_packs: bool,
    /// The half of the page shown, the skills its list keeps and the words searched in it.
    page: list::Tab,
    filter: list::Filter,
    sought: String,
    /// The skills of `added`, by folder, that Claude Code only starts when asked by name.
    on_request: std::collections::HashSet<std::path::PathBuf>,
    /// The skill of `added`, by folder, the person asked to make usable in autonomous
    /// sessions, with what it holds and can run: confirmed or not under its row.
    autonomous_ask: Option<(std::path::PathBuf, crate::skills::preview::Contents)>,
    /// The skills whose details are open under their line, by folder (a skill of Orchestra) or
    /// by first copy (a skill of an AI).
    open: std::collections::HashSet<std::path::PathBuf>,
    /// The window « Ajouter un skill » is open, on the tab `tab`.
    adding: bool,
    tab: AddTab,
    /// The page scrolls once to the confirmation of `confirm` (a danger, asked from a
    /// project's « … » menu).
    reveal_confirm: bool,
    /// The skills of Orchestra as one project's « … › Skills » menu shows them: (its page id,
    /// when they were read, what was read).
    for_project: Option<(String, Instant, ProjectSkills)>,
    /// The project the recommendations are for: (the project open behind the settings when it
    /// was chosen, its page id). Another project opened since: that one instead.
    advised: Option<(Option<String>, String)>,
    /// What the last project looked at is made of, read off the UI thread.
    signals: Option<SignalsRead>,
    signals_busy: bool,
    signals_done: std::sync::Arc<std::sync::Mutex<Option<SignalsRead>>>,
    /// What was read about skills that aren't in Orchestra, to rank them (`trust::load`).
    known: Vec<crate::skills::github::Fetched>,
    /// Reading it (`trust::check`) runs off the UI thread; what it gave, then why some
    /// couldn't be read.
    ranking: bool,
    ranked: std::sync::Arc<std::sync::Mutex<Option<Result<(), String>>>>,
    rank_error: Option<String>,
    /// What the AI said of the skills active together in a project, by its page id, with the
    /// skills it compared: not shown once they changed.
    compared: std::collections::HashMap<String, Compared>,
    /// The project whose skills are being compared, off the UI thread, and what it gave.
    comparing: Option<String>,
    compare_done: std::sync::Arc<std::sync::Mutex<Option<Compared>>>,
}

/// The key of `SkillAdd::compared` for the skills read in every project, compared from the
/// orange notice of « Les tiens » (a project's page id is never empty).
const ALL_PROJECTS: &str = "";

/// A recurring lesson of a project, as the tab « Leçons à garder » lists it.
struct LessonToKeep {
    /// The project's page id and title.
    project: String,
    title: String,
    /// The project is read only here: its answer can't be changed.
    read_only: bool,
    /// The person's answer to « En faire un skill ? » (`Project::lesson_skill`).
    answer: Option<bool>,
    lesson: crate::model::RecurringLesson,
}

/// Skills compared by an AI (`skills::overlap::compare`), and what it found.
type Compared = (
    Vec<crate::skills::overlap::Active>,
    Result<Vec<crate::skills::overlap::Clash>, String>,
);

/// What a project is made of (`skills::signals`), as read from its folder and its template.
struct SignalsRead {
    folder: std::path::PathBuf,
    template: Option<crate::templates::Template>,
    at: Instant,
    signals: crate::skills::signals::Signals,
}

/// A skill of Orchestra as a project's « … › Skills » menu shows it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ProjectSkill {
    /// Its folder in Orchestra's store.
    pub dir: std::path::PathBuf,
    pub name: String,
    /// Switched on for this project only (links in the project's folder).
    pub on: bool,
    /// Switched on for all projects.
    pub global: bool,
    /// Its scan found a danger: switching it on asks a confirmation in Settings.
    pub danger: bool,
}

/// What a project's « … › Skills » menu lists.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ProjectSkills {
    /// The project has no folder on this computer: a skill can't be switched on in it.
    NoFolder,
    List(Vec<ProjectSkill>),
}

/// The tabs of the window « Ajouter un skill ».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum AddTab {
    /// The catalog's selection and the skills.sh search.
    #[default]
    Catalog,
    /// A GitHub address.
    Github,
    /// A folder of this computer.
    Folder,
}

impl AddTab {
    fn label(self) -> &'static str {
        match self {
            AddTab::Catalog => crate::tr!("Catalogue", "Catalog"),
            AddTab::Github => crate::tr!("Adresse GitHub", "GitHub address"),
            AddTab::Folder => crate::tr!("Dossier", "Folder"),
        }
    }
}

type UpdateSlot = std::sync::Arc<
    std::sync::Mutex<
        Option<
            Vec<(
                std::path::PathBuf,
                Result<crate::skills::update::Status, String>,
            )>,
        >,
    >,
>;

/// Settings › AI › Skills: how often the skills of Orchestra are checked for a new version at
/// their origin while shown.
const SKILL_UPDATE_SECS: u64 = 3600;

impl SkillAdd {
    /// An addition starts from `from`: the skills shown and not installed are let go.
    fn start(&mut self, from: AddFrom) {
        self.busy = true;
        self.from = from;
        self.note = None;
        self.pending = None;
    }

    /// Reads again where the skills of Orchestra stand in the AIs' folders, for all projects and
    /// in each project's, once the links whose skill left `store` are removed.
    fn refresh_spots(&mut self, store: &std::path::Path) {
        use crate::skills::link;
        link::prune(store, &link::user_roots());
        for p in &self.projects {
            link::prune(store, &link::project_roots(&p.folder));
        }
        let dirs: Vec<std::path::PathBuf> = self.added.iter().map(|a| a.dir.clone()).collect();
        self.spots.clear();
        self.project_spots.clear();
        for dir in dirs {
            self.respot(&dir);
        }
    }

    /// Reads again where the skill of Orchestra in `dir` stands, for all projects and in each
    /// project's folders.
    fn respot(&mut self, dir: &std::path::Path) {
        use crate::skills::link;
        self.spots
            .insert(dir.to_path_buf(), link::spots(dir, &link::user_roots()));
        let per_project = self
            .projects
            .iter()
            .map(|p| {
                (
                    p.id.clone(),
                    link::spots(dir, &link::project_roots(&p.folder)),
                )
            })
            .collect();
        self.project_spots.insert(dir.to_path_buf(), per_project);
    }

    /// Opens the details of the skill `key`, or closes them.
    fn toggle(&mut self, key: &std::path::Path) {
        if !self.open.remove(key) {
            self.open.insert(key.to_path_buf());
        }
    }

    /// Whether the skill of Orchestra in `dir` asks for a confirmation, shows its new version or
    /// says what its last change gave.
    fn speaks(&self, dir: &std::path::Path) -> bool {
        let update = matches!(&self.from, AddFrom::Update(d) if d == dir);
        self.confirm.as_ref().is_some_and(|c| c.0 == dir)
            || self.autonomous_ask.as_ref().is_some_and(|c| c.0 == dir)
            || self.switch_note.as_ref().is_some_and(|c| c.0 == dir)
            || self.remove.as_deref() == Some(dir)
            || (update && (self.busy || self.pending.is_some() || self.note.is_some()))
    }

    /// The title of the project `id` among those with a folder.
    fn project_title(&self, id: &str) -> String {
        self.projects
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.title.clone())
            .unwrap_or_default()
    }
}

/// Where a skill of Orchestra stands in each of a set of the AIs' folders.
type Spots = Vec<(crate::skills::link::Root, crate::skills::link::Spot)>;

/// Whether the skill of Orchestra in `dir` is switched on somewhere: for all projects or one.
fn switched_on(s: &SkillAdd, dir: &std::path::Path) -> bool {
    let projects = s.project_spots.get(dir).into_iter().flatten();
    s.spots.get(dir).is_some_and(|s| any_on(s)) || projects.into_iter().any(|(_, s)| any_on(s))
}

/// Whether the last check found a newer version of the skill of Orchestra in `dir`.
fn has_new_version(s: &SkillAdd, dir: &std::path::Path) -> bool {
    use crate::skills::update::Status;
    matches!(
        s.updates.get(dir),
        Some(Ok(Status::Commit(_) | Status::Folder(_)))
    )
}

/// What a well-known skill does, in plain words; None: only its own description says it.
fn plain_summary(a: &crate::skills::github::Added) -> Option<&'static str> {
    let folder = a.fetched.path.rsplit('/').next()?;
    crate::skills::packs::summary(&a.fetched.repo, folder)
}

/// Whether one of `spots` holds Orchestra's link.
fn any_on(spots: &[(crate::skills::link::Root, crate::skills::link::Spot)]) -> bool {
    spots
        .iter()
        .any(|(_, s)| *s == crate::skills::link::Spot::On)
}

/// The skills of Orchestra in `s`, as the « … › Skills » menu of the project `page_id` lists
/// them, in their order.
fn project_skill_list(s: &SkillAdd, page_id: &str) -> ProjectSkills {
    if !s.projects.iter().any(|p| p.id == page_id) {
        return ProjectSkills::NoFolder;
    }
    let list = s
        .added
        .iter()
        .map(|a| {
            let on = s
                .project_spots
                .get(&a.dir)
                .and_then(|ps| ps.iter().find(|(id, _)| id == page_id))
                .is_some_and(|(_, spots)| any_on(spots));
            ProjectSkill {
                dir: a.dir.clone(),
                name: a.fetched.name.clone(),
                on,
                global: s.spots.get(&a.dir).is_some_and(|sp| any_on(sp)),
                danger: a
                    .fetched
                    .scan
                    .as_ref()
                    .is_some_and(|r| r.verdict() == crate::skills::scan::Verdict::Danger),
            }
        })
        .collect();
    ProjectSkills::List(list)
}

/// A size in bytes, as people read it.
fn size_label(bytes: u64) -> String {
    let (ko, mo) = (crate::tr!("Ko", "KB"), crate::tr!("Mo", "MB"));
    if bytes < 1024 {
        crate::trf!("{bytes} octets", "{bytes} bytes")
    } else if bytes < 1024 * 1024 {
        format!("{} {ko}", bytes.div_ceil(1024))
    } else {
        format!("{:.1} {mo}", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// A list on one line, cut after `max` items with « et n autres ».
fn joined(items: &[String], max: usize) -> String {
    let mut out = items
        .iter()
        .take(max)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > max {
        out.push_str(&crate::trf!(
            " et {} autres",
            " and {} more",
            items.len() - max
        ));
    }
    out
}

/// Where a skill about to be added comes from: repository, commit and folder, or the folder
/// of this computer.
fn staged_origin(f: &crate::skills::github::Fetched) -> String {
    if f.is_local() {
        return super::projects::tilde(&f.folder);
    }
    let mut out = crate::trf!(
        "{}, version {}",
        "{}, version {}",
        f.repo,
        f.short_commit()
    );
    if !f.path.is_empty() {
        out.push_str(" · ");
        out.push_str(&f.path);
    }
    out
}

/// Under a skill about to be added, the copies of it already in Orchestra that it replaces
/// (Orchestra keeps one copy of each skill), with where they come from; None: a new skill.
fn replaces_line(
    new: &crate::skills::github::Fetched,
    copies: &[(String, crate::skills::github::Fetched)],
) -> Option<String> {
    if copies.is_empty() {
        return None;
    }
    let parts: Vec<String> = copies
        .iter()
        .map(|(_, old)| {
            let from = staged_origin(old);
            if old.name.eq_ignore_ascii_case(&new.name) {
                crate::trf!(
                    "remplace sa copie déjà dans Orchestra ({from})",
                    "replaces its copy already in Orchestra ({from})"
                )
            } else {
                crate::trf!(
                    "remplace « {} », sa copie déjà dans Orchestra sous un autre nom ({from})",
                    "replaces « {} », its copy already in Orchestra under another name ({from})",
                    old.name
                )
            }
        })
        .collect();
    let line = parts.join(" ; ");
    let mut c = line.chars();
    let first = c.next()?.to_uppercase().collect::<String>();
    Some(format!("{first}{}.", c.as_str()))
}

/// Above the skills of Orchestra, when the check for new versions failed for some of them: how
/// many; None: every check worked. The reason, technical, is in each one's details.
fn update_failure_line<'a>(
    results: impl IntoIterator<Item = &'a Result<crate::skills::update::Status, String>>,
) -> Option<String> {
    match results.into_iter().filter(|r| r.is_err()).count() {
        0 => None,
        1 => Some(
            crate::tr!(
                "Orchestra n'a pas pu savoir si un skill a une nouvelle version.",
                "Orchestra couldn't tell whether a skill has a new version."
            )
            .to_string(),
        ),
        n => Some(crate::trf!(
            "Orchestra n'a pas pu savoir si {n} skills ont une nouvelle version.",
            "Orchestra couldn't tell whether {n} skills have a new version."
        )),
    }
}

/// Under a skill of Orchestra, where it stands against its origin: (a new version is there,
/// the line, its hover); None: nothing to say (up to date, fixed at a version, or the check
/// failed: said above the list, `update_failure_line`, and why in its details).
fn update_label(
    r: &Result<crate::skills::update::Status, String>,
    f: &crate::skills::github::Fetched,
) -> Option<(bool, String, String)> {
    use crate::skills::update::Status;
    let review = crate::tr!(
        "« Mettre à jour… » la récupère et la vérifie, puis montre ce qui change avant de remplacer la copie d'Orchestra.",
        "« Update… » fetches and checks it, then shows what changes before replacing Orchestra's copy."
    );
    match r {
        Ok(Status::UpToDate | Status::Pinned) | Err(_) => None,
        Ok(Status::Commit(c)) => Some((
            true,
            crate::tr!("nouvelle version disponible", "new version available").to_string(),
            crate::trf!(
                "{} a une version plus récente que la copie d'Orchestra ({} → {}). {review}",
                "{} has a newer version than Orchestra's copy ({} → {}). {review}",
                f.repo,
                f.short_commit(),
                &c[..c.len().min(7)]
            ),
        )),
        Ok(Status::Folder(n)) => Some((
            true,
            crate::trf!(
                "nouvelle version : {n} fichier(s) modifié(s) dans son dossier",
                "new version: {n} file(s) changed in its folder"
            ),
            crate::trf!(
                "Le dossier {} a changé depuis sa copie dans Orchestra. {review}",
                "The folder {} changed since its copy in Orchestra. {review}",
                super::projects::tilde(&f.folder)
            ),
        )),
    }
}

/// What changes in a skill's files, one line each, cut after `max` with « et n autres ».
fn change_lines(changes: &[crate::skills::update::Change], max: usize) -> Vec<String> {
    use crate::skills::update::ChangeKind;
    let mut out: Vec<String> = changes
        .iter()
        .take(max)
        .map(|c| match c.kind {
            ChangeKind::Added => crate::trf!(
                "+ {} (ajouté, {})",
                "+ {} (added, {})",
                c.path,
                size_label(c.after)
            ),
            ChangeKind::Removed => {
                crate::trf!("− {} (retiré)", "− {} (removed)", c.path)
            }
            ChangeKind::Modified => crate::trf!(
                "~ {} (modifié, {} → {})",
                "~ {} (changed, {} → {})",
                c.path,
                size_label(c.before),
                size_label(c.after)
            ),
        })
        .collect();
    if changes.len() > max {
        out.push(crate::trf!(
            "… et {} autre(s)",
            "… and {} more",
            changes.len() - max
        ));
    }
    out
}

/// Under a skill about to replace its copy: what the new scan finds that it didn't find in the
/// copy, one line each (a danger, the line), then how many of the copy's findings are gone.
fn update_scan_lines(
    old: Option<&crate::skills::scan::Report>,
    new: &crate::skills::scan::Report,
    max: usize,
) -> Vec<(bool, String)> {
    use crate::skills::scan::Level;
    let (added, gone) = crate::skills::update::new_findings(old, new);
    let mut out = Vec::new();
    if added.is_empty() {
        out.push((
            false,
            crate::tr!(
                "La vérification de sécurité ne trouve rien de nouveau par rapport à sa copie.",
                "The security check finds nothing new compared with its copy."
            )
            .to_string(),
        ));
    } else {
        out.push((
            added.iter().any(|f| f.level == Level::Danger),
            crate::trf!(
                "Nouveau depuis sa copie, d'après la vérification de sécurité ({}) :",
                "New since its copy, according to the security check ({}):",
                added.len()
            ),
        ));
        for f in added.iter().take(max) {
            let mut line = format!("• {} — {}", f.rule.label(), f.place());
            if !f.excerpt.is_empty() {
                line.push_str(" · ");
                line.push_str(&cut_chars(&f.excerpt, 90));
            }
            out.push((f.level == Level::Danger, line));
        }
        if added.len() > max {
            out.push((
                false,
                crate::trf!("… et {} autre(s)", "… and {} more", added.len() - max),
            ));
        }
    }
    if gone > 0 {
        out.push((
            false,
            crate::trf!(
                "{gone} point(s) relevé(s) dans sa copie ne le sont plus.",
                "{gone} point(s) found in its copy no longer are."
            ),
        ));
    }
    out
}

/// Whether the new version of a skill brings nothing its security check hadn't already found in
/// the copy it replaces, and no danger.
fn nothing_new(s: &crate::skills::github::Staged) -> bool {
    use crate::skills::scan::Verdict;
    let (Some((_, old)), Some(new)) = (s.replaces.first(), &s.fetched.scan) else {
        return false;
    };
    new.verdict() != Verdict::Danger
        && crate::skills::update::new_findings(old.scan.as_ref(), new)
            .0
            .is_empty()
}

/// Where each skill of Orchestra (where it comes from, its folder) stands against its origin,
/// by folder; a repository is asked once for the skills taken from it at the same commit.
fn check_updates(
    list: Vec<(crate::skills::github::Fetched, std::path::PathBuf)>,
) -> Vec<(
    std::path::PathBuf,
    Result<crate::skills::update::Status, String>,
)> {
    use crate::skills::update;
    let mut seen: std::collections::HashMap<(String, String, String), _> =
        std::collections::HashMap::new();
    list.into_iter()
        .map(|(f, dir)| {
            let got = if f.is_local() {
                update::check(&f, &dir)
            } else {
                let key = (f.repo.to_lowercase(), f.reference.clone(), f.commit.clone());
                seen.entry(key)
                    .or_insert_with(|| update::check(&f, &dir))
                    .clone()
            };
            (dir, got)
        })
        .collect()
}

/// What a file of a skill is, when it runs: « script », « programme », « exécutable ».
fn file_tag(f: &crate::skills::preview::File) -> Option<&'static str> {
    use crate::skills::preview::Kind;
    match f.kind {
        Kind::Script => Some(crate::tr!("script", "script")),
        Kind::Program => Some(crate::tr!("programme", "program")),
        Kind::Other if f.executable => Some(crate::tr!("exécutable", "executable")),
        Kind::Other => None,
    }
}

/// What a skill can run, one sentence per kind, before it is added: (its title, what).
/// Empty: nothing runs (instructions only).
fn skill_runs(c: &crate::skills::preview::Contents) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let files: Vec<String> = c.runnable().map(|f| f.path.clone()).collect();
    if !files.is_empty() {
        out.push((
            crate::tr!("Scripts et programmes", "Scripts and programs"),
            joined(&files, 8),
        ));
    }
    if !c.load_commands.is_empty() {
        out.push((
            crate::tr!(
                "Commandes lancées dès que le skill est chargé",
                "Commands run as soon as the skill is loaded"
            ),
            joined(&c.load_commands, 6),
        ));
    }
    if !c.allowed_tools.is_empty() {
        out.push((
            // In Orchestra's own sessions only once validated for them (`skills::autonomous`).
            crate::tr!(
                "Outils que l'IA utilise sans demander dans vos sessions (dans les sessions autonomes d'Orchestra, seulement si vous validez le skill pour elles)",
                "Tools the AI uses without asking in your sessions (in Orchestra's autonomous sessions, only if you validate the skill for them)"
            ),
            joined(&c.allowed_tools, 10),
        ));
    }
    if !c.commands.is_empty() {
        out.push((
            crate::tr!(
                "Commandes que ses instructions font lancer",
                "Commands its instructions have run"
            ),
            joined(&c.commands, 10),
        ));
    }
    if c.hooks {
        out.push((
            crate::tr!("Déclencheurs", "Triggers"),
            crate::tr!(
                "des commandes lancées d'elles-mêmes à certains moments de la session de l'IA (hooks)",
                "commands run by themselves at some moments of the AI's session (hooks)"
            )
            .to_string(),
        ));
    }
    out
}

/// The color of a scan's verdict: green, orange, red.
fn scan_color(r: &crate::skills::scan::Report) -> Color32 {
    use crate::skills::scan::Verdict;
    match r.verdict() {
        Verdict::Clean => super::style::GREEN,
        Verdict::Review => super::style::ORANGE,
        Verdict::Danger => super::style::RED,
    }
}

/// A scan's verdict in one word, for its badge, with its color: « sûr », « à vérifier », or
/// « bloqué » for a danger (switched on only once the person confirms).
fn scan_badge_label(r: &crate::skills::scan::Report) -> (&'static str, Color32) {
    use crate::skills::scan::Verdict;
    let word = match r.verdict() {
        Verdict::Clean => crate::tr!("sûr", "safe"),
        Verdict::Review => crate::tr!("à vérifier", "to check"),
        Verdict::Danger => crate::tr!("bloqué", "blocked"),
    };
    (word, scan_color(r))
}

/// What a scan's badge says on hover: its verdict, what it means for switching the skill on,
/// then what it found, one line each.
fn scan_badge_hover(r: &crate::skills::scan::Report) -> String {
    use crate::skills::scan::Verdict;
    let meaning = match r.verdict() {
        Verdict::Clean => crate::tr!(
            "La vérification de sécurité n'a rien trouvé de suspect dans ses fichiers.",
            "The security check found nothing suspicious in its files."
        ),
        Verdict::Review => crate::tr!(
            "La vérification de sécurité a trouvé des points à vérifier : lisez-les avant de l'activer.",
            "The security check found points to check: read them before switching it on."
        ),
        Verdict::Danger => crate::tr!(
            "La vérification de sécurité a trouvé un danger : il ne peut être activé qu'après votre confirmation.",
            "The security check found a danger: it can only be switched on once you confirm."
        ),
    };
    let mut out = format!(
        "{}\n{meaning}",
        crate::trf!(
            "Vérification de sécurité : {}",
            "Security check: {}",
            r.summary()
        )
    );
    for (_, line) in scan_lines(r, 8) {
        out.push('\n');
        out.push_str(&line);
    }
    out
}

/// A scan's verdict as a badge (`scan_badge_label`), what it found on hover.
fn scan_badge(ui: &mut egui::Ui, r: &crate::skills::scan::Report) -> egui::Response {
    let (word, color) = scan_badge_label(r);
    let resp = super::projects::chip(ui, word, color, egui::Sense::hover());
    let name = crate::trf!("Vérification de sécurité : {word}", "Security check: {word}");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
    resp.on_hover_text(scan_badge_hover(r))
}

/// The new interface's words for a scan's verdict: « Scan sûr », « À vérifier », « Bloqué ».
fn kit_scan_label(r: &crate::skills::scan::Report) -> (&'static str, Color32) {
    use crate::skills::scan::Verdict;
    let word = match r.verdict() {
        Verdict::Clean => crate::tr!("Scan sûr", "Safe scan"),
        Verdict::Review => crate::tr!("À vérifier", "To check"),
        Verdict::Danger => crate::tr!("Bloqué", "Blocked"),
    };
    (word, scan_color(r))
}

/// `scan_badge` with the new interface's words (`kit_scan_label`), shown for every verdict.
fn kit_scan_badge(ui: &mut egui::Ui, r: &crate::skills::scan::Report) -> egui::Response {
    let (word, color) = kit_scan_label(r);
    let resp = super::projects::chip(ui, word, color, egui::Sense::hover());
    let name = crate::trf!("Vérification de sécurité : {word}", "Security check: {word}");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
    resp.on_hover_text(scan_badge_hover(r))
}

/// Where a skill of Orchestra comes from, on its line in the new interface: its repository
/// (and its folder there), or the folder of this computer it was copied from.
fn skill_source(f: &crate::skills::github::Fetched) -> String {
    let from = if f.is_local() {
        super::projects::tilde(&f.folder)
    } else if f.path.is_empty() {
        f.repo.clone()
    } else {
        format!("{} · {}", f.repo, f.path)
    };
    if from.trim().is_empty() {
        return String::new();
    }
    crate::trf!("Source : {from}", "Source: {from}")
}

/// What a scan found, one line each, the dangers first, cut after `max` with « et n autres »:
/// (a danger, the line).
fn scan_lines(r: &crate::skills::scan::Report, max: usize) -> Vec<(bool, String)> {
    use crate::skills::scan::Level;
    let mut out: Vec<(bool, String)> = r
        .findings
        .iter()
        .take(max)
        .map(|f| {
            let mut line = format!("• {} — {}", f.rule.label(), f.place());
            if !f.excerpt.is_empty() {
                line.push_str(" · ");
                line.push_str(&cut_chars(&f.excerpt, 90));
            }
            (f.level == Level::Danger, line)
        })
        .collect();
    let left = r.findings.len().saturating_sub(max) + r.more as usize;
    if left > 0 {
        out.push((
            false,
            crate::trf!("… et {left} autre(s)", "… and {left} more"),
        ));
    }
    out
}

/// A skill to check before it is added, on one line: its files and their size, and whether it
/// can run anything (the scan's verdict is a badge by its name). Each part with its color
/// (None: the secondary text), shown with « · » between them.
fn preview_digest(c: &crate::skills::preview::Contents) -> Vec<(String, Option<Color32>)> {
    let mut out = vec![(
        crate::trf!(
            "{} fichier(s) · {}",
            "{} file(s) · {}",
            c.files.len(),
            size_label(c.bytes)
        ),
        None,
    )];
    out.push(if c.runs_nothing() {
        (crate::tr!("ne lance rien", "runs nothing").to_string(), None)
    } else {
        (
            crate::tr!("peut exécuter des commandes", "can run commands").to_string(),
            Some(super::style::ORANGE),
        )
    });
    out
}

/// The detail of a skill to check before it is added, opened on a click: its files, what it
/// can run and what the scan found.
fn preview_details(
    ui: &mut egui::Ui,
    c: &crate::skills::preview::Contents,
    scan: Option<&crate::skills::scan::Report>,
    t: &Tone,
) {
    let small = |text: String, color: Color32| {
        egui::Label::new(RichText::new(text).size(super::style::SMALL).color(color)).wrap()
    };
    let head = |ui: &mut egui::Ui, text: String, color: Color32| {
        ui.add_space(4.0);
        ui.label(
            RichText::new(text)
                .font(semibold(super::style::SMALL))
                .color(color),
        );
    };
    egui::Frame::new()
        .fill(t.hover)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            // Rows as tall as their text: a skill may hold dozens of files.
            ui.spacing_mut().interact_size.y = 0.0;
            head(ui, crate::tr!("Fichiers", "Files").into(), t.secondary);
            for f in &c.files {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&f.path)
                            .font(FontId::monospace(super::style::SMALL))
                            .color(t.text),
                    );
                    ui.label(
                        RichText::new(size_label(f.bytes))
                            .size(super::style::SMALL)
                            .color(t.tertiary),
                    );
                    if let Some(tag) = file_tag(f) {
                        ui.label(
                            RichText::new(tag)
                                .size(super::style::SMALL)
                                .color(super::style::ORANGE),
                        );
                    }
                });
            }
            if c.runs_nothing() {
                ui.add_space(4.0);
                ui.add(small(
                    crate::tr!(
                        "Ne lance rien : des instructions seulement, sans script ni commande.",
                        "Runs nothing: instructions only, no script nor command."
                    )
                    .into(),
                    t.secondary,
                ));
            } else {
                head(
                    ui,
                    crate::tr!("Ce qu'il peut exécuter", "What it can run").into(),
                    super::style::ORANGE,
                );
                for (title, what) in skill_runs(c) {
                    ui.add(small(format!("• {title} : {what}"), t.secondary));
                }
            }
            if let Some(r) = scan {
                head(
                    ui,
                    crate::trf!(
                        "Vérification de sécurité : {}",
                        "Security check: {}",
                        r.summary()
                    ),
                    scan_color(r),
                );
                for (danger, line) in scan_lines(r, 8) {
                    let color = if danger { super::style::RED } else { t.secondary };
                    ui.add(small(line, color));
                }
            }
        });
}

/// How a skill gets used: by the AI itself or only when asked for by its name.
fn how_to_use(folder: &str, on_request: bool) -> String {
    if on_request {
        crate::trf!(
            "Seulement quand vous le demandez : tapez /{folder} dans Claude Code.",
            "Only when you ask for it: type /{folder} in Claude Code."
        )
    } else {
        crate::trf!(
            "L'IA s'en sert d'elle-même quand votre demande s'y prête. Pour le demander vous-même dans Claude Code, tapez /{folder}.",
            "The AI uses it by itself when your request calls for it. To ask for it yourself in Claude Code, type /{folder}."
        )
    }
}

/// The facts of an open skill of Orchestra: how to use it, its full description, for which AIs
/// it is switched on, for all projects (`spots`) and in each project (`projects`: its title and
/// where the skill stands in its folder), its uses, where it comes from, its version and what
/// the security check found.
#[allow(clippy::too_many_arguments)]
fn added_skill_status(
    ui: &mut egui::Ui,
    a: &crate::skills::github::Added,
    spots: &[(crate::skills::link::Root, crate::skills::link::Spot)],
    projects: &[(String, String, &Spots)],
    update: Option<&Result<crate::skills::update::Status, String>>,
    uses: Option<u32>,
    on_request: bool,
    t: &Tone,
) {
    let folder = a.dir.file_name().unwrap_or_default();
    let links = |spots: &[(crate::skills::link::Root, crate::skills::link::Spot)]| {
        spots
            .iter()
            .filter(|(_, s)| *s == crate::skills::link::Spot::On)
            .map(|(r, _)| r.dir.join(folder).display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let taken_hover = crate::tr!(
        "Un skill de ce nom, qui ne vient pas d'Orchestra, est déjà dans le dossier de skills de cette IA. Orchestra n'y touche pas : cette IA garde le sien.",
        "A skill of that name, not from Orchestra, is already in this AI's skills folder. Orchestra leaves it alone: this AI keeps its own."
    );
    let small = |text: String, color: Color32| {
        egui::Label::new(RichText::new(text).size(super::style::SMALL).color(color)).wrap()
    };
    list::fact(ui, crate::tr!("S'en servir", "Using it"), t, |ui| {
        let how = how_to_use(&folder.to_string_lossy(), on_request);
        ui.add(small(how, t.text));
    });
    if !a.description.trim().is_empty() {
        list::fact(ui, "Description", t, |ui| {
            ui.add(small(a.description.clone(), t.secondary));
        });
    }
    list::fact(ui, crate::tr!("Activé pour", "Switched on for"), t, |ui| {
        let (on, line, taken) = switch_status(&a.fetched.name, None, spots);
        let on_somewhere = on || projects.iter().any(|(_, _, s)| any_on(s));
        if on || !on_somewhere {
            let r = ui.add(small(line, t.secondary));
            if on {
                r.on_hover_text(crate::trf!(
                    "Pour tous les projets. Les IA le lisent à leur prochaine session, par ces liens vers la copie d'Orchestra :\n{}",
                    "For all projects. The AIs read it from their next session, through these links to Orchestra's copy:\n{}",
                    links(spots)
                ));
            }
        }
        if let Some(taken) = taken {
            ui.add(small(taken, t.tertiary)).on_hover_text(taken_hover);
        }
        for (_, title, spots) in projects {
            let (on, line, taken) = switch_status(&a.fetched.name, Some(title), spots);
            if !on {
                continue;
            }
            ui.add(small(line, t.secondary)).on_hover_text(crate::trf!(
                "Pour ce projet seulement. Les IA le lisent à leur prochaine session dans ce projet, par ces liens vers la copie d'Orchestra, que Git ignore :\n{}",
                "For this project only. The AIs read it from their next session in this project, through these links to Orchestra's copy, which Git ignores:\n{}",
                links(spots)
            ));
            if let Some(taken) = taken {
                ui.add(small(taken, t.tertiary)).on_hover_text(taken_hover);
            }
        }
    });
    if let Some(n) = uses {
        list::fact(ui, crate::tr!("Utilisation", "Uses"), t, |ui| {
            skill_uses_label(ui, n, false, t)
        });
    }
    list::fact(ui, crate::tr!("Origine", "Origin"), t, |ui| {
        ui.add(small(skill_fetched_where(a), t.secondary))
            .on_hover_text(format!("{}\n{}", a.fetched.url(), a.dir.display()));
        if let Some((new, line, hover)) = update.and_then(|u| update_label(u, &a.fetched)) {
            let ink = if new { super::style::ORANGE } else { t.tertiary };
            ui.add(small(line, ink)).on_hover_text(hover);
        }
        if let Some(Err(why)) = update {
            ui.add(small(
                crate::trf!(
                    "Nouvelle version impossible à chercher : {}",
                    "Couldn't look for a new version: {}",
                    cut_chars(why, 160)
                ),
                t.tertiary,
            ))
            .on_hover_text(why);
        }
    });
    let Some(r) = &a.fetched.scan else {
        return;
    };
    list::fact(ui, crate::tr!("Sécurité", "Security"), t, |ui| {
        let ink = match r.verdict() {
            crate::skills::scan::Verdict::Clean => t.secondary,
            _ => scan_color(r),
        };
        ui.add(small(r.summary(), ink))
            .on_hover_text(scan_badge_hover(r));
        for (danger, line) in scan_lines(r, 3) {
            let ink = if danger { super::style::RED } else { t.tertiary };
            ui.add(small(line, ink));
        }
    });
}

type SearchSlot = std::sync::Arc<
    std::sync::Mutex<Option<(String, Result<Vec<crate::skills::catalog::Found>, String>)>>,
>;

/// Where a skill is being added from, in Settings › AI › Skills.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum AddFrom {
    /// An address typed in the window « Ajouter un skill ».
    #[default]
    Github,
    /// A folder of this computer.
    Folder,
    /// A result of the skills.sh catalog: owner/repo and the skill's name.
    Catalog(String, String),
    /// The new version of a skill of Orchestra, by its folder.
    Update(std::path::PathBuf),
    /// The new versions of all the skills that have one, from the notice above the list.
    UpdateAll,
    /// The skills of a pack (`skills::packs`), by its id.
    Pack(&'static str),
    /// A skill recommended for a project (`skills::recommend`), by its name.
    Recommended(&'static str),
}

impl AddFrom {
    /// Started from the window « Ajouter un skill »: an address, a folder, the skills.sh
    /// catalog or the catalog's selection (not a pack, nor a new version).
    fn in_window(&self) -> bool {
        match self {
            AddFrom::Github | AddFrom::Folder | AddFrom::Catalog(..) => true,
            AddFrom::Pack(id) => crate::skills::packs::SELECTION.iter().any(|p| p.id == *id),
            AddFrom::Update(_) | AddFrom::UpdateAll | AddFrom::Recommended(_) => false,
        }
    }
}

/// The sentence shown once skills are fetched from GitHub.
fn skills_added_note(added: &[crate::skills::github::Added]) -> String {
    let names = added
        .iter()
        .map(|a| format!("« {} »", a.fetched.name))
        .collect::<Vec<_>>()
        .join(", ");
    let Some(first) = added.first() else {
        return String::new();
    };
    if first.fetched.is_local() {
        // The folder chosen: the one all the copied skills are in.
        let mut common = std::path::PathBuf::from(&first.fetched.folder);
        for a in &added[1..] {
            while !std::path::Path::new(&a.fetched.folder).starts_with(&common) && common.pop() {}
        }
        let from = super::projects::tilde(&common.display().to_string());
        let copy = crate::tr!(
            "Orchestra en garde une copie : vos modifications de ce dossier n'y arrivent que si vous l'ajoutez de nouveau.",
            "Orchestra keeps a copy: your changes to this folder only reach it if you add it again."
        );
        return if added.len() == 1 {
            crate::trf!(
                "{names} ajouté depuis {from}. {copy} Il n'est encore lu par aucune IA.",
                "{names} added from {from}. {copy} No AI reads it yet."
            )
        } else {
            crate::trf!(
                "{n} skills ajoutés depuis {from} : {names}. {copy} Ils ne sont encore lus par aucune IA.",
                "{n} skills added from {from}: {names}. {copy} No AI reads them yet.",
                n = added.len()
            )
        };
    }
    let (repo, commit) = (&first.fetched.repo, first.fetched.short_commit());
    if added.len() == 1 {
        crate::trf!(
            "{names} ajouté depuis {repo}, version {commit}. Il n'est encore lu par aucune IA.",
            "{names} added from {repo}, version {commit}. No AI reads it yet."
        )
    } else {
        crate::trf!(
            "{n} skills ajoutés depuis {repo}, version {commit} : {names}. Ils ne sont encore lus par aucune IA.",
            "{n} skills added from {repo}, version {commit}: {names}. No AI reads them yet.",
            n = added.len()
        )
    }
}

/// The sentence shown once skills are added, `carried` saying for each whether it replaced a
/// switched-on copy and stays switched on (`link::carry_over`).
fn skills_added_carried_note(
    added: &[crate::skills::github::Added],
    carried: &[(bool, bool)],
) -> String {
    let mut note = skills_added_note(added);
    if carried.iter().any(|c| *c == (true, true)) {
        // Not « read by no AI yet » any more: each skill says where it stands below.
        let (one, many) = (
            crate::tr!(" Il n'est encore lu par aucune IA.", " No AI reads it yet."),
            crate::tr!(
                " Ils ne sont encore lus par aucune IA.",
                " No AI reads them yet."
            ),
        );
        note = note.replace(one, "").replace(many, "");
    }
    for (a, c) in added.iter().zip(carried) {
        let name = &a.fetched.name;
        match c {
            (true, true) => note.push_str(&crate::trf!(
                " « {name} » remplace une copie activée : il reste activé.",
                " « {name} » replaces a switched-on copy: it stays switched on."
            )),
            (true, false) => note.push_str(&crate::trf!(
                " « {name} » remplace une copie activée, mais l'activation n'a pas pu passer à la nouvelle copie (un danger trouvé par la vérification de sécurité, ou un autre skill de ce nom) : il est désactivé, activez-le de nouveau.",
                " « {name} » replaces a switched-on copy, but the switch couldn't go to the new one (a danger found by the security check, or another skill of that name): it is switched off, switch it on again."
            )),
            _ => {}
        }
    }
    note
}

/// The sentence shown once skills are updated to their new version: `before` the copies they
/// replaced, `carried` as in `skills_added_carried_note`.
fn skills_updated_note(
    added: &[crate::skills::github::Added],
    before: &[Option<crate::skills::github::Fetched>],
    carried: &[(bool, bool)],
) -> String {
    // Many at once: their number, then only those whose switch was lost.
    if added.len() > 3 {
        let mut note = crate::trf!("{} skills sont à jour.", "{} skills are up to date.", added.len());
        let lost: Vec<String> = added
            .iter()
            .zip(carried)
            .filter(|(_, c)| **c == (true, false))
            .map(|(a, _)| format!("« {} »", a.fetched.name))
            .collect();
        if !lost.is_empty() {
            note.push(' ');
            note.push_str(&crate::trf!(
                "À réactiver vous-même après les avoir regardés (un danger trouvé par la vérification de sécurité, ou un autre skill de ce nom) : {}.",
                "To switch on again yourself once you have looked at them (a danger found by the security check, or another skill of that name): {}.",
                lost.join(", ")
            ));
        }
        return note;
    }
    let mut parts = Vec::new();
    for (i, a) in added.iter().enumerate() {
        let f = &a.fetched;
        let name = &f.name;
        let old = before.get(i).and_then(|o| o.as_ref());
        parts.push(match old {
            Some(o) if !f.is_local() && o.commit != f.commit => crate::trf!(
                "« {name} » est mis à jour : version {} → {}.",
                "« {name} » is updated: version {} → {}.",
                o.short_commit(),
                f.short_commit()
            ),
            Some(o) if o.name != f.name => crate::trf!(
                "« {} » est mis à jour et s'appelle maintenant « {name} ».",
                "« {} » is updated and is now called « {name} ».",
                o.name
            ),
            _ => crate::trf!("« {name} » est mis à jour.", "« {name} » is updated."),
        });
        match carried.get(i) {
            Some((true, true)) => parts.push(
                crate::tr!(
                    "Il reste activé là où il l'était.",
                    "It stays switched on where it was."
                )
                .to_string(),
            ),
            Some((true, false)) => parts.push(
                crate::tr!(
                    "Il était activé, mais l'activation n'a pas pu passer à la nouvelle version (un danger trouvé par la vérification de sécurité, ou un autre skill de ce nom) : il est désactivé, activez-le de nouveau après l'avoir vérifié.",
                    "It was switched on, but the switch couldn't go to the new version (a danger found by the security check, or another skill of that name): it is switched off, switch it on again once checked."
                )
                .to_string(),
            ),
            _ => {}
        }
    }
    parts.join(" ")
}

/// Where a skill of Orchestra comes from, shown at its right.
fn skill_fetched_where(a: &crate::skills::github::Added) -> String {
    if a.fetched.is_local() {
        // A long path keeps its end, the skill's own folders.
        let path = super::projects::tilde(&a.fetched.folder);
        let n = path.chars().count();
        let path = if n > 48 {
            format!("…{}", path.chars().skip(n - 47).collect::<String>())
        } else {
            path
        };
        return crate::trf!("copie de {path}", "copy of {path}");
    }
    crate::trf!(
        "{}, version {}",
        "{}, version {}",
        a.fetched.repo,
        a.fetched.short_commit()
    )
}

/// Whether a skill of Orchestra is switched on, and for which AIs, from where it stands in
/// their folders, for all projects (`project` None) or in the project titled `project`:
/// (on for one AI at least, « tous les projets · Claude Code, Codex, Gemini »), then the AIs
/// that already have another skill of that name, left alone, when there are some.
fn switch_status(
    name: &str,
    project: Option<&str>,
    spots: &[(crate::skills::link::Root, crate::skills::link::Spot)],
) -> (bool, String, Option<String>) {
    use crate::skills::link::Spot;
    let (on, taken) = (agents_at(spots, Spot::On), agents_at(spots, Spot::Taken));
    let taken = (!taken.is_empty()).then(|| match project {
        None => crate::trf!(
            "{taken} : déjà un autre « {name} »",
            "{taken}: already another « {name} »"
        ),
        Some(title) => crate::trf!(
            "projet « {title} », {taken} : déjà un autre « {name} »",
            "project « {title} », {taken}: already another « {name} »"
        ),
    });
    if on.is_empty() {
        (
            false,
            crate::tr!("pas encore activé", "not switched on yet").to_string(),
            taken,
        )
    } else {
        let line = match project {
            None => crate::trf!("tous les projets · {on}", "all projects · {on}"),
            Some(title) => crate::trf!("projet « {title} » · {on}", "project « {title} » · {on}"),
        };
        (true, line, taken)
    }
}

/// Under a skill of Orchestra whose scan found a danger, once « Activer » is clicked: what the
/// scan found, then « Activer quand même » and « Annuler ». Gives (confirmed, cancelled).
fn danger_confirmation(
    ui: &mut egui::Ui,
    name: &str,
    r: &crate::skills::scan::Report,
    t: &Tone,
    l: &Look,
) -> (bool, bool) {
    let (mut yes, mut no) = (false, false);
    ui.add_space(4.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, super::style::RED))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(
                egui::Label::new(
                    RichText::new(crate::trf!(
                        "La vérification de sécurité a trouvé {} dans « {name} ». Une fois activé, Claude Code, Codex, Copilot et Gemini peuvent suivre ses instructions et lancer ce qu'il contient. Ne l'activez que si vous avez vérifié ces points :",
                        "The security check found {} in « {name} ». Once switched on, Claude Code, Codex, Copilot and Gemini can follow its instructions and run what it holds. Only switch it on if you checked these points:",
                        r.summary()
                    ))
                    .size(super::style::SMALL)
                    .color(super::style::RED),
                )
                .wrap(),
            );
            for (danger, line) in scan_lines(r, 6) {
                ui.add(
                    egui::Label::new(
                        RichText::new(line)
                            .size(super::style::SMALL)
                            .color(if danger { super::style::RED } else { t.secondary }),
                    )
                    .wrap(),
                );
            }
            ui.add_space(6.0);
            (yes, no) = risky_buttons(ui, crate::tr!("Activer quand même", "Switch on anyway"), t, l);
        });
    (yes, no)
}

/// A tool rule a skill allows (`allowed-tools`, as Claude Code writes it), in words:
/// « Bash(python3 scripts/x.py:*) » → « lancer python3 scripts/x.py … »; None: a rule these
/// words don't know, shown as it is.
fn tool_rule_words(rule: &str) -> Option<String> {
    let r = rule.trim();
    let name = r.split('(').next().unwrap_or("").trim();
    let inner = r
        .strip_prefix(name)
        .and_then(|x| x.trim_start().strip_prefix('('))
        .and_then(|x| x.strip_suffix(')'))
        .map(str::trim)
        .filter(|i| !i.is_empty() && *i != "*" && *i != ":*");
    let what = match (name, inner) {
        ("Bash" | "PowerShell", None) => {
            crate::tr!("lancer n'importe quelle commande", "run any command").to_string()
        }
        ("Bash" | "PowerShell", Some(i)) => match i.strip_suffix(":*").or(i.strip_suffix(" *")) {
            Some(start) => crate::trf!(
                "lancer « {} … »",
                "run « {} … »",
                start.trim()
            ),
            None => crate::trf!("lancer « {i} »", "run « {i} »"),
        },
        ("Read", None) => crate::tr!("lire des fichiers", "read files").to_string(),
        ("Read", Some(i)) => crate::trf!("lire {i}", "read {i}"),
        ("Write" | "Edit" | "MultiEdit", None) => {
            crate::tr!("modifier des fichiers", "change files").to_string()
        }
        ("Write" | "Edit" | "MultiEdit", Some(i)) => crate::trf!("modifier {i}", "change {i}"),
        ("Glob" | "Grep", _) => {
            crate::tr!("chercher dans les fichiers", "search the files").to_string()
        }
        ("WebFetch", _) => crate::tr!("lire des pages web", "read web pages").to_string(),
        ("WebSearch", _) => crate::tr!("chercher sur le web", "search the web").to_string(),
        _ => return None,
    };
    Some(what)
}

/// Under a confirmation of what passes over a danger or can't be undone: « Annuler » first,
/// focused for the keyboard when nothing else is, then `label` in red. Gives (confirmed,
/// cancelled).
fn risky_buttons(ui: &mut egui::Ui, label: &str, t: &Tone, l: &Look) -> (bool, bool) {
    ui.horizontal(|ui| {
        let cancel = crate::tr!("Annuler", "Cancel");
        let r = button(ui, cancel, t, l);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, cancel));
        if ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        let no = r.clicked();
        let yes = super::settings::danger_button(ui, label, t).clicked();
        (yes, no)
    })
    .inner
}

/// Under a skill of Orchestra: « Utilisable en session autonome », ticked only once validated
/// (`skills::autonomous`) — not while its confirmation is open — and where it stands. A skill
/// whose security check found a danger can't be ticked, and says so next to the box. Gives the
/// box's new state when clicked.
fn autonomous_toggle(
    ui: &mut egui::Ui,
    a: &crate::skills::github::Added,
    busy: bool,
    t: &Tone,
) -> Option<bool> {
    use crate::skills::autonomous;
    let validated = autonomous::validated_as_listed(&a.fetched);
    let danger = a
        .fetched
        .scan
        .as_ref()
        .is_some_and(|r| r.verdict() == crate::skills::scan::Verdict::Danger);
    let mut ticked = validated;
    let mut out = None;
    ui.horizontal(|ui| {
        let label = RichText::new(crate::tr!(
            "Utilisable en session autonome",
            "Usable in autonomous sessions"
        ))
        .size(super::style::SMALL)
        .color(t.secondary);
        let r = ui.add_enabled(!busy && (!danger || validated), egui::Checkbox::new(&mut ticked, label));
        let r = if danger {
            r.on_disabled_hover_text(crate::tr!(
                "La vérification de sécurité a trouvé un danger dans ce skill : il ne peut pas servir dans les sessions autonomes, où personne ne surveille.",
                "The security check found a danger in this skill: it can't be used in autonomous sessions, where nobody watches."
            ))
        } else {
            r.on_hover_text(crate::tr!(
                "Les sessions autonomes d'Orchestra ne chargent aucun skill, sauf ceux validés ici, un par un. Avant de valider, Orchestra montre ses outils et ce qu'il peut exécuter.",
                "Orchestra's autonomous sessions load no skill, except those validated here, one by one. Before validating, Orchestra shows its tools and what it can run."
            ))
        };
        if r.changed() {
            out = Some(ticked);
        }
        let small =
            |text: &str, color: Color32| RichText::new(text).size(super::style::SMALL).color(color);
        if danger && !validated {
            // The box is greyed: why, in words, not only on hover.
            ui.label(small(
                crate::tr!(
                    "bloqué : la vérification de sécurité a trouvé un danger",
                    "blocked: the security check found a danger"
                ),
                t.secondary,
            ));
        } else if validated {
            ui.label(small(
                crate::tr!("proposé aux sessions autonomes", "offered to autonomous sessions"),
                super::style::GREEN,
            ));
        } else if autonomous::lapsed_as_listed(&a.fetched) {
            ui.label(small(
                crate::tr!(
                    "ses fichiers ont changé depuis la validation : à valider de nouveau",
                    "its files changed since it was validated: to validate again"
                ),
                super::style::ORANGE,
            ));
        }
    });
    out
}

/// Under a skill of Orchestra (`name`, holding `c`) the person ticked « Utilisable en session
/// autonome »: what the autonomous sessions will be able to do with it, its allowed tools
/// first, then « Rendre utilisable » and « Annuler ». Gives (confirmed, cancelled).
fn autonomous_confirmation(
    ui: &mut egui::Ui,
    name: &str,
    c: &crate::skills::preview::Contents,
    t: &Tone,
    l: &Look,
) -> (bool, bool) {
    let (mut yes, mut no) = (false, false);
    let text = |ui: &mut egui::Ui, s: String, color: Color32| {
        ui.add(egui::Label::new(RichText::new(s).size(super::style::SMALL).color(color)).wrap());
    };
    ui.add_space(4.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, super::style::ORANGE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            text(
                ui,
                crate::trf!(
                    "Rendre « {name} » utilisable dans les sessions autonomes ? Elles tournent sans personne pour surveiller : une fois validé, ce skill leur est proposé et elles peuvent suivre ses instructions. Seule cette version est validée.",
                    "Make « {name} » usable in autonomous sessions? They run with nobody watching: once validated, this skill is offered to them and they can follow its instructions. Only this version is validated."
                ),
                t.text,
            );
            ui.add_space(4.0);
            if c.allowed_tools.is_empty() {
                text(
                    ui,
                    crate::tr!(
                        "Outils autorisés : aucun. Les sessions gardent leurs propres règles.",
                        "Allowed tools: none. The sessions keep their own rules."
                    )
                    .to_string(),
                    t.secondary,
                );
            } else {
                text(
                    ui,
                    crate::tr!(
                        "Ce qu'il permet de faire sans demander dans les sessions autonomes de Claude Code (les commandes qu'Orchestra refuse, comme git push, restent refusées) :",
                        "What it lets Claude Code's autonomous sessions do without asking (the commands Orchestra refuses, such as git push, stay refused):"
                    )
                    .to_string(),
                    t.secondary,
                );
                for tool in c.allowed_tools.iter().take(20) {
                    // In words, the rule as the AI reads it after, fainter.
                    ui.horizontal_wrapped(|ui| {
                        // Rows as tall as their text, like the sentences around them.
                        ui.spacing_mut().interact_size.y = 0.0;
                        let wide = crate::skills::autonomous::wide(tool);
                        let words = tool_rule_words(tool);
                        let color = if wide { super::style::RED } else { t.text };
                        let small = |s: String, c: Color32| {
                            RichText::new(s).size(super::style::SMALL).color(c)
                        };
                        match words {
                            Some(w) => {
                                ui.label(small(format!("• {w}"), color));
                                ui.label(small(tool.clone(), t.tertiary));
                            }
                            None => {
                                ui.label(small(format!("• {tool}"), color));
                            }
                        }
                    });
                }
                if c.allowed_tools.len() > 20 {
                    let n = c.allowed_tools.len() - 20;
                    text(ui, crate::trf!("… et {n} autre(s)", "… and {n} more"), t.secondary);
                }
            }
            let files: Vec<String> = c.runnable().map(|f| f.path.clone()).collect();
            let mut runs: Vec<(&str, String)> = Vec::new();
            if !files.is_empty() {
                runs.push((crate::tr!("Scripts et programmes", "Scripts and programs"), joined(&files, 8)));
            }
            if !c.commands.is_empty() {
                runs.push((
                    crate::tr!("Commandes que ses instructions font lancer", "Commands its instructions have run"),
                    joined(&c.commands, 10),
                ));
            }
            if !c.load_commands.is_empty() {
                runs.push((
                    crate::tr!(
                        "Commandes prévues au chargement (montrées à l'IA, jamais lancées par Orchestra)",
                        "Commands meant for loading (shown to the AI, never run by Orchestra)"
                    ),
                    joined(&c.load_commands, 6),
                ));
            }
            if c.hooks {
                runs.push((
                    crate::tr!("Déclencheurs (hooks)", "Triggers (hooks)"),
                    crate::tr!(
                        "pas installés dans les sessions autonomes",
                        "not installed in autonomous sessions"
                    )
                    .to_string(),
                ));
            }
            for (title, what) in runs {
                text(ui, format!("{title} : {what}"), t.secondary);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                yes = button(
                    ui,
                    crate::tr!("Rendre utilisable", "Make usable"),
                    t,
                    l,
                )
                .clicked();
                no = cancel_button(ui, t, l);
            });
        });
    (yes, no)
}

/// Under a skill of Orchestra (`name`) the person asked to remove, switched on for `agents`
/// (empty: switched off everywhere): what removing it does, then « Retirer » or « Annuler ».
/// Gives (removed, cancelled).
fn removal_confirmation(
    ui: &mut egui::Ui,
    name: &str,
    agents: &str,
    t: &Tone,
    l: &Look,
) -> (bool, bool) {
    let (mut yes, mut no) = (false, false);
    ui.add_space(4.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, super::style::RED.gamma_multiply(0.45)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(removal_sentence(name, agents))
                        .size(super::style::SMALL)
                        .color(t.secondary),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            (yes, no) = risky_buttons(
                ui,
                &crate::trf!("Retirer « {name} »", "Remove « {name} »"),
                t,
                l,
            );
        });
    (yes, no)
}

/// What removing the skill `name` from Orchestra does, `agents` being the AIs it is switched
/// on for (empty: none).
fn removal_sentence(name: &str, agents: &str) -> String {
    if agents.is_empty() {
        crate::trf!(
            "Retirer « {name} » d'Orchestra ? Il n'est activé pour aucune IA : sa copie est supprimée de cet ordinateur. Vous pourrez l'ajouter de nouveau.",
            "Remove « {name} » from Orchestra? It is switched on for no AI: its copy is deleted from this computer. You can add it again."
        )
    } else {
        crate::trf!(
            "Retirer « {name} » d'Orchestra ? Il est retiré de toutes les IA ({agents}), pour tous les projets et dans chaque projet, puis sa copie est supprimée de cet ordinateur. Les sessions en cours peuvent l'avoir déjà lu. Vous pourrez l'ajouter de nouveau.",
            "Remove « {name} » from Orchestra? It is removed from every AI ({agents}), for all projects and in each project, then its copy is deleted from this computer. Running sessions may have read it already. You can add it again."
        )
    }
}

/// The menu of « Activer ▾ » on a skill of Orchestra: « Tous les projets », then each project
/// with a folder (`projects`: its id, title and where the skill stands in its folder), the
/// places where it is switched on ticked. Gives the one clicked: (None for all projects or the
/// project's id, switch it on: true, off: false).
fn switch_menu(
    btn: &egui::Response,
    spots: &[(crate::skills::link::Root, crate::skills::link::Spot)],
    projects: &[(String, String, &Spots)],
    t: &Tone,
) -> Option<(Option<String>, bool)> {
    use super::conversation::menu_row;
    let mut chosen = None;
    egui::Popup::menu(btn)
        .id(btn.id.with("skill-switch"))
        .show(|ui| {
            const W: f32 = 300.0;
            ui.set_width(W);
            // Each row says what a click does: a row already ticked switches off.
            let on = any_on(spots);
            let all = switch_menu_label(None, on);
            if menu_row(ui, &all, "", &all, on, W, t).clicked() {
                chosen = Some((None, !on));
                ui.close();
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(crate::tr!("Un seul projet", "One project only"))
                    .size(11.5)
                    .color(t.tertiary),
            );
            if projects.is_empty() {
                ui.label(
                    RichText::new(crate::tr!(
                        "Aucun projet n'a de dossier sur cet ordinateur.",
                        "No project has a folder on this computer."
                    ))
                    .size(12.0)
                    .color(t.tertiary),
                );
            }
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for (id, title, s) in projects {
                        let on = any_on(s);
                        let name = switch_menu_label(Some(title), on);
                        let detail = if on {
                            crate::tr!("désactiver", "switch off")
                        } else {
                            crate::tr!("activer", "switch on")
                        };
                        if menu_row(ui, title, detail, &name, on, W, t).clicked() {
                            chosen = Some((Some(id.clone()), !on));
                            ui.close();
                        }
                    }
                });
        });
    chosen
}

/// What a row of the menu « Pour un projet ▾ » does for all projects (`project` None) or for
/// the project titled `project`, the skill being switched on there (`on`) or not.
fn switch_menu_label(project: Option<&str>, on: bool) -> String {
    match (project, on) {
        (None, false) => crate::tr!("Activer pour tous les projets", "Switch on for all projects").into(),
        (None, true) => {
            crate::tr!("Désactiver pour tous les projets", "Switch off for all projects").into()
        }
        (Some(title), false) => crate::trf!(
            "Activer pour le projet « {title} »",
            "Switch on for the project « {title} »"
        ),
        (Some(title), true) => crate::trf!(
            "Désactiver pour le projet « {title} »",
            "Switch off for the project « {title} »"
        ),
    }
}

/// Once a skill is switched off for all projects (`project` None) or for the project titled
/// `project`: what it means, `global` saying it is still switched on for all projects and
/// `still` the projects it is still switched on for (« « Site » »).
fn switched_off_sentence(
    name: &str,
    project: Option<&str>,
    global: bool,
    still: &[String],
) -> String {
    match project {
        None if still.is_empty() => crate::trf!(
            "« {name} » est désactivé : les IA ne le liront plus à partir de leur prochaine session. Il reste dans Orchestra.",
            "« {name} » is switched off: the AIs no longer read it from their next session. It stays in Orchestra."
        ),
        None => {
            let list = still.join(", ");
            if still.len() == 1 {
                crate::trf!(
                    "« {name} » est désactivé pour tous les projets, mais reste activé pour le projet {list}.",
                    "« {name} » is switched off for all projects, but stays switched on for the project {list}."
                )
            } else {
                crate::trf!(
                    "« {name} » est désactivé pour tous les projets, mais reste activé pour les projets {list}.",
                    "« {name} » is switched off for all projects, but stays switched on for the projects {list}."
                )
            }
        }
        Some(title) if global => crate::trf!(
            "« {name} » est désactivé pour le projet « {title} », mais il reste activé pour tous les projets : les IA le lisent encore dans celui-ci. Désactivez-le pour tous les projets pour qu'elles ne le lisent plus.",
            "« {name} » is switched off for the project « {title} », but it stays switched on for all projects: the AIs still read it in this one. Switch it off for all projects so that they no longer read it."
        ),
        Some(title) => crate::trf!(
            "« {name} » est désactivé pour le projet « {title} » : les IA ne l'y liront plus à partir de leur prochaine session. Il reste dans Orchestra.",
            "« {name} » is switched off for the project « {title} »: the AIs no longer read it there from their next session. It stays in Orchestra."
        ),
    }
}

/// The AIs whose folder holds the skill as `want` says, in `Agent::ALL` order:
/// « Claude Code, Codex, Gemini ».
fn agents_at(
    spots: &[(crate::skills::link::Root, crate::skills::link::Spot)],
    want: crate::skills::link::Spot,
) -> String {
    let mut out: Vec<crate::skills::Agent> = spots
        .iter()
        .filter(|(_, s)| *s == want)
        .flat_map(|(r, _)| r.agents.iter().copied())
        .collect();
    out.sort();
    out.dedup();
    out.iter().map(|a| a.label()).collect::<Vec<_>>().join(", ")
}

/// Why a skill of Orchestra wasn't switched on, for the person.
fn refused_note(name: &str, why: &crate::skills::link::Refused) -> String {
    use crate::skills::link::Refused;
    match why {
        Refused::NotScanned => crate::trf!(
            "« {name} » n'a pas encore passé la vérification de sécurité actuelle. Elle est refaite dans un instant : lisez son résultat, puis activez-le.",
            "« {name} » hasn't gone through the current security check yet. It runs again in a moment: read its result, then switch it on."
        ),
        Refused::Changed => crate::trf!(
            "Les fichiers de « {name} » ont changé depuis sa vérification de sécurité. Elle est refaite dans un instant : lisez son résultat, puis activez-le.",
            "The files of « {name} » changed since its security check. It runs again in a moment: read its result, then switch it on."
        ),
        Refused::Danger => crate::trf!(
            "La vérification de sécurité a trouvé un danger dans « {name} » : confirmez avant de l'activer.",
            "The security check found a danger in « {name} »: confirm before switching it on."
        ),
        Refused::Nowhere(e) if e.is_empty() => crate::trf!(
            "« {name} » n'est activé pour aucune IA : chacune a déjà un autre skill de ce nom.",
            "« {name} » is switched on for no AI: each already has another skill of that name."
        ),
        Refused::Nowhere(e) => crate::trf!(
            "« {name} » n'a pas pu être activé : {e}",
            "« {name} » couldn't be switched on: {e}"
        ),
    }
}

/// A skill's switch, named for screen readers: on for all projects (`on`), greyed when
/// `enabled` is false. Gives the response, changed when clicked.
fn skill_switch(
    ui: &mut egui::Ui,
    name: &str,
    on: &mut bool,
    enabled: bool,
    l: &Look,
) -> egui::Response {
    let label = crate::trf!(
        "Activer « {name} » pour tous les projets",
        "Switch « {name} » on for all projects"
    );
    let state = *on;
    let r = ui
        .add_enabled_ui(enabled, |ui| super::settings::switch(ui, on, l))
        .inner;
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, state, &label));
    r
}

/// At the left of a skill of Orchestra's switch, when it is switched on for some projects only
/// (`projects`, their titles) and not for all: where it is.
fn project_only_line(global: bool, projects: &[String]) -> Option<String> {
    match projects {
        _ if global => None,
        [] => None,
        [title] => Some(crate::trf!("projet « {title} »", "project « {title} »")),
        _ => {
            let n = projects.len();
            Some(crate::trf!("{n} projets", "{n} projects"))
        }
    }
}

/// The details of a skill, under its line: indented to its name.
fn skill_details(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 28,
            right: 6,
            top: 6,
            bottom: 16,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            add(ui);
        });
}

/// A skill recommended for a project, on one row: what it brings and what calls for it, and
/// the button that shows it before it is added, or switches it on when it is already in
/// Orchestra. Gives whether the button was clicked (`free`: it can be).
fn recommendation_row(
    ui: &mut egui::Ui,
    r: &crate::skills::recommend::Recommendation,
    installing: bool,
    free: bool,
    t: &Tone,
    l: &Look,
) -> bool {
    let desc = format!("{} · {}\n{}", r.what, r.why, trust_line(r));
    let repo = r.skill.repo;
    let (label, hover) = if r.have.is_some() {
        (
            crate::tr!("Activer pour ce projet", "Switch on for this project"),
            crate::trf!(
                "Déjà dans Orchestra, depuis {repo}. Les IA le liront dans ce projet seulement.",
                "Already in Orchestra, from {repo}. The AIs will read it in this project only."
            ),
        )
    } else {
        (
            crate::tr!("Voir et ajouter…", "See and add…"),
            crate::trf!(
                "Récupéré depuis {repo} à votre clic : vous voyez ses fichiers et sa vérification de sécurité avant de l'ajouter.",
                "Fetched from {repo} when you click: you see its files and its security check before adding it."
            ),
        )
    };
    let mut clicked = false;
    row(ui, r.skill.name(), &desc, t, |ui| {
        if installing {
            ui.add(egui::Spinner::new().size(16.0));
        } else {
            let b = ui.add_enabled_ui(free, |ui| button(ui, label, t, l)).inner;
            clicked = b.on_hover_text(hover).clicked() && free;
        }
        if let Some(scan) = r.record.as_ref().and_then(|f| f.scan.as_ref()) {
            scan_badge(ui, scan);
        }
    });
    clicked
}

/// What ranks a recommended skill, next to its security badge: who publishes it, its licence
/// and its repository's date, as far as they are known.
fn trust_line(r: &crate::skills::recommend::Recommendation) -> String {
    use crate::skills::trust::Licence;
    let mut out = vec![r.skill.author().to_string()];
    if let Some(f) = r.record.as_ref().map(|f| &f.facts) {
        match &f.licence {
            Licence::Open(name) => out.push(crate::trf!("licence {name}", "{name} licence")),
            Licence::Limited => {
                out.push(crate::tr!("licence restreinte", "restricted licence").into())
            }
            Licence::Unknown => {}
        }
        if f.updated_at > 0 {
            let day = super::ai_ui::date_label((f.updated_at / 86_400) as i64);
            out.push(crate::trf!(
                "dépôt mis à jour le {day}",
                "repository updated on {day}"
            ));
        }
    }
    out.join(" · ")
}

/// The skills the AIs read in the project `id`: Orchestra's switched on for it or for all
/// projects, and those of the AIs' own folders (`installed`); the copies of a name are one.
fn active_skills(
    s: &SkillAdd,
    installed: &[crate::skills::Skill],
    id: &str,
) -> Vec<crate::skills::overlap::Active> {
    use crate::skills::{Scope, link::Spot, overlap::Active};
    let ours = s.added.iter().filter_map(|a| {
        let here = s.project_spots.get(&a.dir).into_iter().flatten();
        let here = here.filter(|(project, _)| project == id).map(|(_, sp)| sp);
        let agents: Vec<_> = here
            .chain(s.spots.get(&a.dir))
            .flatten()
            .filter(|(_, spot)| *spot == Spot::On)
            .flat_map(|(root, _)| root.agents.clone())
            .collect();
        let scan = a.fetched.scan.as_ref();
        (!agents.is_empty()).then(|| Active {
            name: a.fetched.name.clone(),
            description: a.description.clone(),
            agents,
            paths: vec![a.dir.clone()],
            fingerprint: scan.map(|r| r.fingerprint.clone()).unwrap_or_default(),
            chosen: true,
            on_request: s.on_request.contains(&a.dir),
        })
    });
    let theirs = installed
        .iter()
        .filter(|k| !matches!(&k.scope, Scope::Project { id: other, .. } if other != id))
        .map(|k| Active {
            name: k.name.clone(),
            description: k.description.clone(),
            agents: k.agents.clone(),
            paths: k.paths.clone(),
            fingerprint: String::new(),
            chosen: k.origin == crate::skills::Origin::Installed,
            on_request: false,
        });
    let mut out: Vec<Active> = Vec::new();
    for mut skill in ours.chain(theirs) {
        let name = skill.name.to_lowercase();
        match out.iter_mut().find(|o| o.name.to_lowercase() == name) {
            Some(same) => {
                same.agents.append(&mut skill.agents);
                same.paths.append(&mut skill.paths);
                same.chosen |= skill.chosen;
                same.on_request &= skill.on_request;
            }
            None => out.push(skill),
        }
    }
    for skill in &mut out {
        skill.agents.sort();
        skill.agents.dedup();
    }
    out
}

/// The names of `skills` and of their folders, in lower case.
fn active_names(skills: &[crate::skills::overlap::Active]) -> std::collections::HashSet<String> {
    let folder = |p: &std::path::PathBuf| Some(p.file_name()?.to_string_lossy().to_lowercase());
    skills
        .iter()
        .flat_map(|s| {
            let folders = s.paths.iter().filter_map(folder);
            folders.chain([s.name.to_lowercase()])
        })
        .collect()
}

/// The skills active together in a project: those of a same category, which may do the same
/// work, then, once the AI compared them (`found`), the pairs it says get in each other's way.
/// Between them, a warning when an AI reads too many (`overlap::crowded`). Nothing when no AI
/// reads two of them. Gives whether « Comparer » was clicked (`busy`: a comparison runs, for
/// this project or another).
fn overlap_row(
    ui: &mut egui::Ui,
    skills: &[crate::skills::overlap::Active],
    found: Option<&Result<Vec<crate::skills::overlap::Clash>, String>>,
    busy: bool,
    t: &Tone,
    l: &Look,
) -> bool {
    use crate::skills::overlap;
    if !overlap::comparable(skills) {
        return false;
    }
    let desc = match found {
        Some(Ok(list)) if list.is_empty() => crate::tr!(
            "L'IA n'a trouvé ni doublon ni contradiction.",
            "The AI found no duplicate and no contradiction."
        )
        .to_string(),
        Some(Ok(_)) => crate::tr!(
            "D'après l'IA, ces skills se gênent. À vous de voir lequel garder.",
            "According to the AI, these skills get in each other's way. Which one to keep is up to you."
        )
        .to_string(),
        _ => {
            let same: Vec<String> = overlap::same_category(skills)
                .into_iter()
                .map(|(c, names)| format!("{} : {}", c.label(), joined(&names, 4)))
                .collect();
            if same.is_empty() {
                crate::tr!(
                    "Vos skills activés ont chacun leur rôle.",
                    "Each of your active skills has its own role."
                )
                .to_string()
            } else {
                crate::trf!(
                    "Du même domaine, certains font peut-être double emploi. « Comparer » fait vérifier par une IA.\n{}",
                    "In the same field, some may do the same work. « Compare » has an AI check.\n{}",
                    same.join("\n")
                )
            }
        }
    };
    let mut clicked = false;
    let title = crate::tr!("Faire le tri", "Tidying up");
    row(ui, title, &desc, t, |ui| {
        if busy {
            ui.add(egui::Spinner::new().size(16.0));
        } else {
            clicked = button(ui, crate::tr!("Comparer", "Compare"), t, l)
                .on_hover_text(crate::tr!(
                    "L'IA des petites tâches lit les consignes de ces skills et signale les doublons et les contradictions. Elle ne change rien.",
                    "The AI for small tasks reads these skills' instructions and reports duplicates and contradictions. It changes nothing."
                ))
                .clicked();
        }
    });
    let mut line = |text: String, color: Color32| {
        let text = RichText::new(text).size(super::style::SMALL).color(color);
        ui.add(egui::Label::new(text).wrap());
    };
    let crowded: Vec<String> = overlap::crowded(skills)
        .into_iter()
        .map(|(a, n)| format!("{} {n}", a.label()))
        .collect();
    if !crowded.is_empty() {
        line(
            crate::trf!(
                "Beaucoup de skills à départager : {}. Au-delà de {}, une IA se trompe plus souvent : éteignez ceux qui ne vous servent pas.",
                "Many skills to choose among: {}. Beyond {}, an AI picks the wrong one more often: switch off those you don't use.",
                crowded.join(", "),
                overlap::CROWD
            ),
            t.secondary,
        );
    }
    match found {
        Some(Ok(list)) => {
            for c in list {
                let (kind, a, b) = (c.kind.label(), &c.a, &c.b);
                line(
                    crate::trf!("{kind} : {a} et {b}", "{kind}: {a} and {b}"),
                    super::style::ORANGE,
                );
                line(c.why.clone(), t.secondary);
            }
        }
        Some(Err(e)) => line(
            crate::trf!("Comparaison impossible : {e}", "Couldn't compare: {e}"),
            super::style::RED,
        ),
        None => {}
    }
    clicked
}

/// `text` on one line, cut after `max` characters with « … ».
fn cut_chars(text: &str, max: usize) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max {
        return one;
    }
    let cut: String = one.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

// ---------------------------------------------------------------- the section

impl NotesApp {
    /// Opens Settings › Skills, on its suggestions, scrolled down to the packs of skills.
    pub(super) fn show_skill_packs(&mut self) {
        self.skill_add.reveal_packs = true;
        self.skill_add.page = list::Tab::Ideas;
        self.open_settings(SettingsTab::Skills);
    }

    /// Opens Settings › Skills.
    pub(super) fn show_skills(&mut self) {
        self.open_settings(SettingsTab::Skills);
    }

    /// The projects with a folder set (on this computer or not).
    pub(super) fn project_folders(&self) -> Vec<crate::skills::ProjectFolder> {
        self.ws
            .projects()
            .into_iter()
            .filter_map(|p| {
                let folder = p.project.as_ref()?.folder.trim();
                (!folder.is_empty()).then(|| crate::skills::ProjectFolder {
                    id: p.id.clone(),
                    title: p.title.clone(),
                    folder: crate::data_folder::expand(folder),
                })
            })
            .collect()
    }

    /// Reads again the skills of Orchestra and where each stands, for all projects and in
    /// each of `projects` whose folder is on this computer.
    fn read_added_skills(&mut self, projects: Vec<crate::skills::ProjectFolder>) {
        // A skill is switched on only in a project whose folder is on this computer.
        self.skill_add.projects = projects.into_iter().filter(|p| p.folder.is_dir()).collect();
        let store = crate::skills::github::store_dir();
        self.skill_add.added = crate::skills::github::added(&store);
        self.skill_add.on_request = self
            .skill_add
            .added
            .iter()
            .filter(|a| {
                let text = std::fs::read_to_string(a.dir.join("SKILL.md"));
                text.is_ok_and(|text| crate::skills::only_on_request(&text))
            })
            .map(|a| a.dir.clone())
            .collect();
        self.skill_add.refresh_spots(&store);
    }

    /// The skills of Orchestra for the « … › Skills » menu of the project `page_id`, read again
    /// when they are older than a few seconds or were read for another project.
    pub(super) fn project_skills(&mut self, page_id: &str) -> ProjectSkills {
        if let Some((id, at, got)) = &self.skill_add.for_project
            && id == page_id
            && at.elapsed() < Duration::from_secs(SKILLS_REFRESH_SECS)
        {
            return got.clone();
        }
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let got = project_skill_list(&self.skill_add, page_id);
        self.skill_add.for_project = Some((page_id.to_string(), Instant::now(), got.clone()));
        got
    }

    /// The skills of Orchestra as last read for a project's menu, if they were for `page_id`.
    pub(super) fn project_skills_seen(&self, page_id: &str) -> Option<ProjectSkills> {
        self.skill_add
            .for_project
            .as_ref()
            .filter(|(id, _, _)| id == page_id)
            .map(|(_, _, got)| got.clone())
    }

    /// « … › Skills » on a project's page: switches the skill of Orchestra in `dir` on (`on`)
    /// or off for the project `page_id` only, then says what it gave. A danger found by its
    /// scan is confirmed in Settings › AI › Skills, opened on it.
    pub(super) fn switch_project_skill(&mut self, page_id: &str, dir: &std::path::Path, on: bool) {
        // Read now: the skill or the project's folder may have changed since the menu showed.
        let projects = self.project_folders();
        self.read_added_skills(projects);
        self.skill_add.for_project = None;
        let Some(i) = self.skill_add.added.iter().position(|a| a.dir == dir) else {
            self.fail(crate::tr!(
                "Ce skill n'est plus dans Orchestra.",
                "This skill is no longer in Orchestra."
            ));
            return;
        };
        if !self.skill_add.projects.iter().any(|p| p.id == page_id) {
            self.fail(crate::tr!(
                "Le dossier de ce projet n'est pas sur cet ordinateur : un skill ne peut pas y être activé.",
                "This project's folder isn't on this computer: a skill can't be switched on in it."
            ));
            return;
        }
        self.skill_add.switch_note = None;
        self.switch_skill(i, Some(page_id.to_string()), on, false);
        if self.skill_add.confirm.as_ref().is_some_and(|c| c.0 == dir) {
            // Its confirmation shows under its line in the settings, scrolled to.
            self.skill_add.reveal_confirm = true;
            self.skill_add.page = list::Tab::Yours;
            self.open_settings(SettingsTab::Skills);
            return;
        }
        match self.skill_add.switch_note.take() {
            Some((_, true, sentence)) => self.ack(sentence),
            Some((_, false, sentence)) => self.fail(sentence),
            None => {}
        }
    }

    /// « Créer le skill » under a recurring lesson of the project `page_id` (`on`): its skill
    /// written into Orchestra, scanned as copied (`skills::lesson::write`), then switched on for
    /// that project only, as « … › Skills » does: a danger found by the scan opens its
    /// confirmation in Settings › Skills. « Annuler » (not `on`): the skill removed, from every
    /// AI and from Orchestra.
    pub(super) fn lesson_skill(
        &mut self,
        page_id: &str,
        lesson: &crate::model::RecurringLesson,
        on: bool,
    ) {
        use crate::skills::lesson;
        let root = lesson::root();
        let projects = self.project_folders();
        self.read_added_skills(projects);
        self.skill_add.for_project = None;
        if !on {
            let found = lesson::find(&self.skill_add.added, &root, lesson).map(|a| a.dir.clone());
            if let Some(dir) = found {
                self.remove_skill(&dir);
                match self.skill_add.removed_note.take() {
                    Some((true, sentence)) => self.ack(sentence),
                    Some((false, sentence)) => {
                        self.fail(sentence);
                        return;
                    }
                    None => {}
                }
            }
            lesson::forget(&root, lesson);
            return;
        }
        let Some(title) = self.ws.page(page_id).map(|p| p.title.clone()) else {
            return;
        };
        // It is switched on in the project's folder, which must be on this computer.
        if !self.skill_add.projects.iter().any(|p| p.id == page_id) {
            self.fail(crate::tr!(
                "Le dossier de ce projet n'est pas sur cet ordinateur : le skill de cette leçon n'est pas écrit.",
                "This project's folder isn't on this computer: this lesson's skill isn't written."
            ));
            return;
        }
        let store = crate::skills::github::store_dir();
        match lesson::write(&root, &store, lesson, &title) {
            Ok(added) => self.switch_project_skill(page_id, &added.dir, true),
            Err(e) => self.fail(crate::trf!(
                "Le skill de cette leçon n'est pas écrit : {e}",
                "This lesson's skill isn't written: {e}"
            )),
        }
    }

    /// Settings › Skills: what a skill is, then two tabs — « Vos skills », the list to search and
    /// switch, and « Suggestions », what to add or tidy up for a project. Read again every few
    /// seconds while shown.
    pub(super) fn skills_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        super::settings::page_title(
            ui,
            "Skills",
            crate::tr!(
                "Un skill est une fiche de consignes : il apprend à vos IA à bien faire une tâche précise, comme relire du code ou remplir un PDF. Activé, elles s'en servent ; éteint, elles l'ignorent.",
                "A skill is a sheet of instructions: it teaches your AIs to do one precise task well, like reviewing code or filling in a PDF. Switched on, they use it; switched off, they ignore it."
            ),
            t,
        );
        let stale = self
            .skills_seen
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(SKILLS_REFRESH_SECS));
        if stale {
            let projects = self.project_folders();
            self.skills_seen = Some((Instant::now(), crate::skills::installed(&projects)));
            self.read_added_skills(projects);
            self.skill_add.known = crate::skills::trust::load();
            ui.ctx()
                .request_repaint_after(Duration::from_secs(SKILLS_REFRESH_SECS));
        }
        self.skill_received(ui.ctx());
        let new_ui = self.ws.settings.new_ui;
        if new_ui {
            let yours =
                self.skill_add.added.len() + self.skills_seen.as_ref().map_or(0, |(_, s)| s.len());
            let lessons = self.lessons_to_keep(ui.ctx());
            let waiting = lessons.iter().filter(|k| k.answer.is_none()).count();
            list::kit_tabs(ui, &mut self.skill_add.page, yours, waiting);
            ui.add_space(14.0);
            if self.skill_add.page == list::Tab::Lessons {
                self.lessons_tab(ui, &lessons, t, l);
            }
        } else {
            // The lessons are a tab of the new interface only.
            if self.skill_add.page == list::Tab::Lessons {
                self.skill_add.page = list::Tab::Yours;
            }
            list::tabs(ui, &mut self.skill_add.page, t, l);
            ui.add_space(14.0);
        }
        match self.skill_add.page {
            list::Tab::Yours => {
                if new_ui {
                    self.resembling_banner(ui, t, l);
                }
                self.your_skills(ui, t, l)
            }
            list::Tab::Ideas => {
                self.skill_recommendations(ui, t, l);
                self.skill_packs(ui, t, l);
            }
            list::Tab::Lessons => {}
        }
        self.skill_add_window(ui.ctx(), t, l);
    }

    /// The recurring lessons of every project (`recurring_lessons`), with each project and the
    /// person's answer to « En faire un skill ? ».
    fn lessons_to_keep(&self, ctx: &egui::Context) -> Vec<LessonToKeep> {
        let mut out = Vec::new();
        for p in self.ws.projects() {
            let Some(pr) = p.project.as_ref() else {
                continue;
            };
            let page = self.ws.lessons_page(&p.id);
            for lesson in self.recurring_lessons(ctx, &p.id, page.as_deref()) {
                out.push(LessonToKeep {
                    project: p.id.clone(),
                    title: p.title.clone(),
                    read_only: pr.read_only,
                    answer: pr.lesson_skill(&lesson.blocks),
                    lesson,
                });
            }
        }
        out
    }

    /// The tab « Leçons à garder »: the lessons that keep coming back in a project's sessions,
    /// by project, each with « Créer le skill » and « Non merci », or the answer given and how
    /// to take it back, as under the project's Lessons block. Those waiting for an answer
    /// first; those refused greyed.
    fn lessons_tab(&mut self, ui: &mut egui::Ui, lessons: &[LessonToKeep], t: &Tone, l: &Look) {
        let small = |text: &str, color: Color32| {
            egui::Label::new(RichText::new(text).size(super::style::SMALL).color(color)).wrap()
        };
        ui.add(small(
            crate::tr!(
                "Les leçons qui reviennent dans plusieurs sessions d'un projet. En faire un skill du projet : ses sessions le liront au lieu de la réapprendre.",
                "The lessons that come back in several sessions of a project. Make one a skill of the project: its sessions will read it instead of learning it again."
            ),
            t.secondary,
        ));
        if lessons.is_empty() {
            ui.add_space(14.0);
            ui.add(small(
                &crate::trf!(
                    "Aucune leçon ne revient encore. Une leçon est proposée ici dès qu'elle revient dans {} sessions d'un même projet.",
                    "No lesson comes back yet. A lesson is offered here once it comes back in {} sessions of the same project.",
                    crate::model::RECURRING_SESSIONS
                ),
                t.tertiary,
            ));
            return;
        }
        // (index in `lessons`, the answer to keep, the skill to write: true, to remove: false).
        let mut chosen: Option<(usize, Option<bool>, Option<bool>)> = None;
        let mut order: Vec<usize> = (0..lessons.len()).collect();
        // By project; within one, waiting first, then accepted, then refused.
        let rank = |k: &LessonToKeep| match k.answer {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        };
        order.sort_by_key(|&i| {
            let k = &lessons[i];
            (k.title.to_lowercase(), k.project.clone(), rank(k))
        });
        let mut above: Option<&str> = None;
        for &i in &order {
            let k = &lessons[i];
            if above.replace(k.project.as_str()) != Some(k.project.as_str()) {
                let n = lessons.iter().filter(|j| j.project == k.project).count();
                list::group_heading(ui, &k.title, n, t);
            }
            let faded = k.answer == Some(false);
            let ink = if faded { t.tertiary } else { t.text };
            ui.push_id(("lesson", &k.project, &k.lesson.blocks), |ui| {
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, t.border))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let text = RichText::new(&k.lesson.text)
                            .size(super::style::BODY)
                            .color(ink);
                        ui.add(egui::Label::new(text).wrap());
                        ui.add(small(
                            &crate::trf!(
                                "Revient dans {} sessions",
                                "Back in {} sessions",
                                k.lesson.sessions
                            ),
                            t.tertiary,
                        ));
                        ui.add_space(6.0);
                        ui.add_enabled_ui(!k.read_only, |ui| {
                            ui.horizontal_wrapped(|ui| match k.answer {
                                None => {
                                    let make = crate::tr!("Créer le skill", "Create the skill");
                                    if super::style::primary(ui, make)
                                        .on_hover_text(crate::tr!(
                                            "Le skill sera écrit pour ce projet seulement, après la vérification de sécurité.",
                                            "The skill will be written for this project only, after the security check."
                                        ))
                                        .clicked()
                                    {
                                        chosen = Some((i, Some(true), Some(true)));
                                    }
                                    let no = crate::tr!("Non merci", "No thanks");
                                    if button(ui, no, t, l).clicked() {
                                        chosen = Some((i, Some(false), None));
                                    }
                                }
                                Some(accepted) => {
                                    ui.add(small(
                                        if accepted {
                                            crate::tr!(
                                                "Skill créé pour ce projet.",
                                                "Skill created for this project."
                                            )
                                        } else {
                                            crate::tr!(
                                                "Pas de skill pour cette leçon.",
                                                "No skill for this lesson."
                                            )
                                        },
                                        t.secondary,
                                    ));
                                    let undo = if accepted {
                                        crate::tr!("Annuler", "Undo")
                                    } else {
                                        crate::tr!("Proposer de nouveau", "Offer again")
                                    };
                                    if super::projects::quiet_link_flush(ui, undo, t).clicked() {
                                        chosen = Some((i, None, accepted.then_some(false)));
                                    }
                                }
                            })
                        });
                        if k.read_only {
                            ui.add(small(
                                crate::tr!(
                                    "Projet en lecture seule : seuls ses responsables peuvent répondre.",
                                    "Read-only project: only its owners can answer."
                                ),
                                t.tertiary,
                            ));
                        }
                    });
            });
            ui.add_space(6.0);
        }
        ui.add_space(24.0);
        let Some((i, answer, skill)) = chosen else {
            return;
        };
        let k = &lessons[i];
        if let Some(pr) = self
            .ws
            .page_mut(&k.project)
            .and_then(|p| p.project.as_mut())
        {
            pr.choose_lesson_skill(&k.lesson.blocks, answer);
        }
        self.detect_changes();
        if let Some(on) = skill {
            self.lesson_skill(&k.project, &k.lesson, on);
        }
    }

    /// At the top of « Les tiens », in the new interface: an orange notice when skills switched
    /// on for all projects are in the same field and may do the same work, with « Comparer »,
    /// which has the AI of the small tasks check them (`overlap::compare`), then what it found.
    /// Nothing when no two of them look alike.
    fn resembling_banner(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::skills::overlap;
        let theirs = self
            .skills_seen
            .as_ref()
            .map(|(_, s)| s.clone())
            .unwrap_or_default();
        // No project: the skills read in every project.
        let active = active_skills(&self.skill_add, &theirs, "");
        if !overlap::comparable(&active) {
            return;
        }
        self.take_compared();
        let s = &self.skill_add;
        let found = s.compared.get(ALL_PROJECTS);
        let found = found
            .filter(|(of, _)| *of == active)
            .map(|(_, r)| r.clone());
        let same = overlap::same_category(&active);
        let text = match &found {
            Some(Ok(list)) if list.is_empty() => return,
            Some(Ok(list)) => {
                let pairs: Vec<String> = list
                    .iter()
                    .map(|c| format!("{} : « {} » et « {} »", c.kind.label(), c.a, c.b))
                    .collect();
                crate::trf!(
                    "D'après l'IA, des skills se gênent. À toi de voir lequel garder.\n{}",
                    "According to the AI, some skills get in each other's way. Which one to keep is up to you.\n{}",
                    pairs.join("\n")
                )
            }
            Some(Err(e)) => crate::trf!("Comparaison impossible : {e}", "Couldn't compare: {e}"),
            None if same.is_empty() => return,
            None => {
                let groups: Vec<String> = same
                    .iter()
                    .map(|(c, names)| {
                        let names: Vec<String> = names.iter().map(|n| format!("« {n} »")).collect();
                        format!("{} : {}", c.label(), joined(&names, 4))
                    })
                    .collect();
                crate::trf!(
                    "Des skills se ressemblent et font peut-être le même travail.\n{}",
                    "Some skills look alike and may do the same work.\n{}",
                    groups.join("\n")
                )
            }
        };
        let busy = s.comparing.is_some();
        let orange = super::style::ORANGE;
        let mut compare = false;
        egui::Frame::new()
            .fill(orange.gamma_multiply(0.12))
            .stroke(egui::Stroke::new(1.0, orange.gamma_multiply(0.6)))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let right = egui::Layout::right_to_left(egui::Align::Min);
                    ui.with_layout(right, |ui| {
                        if busy {
                            ui.add(egui::Spinner::new().size(16.0));
                        } else {
                            compare = button(ui, crate::tr!("Comparer", "Compare"), t, l)
                                .on_hover_text(crate::tr!(
                                    "L'IA des petites tâches lit les consignes de ces skills et signale les doublons et les contradictions. Elle ne change rien.",
                                    "The AI for small tasks reads these skills' instructions and reports duplicates and contradictions. It changes nothing."
                                ))
                                .clicked();
                        }
                        let left = egui::Layout::left_to_right(egui::Align::Min);
                        ui.with_layout(left, |ui| {
                            let text = RichText::new(text).size(super::style::SMALL).color(t.text);
                            ui.add(egui::Label::new(text).wrap());
                        });
                    });
                });
            });
        ui.add_space(10.0);
        if compare {
            let store = crate::skills::github::store_dir();
            self.compare_skills(ui.ctx(), ALL_PROJECTS.into(), store, active);
        }
    }

    /// Takes what the last comparison of skills gave, once it is done.
    fn take_compared(&mut self) {
        let s = &mut self.skill_add;
        if let Some(got) = s.compare_done.lock_or_recover().take()
            && let Some(id) = s.comparing.take()
        {
            s.compared.insert(id, got);
        }
    }

    /// Has the AI of the small tasks compare `active` off the UI thread, from `folder`; what it
    /// finds is kept under `key` (a project's id, or `ALL_PROJECTS`).
    fn compare_skills(
        &mut self,
        ctx: &egui::Context,
        key: String,
        folder: std::path::PathBuf,
        active: Vec<crate::skills::overlap::Active>,
    ) {
        let s = &mut self.skill_add;
        s.comparing = Some(key);
        let (done, c) = (s.compare_done.clone(), ctx.clone());
        let prefer = self.ws.settings.small_tasks_agent(None);
        std::thread::spawn(move || {
            let found = crate::skills::overlap::compare(&folder, &active, prefer);
            *done.lock_or_recover() = Some((active, found));
            c.request_repaint();
        });
    }

    /// The tab « Vos skills »: the search and « Ajouter un skill… », the filters, then the
    /// skills of Orchestra by what they are for and those the AIs read from their own folders.
    fn your_skills(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let theirs = self
            .skills_seen
            .as_ref()
            .map(|(_, s)| s.clone())
            .unwrap_or_default();
        let none = self.skill_add.added.is_empty() && theirs.is_empty();
        let free = !self.skill_add.busy || self.skill_add.from.in_window();
        let size = egui::vec2(ui.available_width(), 32.0);
        let right = egui::Layout::right_to_left(egui::Align::Center);
        let add = ui
            .allocate_ui_with_layout(size, right, |ui| {
                let label = crate::tr!("Ajouter un skill…", "Add a skill…");
                let add = ui
                    .add_enabled_ui(free, |ui| {
                        if none {
                            super::style::primary(ui, label)
                        } else {
                            button(ui, label, t, l)
                        }
                    })
                    .inner
                    .on_hover_text(crate::tr!(
                        "Depuis le catalogue, une adresse GitHub ou un dossier de cet ordinateur.",
                        "From the catalog, a GitHub address or a folder of this computer."
                    ));
                if !none {
                    ui.add_space(4.0);
                    let hint = crate::tr!("Chercher dans vos skills", "Search your skills");
                    let width = ui.available_width();
                    ui.add(field(&mut self.skill_add.sought, hint, width, t, l));
                }
                add.clicked() && free
            })
            .inner;
        if add {
            self.skill_add.adding = true;
        }
        let small = |text: &str, color: Color32| {
            egui::Label::new(RichText::new(text).size(super::style::SMALL).color(color)).wrap()
        };
        // Once the window is closed: what the addition gave, or its skills to add.
        if !self.skill_add.adding && self.skill_add.from.in_window() {
            let from = self.skill_add.from.clone();
            self.skill_add_status(ui, t, l, &from);
        }
        if let Some((ok, note)) = &self.skill_add.removed_note {
            let ink = if *ok { t.secondary } else { super::style::RED };
            ui.add_space(6.0);
            ui.add(small(note, ink));
        }
        if none {
            ui.add_space(8.0);
            ui.label(
                RichText::new(crate::tr!(
                    "Vous n'avez encore aucun skill.",
                    "You don't have any skill yet."
                ))
                .size(super::style::BODY)
                .color(t.secondary),
            );
            if super::projects::quiet_link_flush(
                ui,
                crate::tr!("Voir des lots pour commencer", "See sets to start with"),
                t,
            )
            .clicked()
            {
                self.skill_add.page = list::Tab::Ideas;
            }
            return;
        }
        // The sessions of Claude Code and Codex read in the background, to count each skill's
        // uses; none when they aren't read (`ORCHESTRA_NO_SESSIONS`).
        let sessions = self.watcher.as_ref().map(|w| w.sessions());
        let sessions = sessions.as_deref().map(Vec::as_slice);
        let uses: Vec<Option<u32>> = self
            .skill_add
            .added
            .iter()
            .map(|a| {
                // By its name and its folder's, in every session: it may be on anywhere.
                let folder = a.dir.file_name().unwrap_or_default().to_string_lossy();
                let names = [a.fetched.name.as_str(), &folder];
                sessions.map(|all| crate::sessions::skill_uses(all, &names, None))
            })
            .collect();
        // A project's skill: only that project's sessions.
        let within = |s: &crate::skills::Skill| match &s.scope {
            crate::skills::Scope::Global => None,
            crate::skills::Scope::Project { id, .. } => self
                .skill_add
                .projects
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.folder.clone()),
        };
        let their_uses: Vec<Option<u32>> = theirs
            .iter()
            .map(|s| {
                let all = sessions?;
                let folders: Vec<String> = s
                    .paths
                    .iter()
                    .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .collect();
                let mut names = vec![s.name.as_str()];
                names.extend(folders.iter().map(String::as_str));
                Some(crate::sessions::skill_uses(all, &names, within(s).as_deref()))
            })
            .collect();
        let s = &self.skill_add;
        let in_orchestra: Vec<list::Seen> = s
            .added
            .iter()
            .zip(&uses)
            .map(|(a, uses)| list::Seen {
                on: switched_on(s, &a.dir),
                new: has_new_version(s, &a.dir),
                uses: *uses,
                words: [
                    &a.fetched.name,
                    plain_summary(a).unwrap_or_default(),
                    &a.description,
                    crate::skills::category::of(&a.fetched.name, &a.description).label(),
                ],
            })
            .collect();
        let in_ais: Vec<list::Seen> = theirs
            .iter()
            .zip(&their_uses)
            .map(|(k, uses)| list::Seen {
                on: true,
                new: false,
                // Not the person's to tidy up from here.
                uses: uses.filter(|n| *n > 0),
                words: [&k.name, &k.description, "", ""],
            })
            .collect();
        let sought = s.sought.trim().to_string();
        let count = |f: list::Filter| {
            let seen = in_orchestra.iter().chain(&in_ais);
            seen.filter(|k| k.passes(f) && k.says(&sought)).count()
        };
        let mut filter = s.filter;
        ui.add_space(6.0);
        list::filters(ui, &mut filter, count, t);
        // A skill that asks or says something stays there, whatever the filter.
        let kept: Vec<bool> = in_orchestra
            .iter()
            .zip(&s.added)
            .map(|(k, a)| (k.passes(filter) && k.says(&sought)) || s.speaks(&a.dir))
            .collect();
        let their_kept: Vec<usize> = in_ais
            .iter()
            .enumerate()
            .filter(|(_, k)| k.passes(filter) && k.says(&sought))
            .map(|(i, _)| i)
            .collect();
        self.skill_add.filter = filter;
        self.skill_versions(ui, t, l);
        if !kept.contains(&true) && their_kept.is_empty() {
            ui.add_space(18.0);
            ui.label(
                RichText::new(crate::tr!(
                    "Aucun de vos skills ne correspond.",
                    "None of your skills matches."
                ))
                .size(super::style::BODY)
                .color(t.secondary),
            );
            ui.horizontal(|ui| {
                let all = crate::tr!("Tout afficher", "Show all");
                if super::projects::quiet_link_flush(ui, all, t).clicked() {
                    self.skill_add.filter = list::Filter::All;
                    self.skill_add.sought.clear();
                }
            });
        }
        self.skills_of_orchestra(ui, t, l, &uses, &kept);
        // All of them when searched or filtered: there are few left.
        let narrowed = !sought.is_empty() || filter != list::Filter::All;
        self.skills_of_the_ais(ui, t, &theirs, &their_uses, &their_kept, narrowed);
        ui.add_space(24.0);
    }

    /// Under the search: the new versions there are, with the button that fetches them all, or
    /// the link that looks for them.
    fn skill_versions(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        if self.skill_add.added.is_empty() {
            return;
        }
        // New versions at their origin: checked when shown, then every hour, or when asked.
        if let Some(found) = self.skill_add.checked.lock_or_recover().take() {
            self.skill_add.checking = false;
            self.skill_add.updates = found.into_iter().collect();
        }
        let due = self
            .skill_add
            .checked_at
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(SKILL_UPDATE_SECS));
        let mut check = due && !self.skill_add.checking;
        ui.add_space(6.0);
        let new = self
            .skill_add
            .added
            .iter()
            .filter(|a| has_new_version(&self.skill_add, &a.dir))
            .count();
        // Fetched together: those that follow the latest version of a GitHub folder. The
        // others are updated one by one, from their details.
        let together: Vec<(String, String)> = self
            .skill_add
            .added
            .iter()
            .filter(|a| has_new_version(&self.skill_add, &a.dir))
            .map(|a| &a.fetched)
            .filter(|f| !f.is_local() && f.reference.is_empty() && !f.path.is_empty())
            .map(|f| (f.repo.clone(), f.path.clone()))
            .collect();
        let mut all = false;
        let updating = self.skill_add.from == AddFrom::UpdateAll
            && (self.skill_add.busy || self.skill_add.pending.is_some());
        if together.len() > 1 && !updating {
            let text = crate::trf!(
                "{new} skills ont une nouvelle version.",
                "{new} skills have a new version."
            );
            let free = !self.skill_add.busy;
            list::notice(ui, &text, t, |ui| {
                let label = if together.len() == new {
                    crate::tr!("Tout mettre à jour…", "Update all…").to_string()
                } else {
                    let n = together.len();
                    crate::trf!("En mettre {n} à jour…", "Update {n} of them…")
                };
                all = ui
                    .add_enabled_ui(free, |ui| button(ui, &label, t, l))
                    .inner
                    .on_hover_text(crate::tr!(
                        "Récupère et vérifie les nouvelles versions, puis vous montre ce qui change. Rien n'est remplacé avant votre accord.",
                        "Fetches and checks the new versions, then shows you what changes. Nothing is replaced before you agree."
                    ))
                    .clicked()
                    && free;
            });
        }
        let failed = update_failure_line(self.skill_add.updates.values());
        ui.horizontal_wrapped(|ui| {
            let small = |text: &str| {
                RichText::new(text)
                    .size(super::style::SMALL)
                    .color(t.tertiary)
            };
            if self.skill_add.checking {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(small(crate::tr!(
                    "Recherche de nouvelles versions…",
                    "Looking for new versions…"
                )));
                return;
            }
            if let Some(failed) = &failed {
                ui.label(small(failed)).on_hover_text(crate::tr!(
                    "La raison est dans le détail de chacun.",
                    "The reason is in each one's details."
                ));
            }
            let label = if failed.is_some() {
                crate::tr!("Réessayer", "Try again")
            } else {
                crate::tr!("Rechercher des nouvelles versions", "Look for new versions")
            };
            check |= super::projects::quiet_link_flush(ui, label, t)
                .on_hover_text(crate::tr!(
                    "Fait aussi tout seul, toutes les heures, quand cette page est ouverte. Rien n'est remplacé sans vous.",
                    "Also done by itself, every hour, while this page is open. Nothing is replaced without you."
                ))
                .clicked();
        });
        if check {
            self.skill_add.checking = true;
            self.skill_add.checked_at = Some(Instant::now());
            let list: Vec<(crate::skills::github::Fetched, std::path::PathBuf)> = self
                .skill_add
                .added
                .iter()
                .map(|a| (a.fetched.clone(), a.dir.clone()))
                .collect();
            let (slot, c) = (self.skill_add.checked.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                *slot.lock_or_recover() = Some(check_updates(list));
                c.request_repaint();
            });
        }
        if all {
            self.skill_add.start(AddFrom::UpdateAll);
            let (done, c) = (self.skill_add.done.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let store = crate::skills::github::store_dir();
                let got = crate::skills::github::preview_folders(&together, &store);
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
        if self.skill_add.busy && self.skill_add.from == AddFrom::UpdateAll {
            let text = crate::tr!(
                "Récupération et vérification des nouvelles versions…",
                "Fetching and checking the new versions…"
            );
            list::notice(ui, text, t, |ui| {
                ui.add(egui::Spinner::new().size(16.0));
            });
        } else {
            self.skill_add_status(ui, t, l, &AddFrom::UpdateAll);
        }
    }

    /// The skills the AIs read from their own folders (`kept`, by index), under Orchestra's on
    /// the same lines: no switch, who manages them instead. The first ones only at first,
    /// unless the list is already `narrowed`.
    fn skills_of_the_ais(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        skills: &[crate::skills::Skill],
        uses: &[Option<u32>],
        kept: &[usize],
        narrowed: bool,
    ) {
        if kept.is_empty() {
            return;
        }
        let label = crate::tr!("Gérés par vos IA", "Managed by your AIs");
        list::group_heading(ui, label, kept.len(), t);
        let small = |text: String, color: Color32| {
            egui::Label::new(RichText::new(text).size(super::style::SMALL).color(color)).wrap()
        };
        ui.add(small(
            crate::tr!(
                "Ils sont dans les dossiers de vos IA, toujours actifs : Orchestra les montre sans pouvoir les éteindre.",
                "They are in your AIs' own folders, always active: Orchestra shows them but can't switch them off."
            )
            .into(),
            t.tertiary,
        ));
        ui.add_space(2.0);
        let all_key = String::from("ai");
        let all = narrowed || self.skills_all.contains(&all_key);
        let shown = if all {
            kept.len()
        } else {
            kept.len().min(SKILLS_SHOWN)
        };
        for &i in &kept[..shown] {
            let s = &skills[i];
            let key = s
                .paths
                .first()
                .cloned()
                .unwrap_or_else(|| s.name.clone().into());
            let open = self.skill_add.open.contains(&key);
            let desc = cut_chars(&s.description, 180);
            let line = list::skill_row(ui, &key, &s.name, &desc, "", open, t, |ui| {
                ui.label(
                    RichText::new(managed_by(s))
                        .size(super::style::SMALL)
                        .color(t.tertiary),
                );
            });
            if line.clicked() {
                self.skill_add.toggle(&key);
            }
            if !open {
                continue;
            }
            skill_details(ui, |ui| {
                if !s.description.trim().is_empty() {
                    let label = "Description";
                    list::fact(ui, label, t, |ui| {
                        ui.add(small(s.description.clone(), t.secondary));
                    });
                }
                list::fact(ui, crate::tr!("Lu par", "Read by"), t, |ui| {
                    ui.add(small(skill_where(s), t.secondary));
                });
                if let Some(n) = uses[i] {
                    list::fact(ui, crate::tr!("Utilisation", "Uses"), t, |ui| {
                        let project = matches!(s.scope, crate::skills::Scope::Project { .. });
                        skill_uses_label(ui, n, project, t);
                    });
                }
                list::fact(ui, crate::tr!("Dossier", "Folder"), t, |ui| {
                    for p in &s.paths {
                        let path = super::projects::tilde(&p.to_string_lossy());
                        ui.add(small(path, t.secondary));
                    }
                });
            });
        }
        if kept.len() > shown {
            let more = format!(
                "{} ({})",
                crate::tr!("Afficher tout", "Show all"),
                kept.len()
            );
            if super::projects::quiet_link(ui, &more, t).clicked() {
                self.skills_all.insert(all_key);
            }
        } else if !narrowed && kept.len() > SKILLS_SHOWN {
            let less = crate::tr!("Réduire", "Show less");
            if super::projects::quiet_link(ui, less, t).clicked() {
                self.skills_all.remove(&all_key);
            }
        }
    }

    /// Settings › Skills › Suggestions, first: two or three skills that suit a project (`skills::recommend`),
    /// the one open behind the settings or else the last active, another chosen from the list.
    /// Nothing is fetched, added or switched on without a click on it. Nothing shown without a
    /// project whose folder is on this computer.
    fn skill_recommendations(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::skills::recommend::{recommend, to_check};
        let projects = self.skill_add.projects.clone();
        let open = self
            .current
            .as_deref()
            .and_then(|id| self.ws.project_of(id))
            .map(|p| p.id.clone());
        let chosen = match &self.skill_add.advised {
            Some((behind, id)) if *behind == open => Some(id.clone()),
            _ => open.clone(),
        };
        let at = projects
            .iter()
            .position(|p| Some(&p.id) == chosen.as_ref())
            .unwrap_or(0);
        let Some(project) = projects.get(at) else {
            return;
        };
        // Kept: the order of the projects changes with their activity.
        self.skill_add.advised = Some((open.clone(), project.id.clone()));
        let title = crate::tr!("Recommandés pour le projet", "Recommended for the project");
        let titles: Vec<String> = projects.iter().map(|p| cut_chars(&p.title, 28)).collect();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let template = self
            .ws
            .page(&project.id)
            .and_then(|p| p.project.as_ref()?.template);
        self.read_signals(ui.ctx(), &project.folder, template);
        if let Some(result) = self.skill_add.ranked.lock_or_recover().take() {
            self.skill_add.ranking = false;
            self.skill_add.rank_error = result.err();
            self.skill_add.known = crate::skills::trust::load();
        }
        let installed = self.skills_seen.as_ref().map_or(&[][..], |(_, s)| s);
        let active_here = active_skills(&self.skill_add, installed, &project.id);
        // The skills recommended, whether there would be some if none was active yet, and what
        // to check them with when some weren't.
        let advice = self
            .skill_add
            .signals
            .as_ref()
            .filter(|s| s.folder == project.folder && s.template == template)
            .map(|s| {
                let active = active_names(&active_here);
                let (added, known) = (&self.skill_add.added, &self.skill_add.known);
                let list = recommend(&s.signals, added, known, &active);
                let covered = !recommend(&s.signals, added, known, &Default::default()).is_empty();
                let unchecked = !to_check(&s.signals, added, known, &active).is_empty();
                (list, covered, unchecked.then(|| (s.signals.clone(), active)))
            });
        // Not while one is being added: a new order would move it, or take it off the list.
        let adding = self.skill_add.busy || self.skill_add.pending.is_some();
        let (advice, unchecked) = match advice {
            Some((list, covered, unchecked)) => {
                (Some((list, covered)), unchecked.filter(|_| !adding))
            }
            None => (None, None),
        };
        let (mut picked, mut check) = (None, false);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(title)
                    .font(semibold(super::style::HEADING))
                    .color(t.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                picked = named(ui, title, |ui| {
                    dropdown(ui, "skills-advised", &titles, at, t, l)
                });
                if self.skill_add.ranking {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if unchecked.is_some() {
                    check = button(ui, crate::tr!("Vérifier", "Check"), t, l)
                        .on_hover_text(crate::tr!(
                            "Lit ces skills sur GitHub, sans les ajouter, puis les classe : sécurité, date, auteur, licence.",
                            "Reads these skills on GitHub, without adding them, then ranks them: security, date, author, licence."
                        ))
                        .clicked();
                }
            });
        });
        if let Some((signals, active)) = unchecked.filter(|_| check) {
            self.skill_add.ranking = true;
            self.skill_add.rank_error = None;
            let (added, done) = (self.skill_add.added.clone(), self.skill_add.ranked.clone());
            let c = ui.ctx().clone();
            std::thread::spawn(move || {
                let checked = crate::skills::recommend::check(&signals, &added, &active);
                *done.lock_or_recover() = Some(checked);
                c.request_repaint();
            });
        }
        ui.add_space(6.0);
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
        ui.painter()
            .hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, l.border));
        let line = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(8.0);
            ui.label(
                RichText::new(text)
                    .size(super::style::SMALL)
                    .color(t.tertiary),
            );
        };
        if let Some(e) = &self.skill_add.rank_error {
            line(
                ui,
                &crate::trf!("Vérification incomplète : {e}", "Incomplete check: {e}"),
            );
        }
        if let Some((list, covered)) = advice {
            if list.is_empty() {
                line(
                    ui,
                    if covered {
                        crate::tr!(
                            "Rien de plus à recommander : il a déjà les skills qui lui vont.",
                            "Nothing more to recommend: it already has the skills that suit it."
                        )
                    } else {
                        crate::tr!(
                            "Rien à recommander pour l'instant.",
                            "Nothing to recommend for now."
                        )
                    },
                );
            }
            for r in &list {
                let from = AddFrom::Recommended(r.skill.name());
                let busy = self.skill_add.busy;
                let installing = busy && self.skill_add.from == from;
                let free = !busy && !self.skill_add.ranking;
                if recommendation_row(ui, r, installing, free, t, l) {
                    match &r.have {
                        Some(dir) => self.switch_project_skill(&project.id, dir, true),
                        None => self.fetch_pack_skills(ui.ctx(), from.clone(), vec![r.skill]),
                    }
                }
                self.skill_add_status(ui, t, l, &from);
            }
        } else {
            line(
                ui,
                crate::tr!(
                    "Lecture du dossier du projet…",
                    "Reading the project's folder…"
                ),
            );
        }
        self.skill_overlaps(ui, project, active_here, t, l);
        if let Some(p) = picked.and_then(|i| projects.get(i)) {
            self.skill_add.advised = Some((open, p.id.clone()));
        }
        ui.add_space(28.0);
    }

    /// Under the recommendations: the skills `active` together in `project` (`overlap_row`),
    /// compared by the AI of the small tasks on a click.
    fn skill_overlaps(
        &mut self,
        ui: &mut egui::Ui,
        project: &crate::skills::ProjectFolder,
        active: Vec<crate::skills::overlap::Active>,
        t: &Tone,
        l: &Look,
    ) {
        self.take_compared();
        let s = &self.skill_add;
        let found = s.compared.get(&project.id);
        let found = found.filter(|(of, _)| *of == active).map(|(_, r)| r);
        if !overlap_row(ui, &active, found, s.comparing.is_some(), t, l) {
            return;
        }
        let ctx = ui.ctx().clone();
        self.compare_skills(&ctx, project.id.clone(), project.folder.clone(), active);
    }

    /// Takes what the last reading of a project's folder gave, and reads `folder` off the UI
    /// thread when it is another project's, or a few minutes old.
    fn read_signals(
        &mut self,
        ctx: &egui::Context,
        folder: &std::path::Path,
        template: Option<crate::templates::Template>,
    ) {
        let s = &mut self.skill_add;
        if let Some(read) = s.signals_done.lock_or_recover().take() {
            s.signals_busy = false;
            s.signals = Some(read);
        }
        let fresh = s.signals.as_ref().is_some_and(|r| {
            r.folder == folder
                && r.template == template
                && r.at.elapsed() < Duration::from_secs(SIGNALS_SECS)
        });
        if fresh || s.signals_busy {
            return;
        }
        s.signals_busy = true;
        let (folder, done, c) = (folder.to_path_buf(), s.signals_done.clone(), ctx.clone());
        std::thread::spawn(move || {
            let signals = crate::skills::signals::detect(&folder.to_string_lossy(), template);
            *done.lock_or_recover() = Some(SignalsRead {
                folder,
                template,
                at: Instant::now(),
                signals,
            });
            c.request_repaint();
        });
    }

    /// Fetches `skills` from GitHub off the UI thread, to be shown and scanned under `from`
    /// before they are added.
    fn fetch_pack_skills(
        &mut self,
        ctx: &egui::Context,
        from: AddFrom,
        skills: Vec<crate::skills::packs::PackSkill>,
    ) {
        self.skill_add.start(from);
        let (done, c) = (self.skill_add.done.clone(), ctx.clone());
        std::thread::spawn(move || {
            let got = crate::skills::github::preview_folders(
                &crate::skills::packs::Pack::wanted(&skills),
                &crate::skills::github::store_dir(),
            );
            *done.lock_or_recover() = Some(got);
            c.request_repaint();
        });
    }

    /// What the addition running off the UI thread gave, if it is done; and the folder chosen
    /// in « Choisir un dossier… », copied as soon as it is chosen.
    fn skill_received(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.skill_add.done.lock_or_recover().take() {
            self.skill_add.busy = false;
            self.skill_add.details_open.clear();
            self.skill_add.pending_all = false;
            match result {
                Ok(pending) => self.skill_add.pending = Some(pending),
                Err(e) => self.skill_add.note = Some((false, e)),
            }
        }
        use super::projects::folder_picker;
        if let Some(dir) = folder_picker::take("skill-folder")
            && !self.skill_add.busy
        {
            self.skill_add.start(AddFrom::Folder);
            let (done, c) = (self.skill_add.done.clone(), ctx.clone());
            std::thread::spawn(move || {
                let got = crate::skills::local::preview_folder(
                    &dir,
                    &crate::skills::github::store_dir(),
                );
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
    }

    /// The window « Ajouter un skill », when open: its tabs (Catalogue, Adresse GitHub,
    /// Dossier), the one shown, then the one sentence of guarantee and « Fermer ». The skills
    /// fetched are shown in it, under what fetched them; once added, the window closes.
    fn skill_add_window(&mut self, ctx: &egui::Context, t: &Tone, l: &Look) {
        if !self.skill_add.adding {
            return;
        }
        let mut close = false;
        let resp = super::style::modal("skill-add-window", l)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                super::style::modal_title(ui, crate::tr!("Ajouter un skill", "Add a skill"), t);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for tab in [AddTab::Catalog, AddTab::Github, AddTab::Folder] {
                        ui.selectable_value(
                            &mut self.skill_add.tab,
                            tab,
                            RichText::new(tab.label()).size(super::style::BODY),
                        );
                    }
                });
                ui.add_space(4.0);
                ui.separator();
                let high = (ctx.content_rect().height() - 260.0).max(200.0);
                egui::ScrollArea::vertical()
                    .max_height(high)
                    .auto_shrink([false, true])
                    .show(ui, |ui| match self.skill_add.tab {
                        AddTab::Catalog => {
                            self.skill_from_catalog(ui, t, l);
                            ui.add_space(8.0);
                            self.skill_selection(ui, t, l);
                        }
                        AddTab::Github => self.skill_github_tab(ui, t, l),
                        AddTab::Folder => self.skill_folder_tab(ui, t, l),
                    });
                ui.separator();
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tr!(
                            "Vous verrez ses fichiers et ce qu'il peut lancer avant de l'ajouter. Orchestra en garde une copie, qui ne change pas sans vous, et aucune IA ne la lit tant que vous ne l'activez pas.",
                            "You'll see its files and what it can run before adding it. Orchestra keeps a copy, which doesn't change without you, and no AI reads it until you switch it on."
                        ))
                        .size(super::style::SMALL)
                        .color(t.tertiary),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = button(ui, crate::tr!("Fermer", "Close"), t, l).clicked();
                    });
                });
            });
        if close || resp.should_close() {
            self.close_skill_add();
        }
    }

    /// Closes the window « Ajouter un skill »: the skills it fetched and not added are let go.
    fn close_skill_add(&mut self) {
        self.skill_add.adding = false;
        if self.skill_add.from.in_window() && !self.skill_add.busy {
            self.skill_add.pending = None;
        }
    }

    /// The tab « Adresse GitHub »: the address, « Ajouter », then what the fetch gave.
    fn skill_github_tab(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        ui.add_space(8.0);
        let ready = !self.skill_add.busy && !self.skill_add.url.trim().is_empty();
        let mut go = false;
        row(
            ui,
            crate::tr!("Adresse GitHub", "GitHub address"),
            crate::tr!(
                "L'adresse d'un dépôt, d'un dossier ou du fichier d'un skill. Sans version précise dans l'adresse, Orchestra prend la plus récente.",
                "The address of a repository, a folder or a skill's file. Without a precise version in the address, Orchestra takes the latest one."
            ),
            t,
            |ui| {
                if self.skill_add.busy && self.skill_add.from == AddFrom::Github {
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    let r = ui.add_enabled_ui(ready, |ui| {
                        button(ui, crate::tr!("Ajouter", "Add"), t, l)
                    });
                    go |= r.inner.clicked() && ready;
                }
            },
        );
        let r = ui.add_enabled(
            !self.skill_add.busy,
            field(
                &mut self.skill_add.url,
                crate::tr!(
                    "github.com/propriétaire/dépôt/tree/main/skills/nom",
                    "github.com/owner/repository/tree/main/skills/name"
                ),
                f32::INFINITY,
                t,
                l,
            ),
        );
        go |= ready && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if go {
            self.skill_add.start(AddFrom::Github);
            let (url, done, c) = (
                self.skill_add.url.trim().to_string(),
                self.skill_add.done.clone(),
                ui.ctx().clone(),
            );
            std::thread::spawn(move || {
                let got =
                    crate::skills::github::preview(&url, &crate::skills::github::store_dir());
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
        self.skill_add_status(ui, t, l, &AddFrom::Github);
    }

    /// The tab « Dossier »: « Choisir un dossier… » (copied as soon as it is chosen, in
    /// `skill_received`), then what the copy gave.
    fn skill_folder_tab(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use super::projects::folder_picker;
        ui.add_space(8.0);
        row(
            ui,
            crate::tr!("Dossier de cet ordinateur", "Folder of this computer"),
            crate::tr!(
                "Le dossier d'un skill, ou un dossier qui en contient plusieurs. Vos modifications du dossier n'arrivent dans la copie d'Orchestra que si vous l'ajoutez de nouveau.",
                "A skill's folder, or a folder holding several. Your changes to the folder only reach Orchestra's copy if you add it again."
            ),
            t,
            |ui| {
                if self.skill_add.busy && self.skill_add.from == AddFrom::Folder {
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    let free = !self.skill_add.busy && !folder_picker::busy();
                    let r = ui.add_enabled_ui(free, |ui| {
                        button(
                            ui,
                            crate::tr!("Choisir un dossier…", "Choose a folder…"),
                            t,
                            l,
                        )
                    });
                    if r.inner.clicked() && free {
                        folder_picker::start(
                            ui.ctx(),
                            "skill-folder",
                            crate::tr!("Dossier du skill", "Skill folder"),
                            dirs::home_dir(),
                        );
                    }
                }
            },
        );
        self.skill_add_status(ui, t, l, &AddFrom::Folder);
    }

    /// The skills in Orchestra's folder that are `kept`, filed by what they are for, each with
    /// its `uses`, in the order of `added`.
    fn skills_of_orchestra(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        l: &Look,
        uses: &[Option<u32>],
        kept: &[bool],
    ) {
        // (the skill's index, where: None for all projects or a project's id, switch it on:
        // true, off: false), applied after the list.
        let mut switch: Option<(usize, Option<String>, bool)> = None;
        let mut confirmed = false;
        let mut cancel = false;
        let mut update: Option<usize> = None;
        // « Retirer… » clicked on a skill, then its confirmation answered.
        let mut remove_asked: Option<usize> = None;
        let (mut remove_now, mut remove_cancel) = (false, false);
        // « Utilisable en session autonome » ticked (true) or not on a skill, then its
        // confirmation answered.
        let mut autonomous: Option<(usize, bool)> = None;
        let (mut autonomous_yes, mut autonomous_no) = (false, false);
        let no_spots = Vec::new();
        let new_ui = self.ws.settings.new_ui;
        // Filed by category, a heading above each; in their usual order within it.
        let mut order: Vec<(crate::skills::category::Category, usize)> = self
            .skill_add
            .added
            .iter()
            .enumerate()
            .filter(|(i, _)| kept.get(*i) == Some(&true))
            .map(|(i, a)| (crate::skills::category::of(&a.fetched.name, &a.description), i))
            .collect();
        order.sort();
        let mut above = None;
        for &(category, i) in &order {
            if above.replace(category) != Some(category) {
                let n = order.iter().filter(|(c, _)| *c == category).count();
                list::group_heading(ui, category.label(), n, t);
            }
            let a = &self.skill_add.added[i];
            let new_version = has_new_version(&self.skill_add, &a.dir);
            let busy = self.skill_add.busy;
            let desc = match plain_summary(a) {
                Some(said) => said.to_string(),
                None => cut_chars(&a.description, 180),
            };
            let spots = self.skill_add.spots.get(&a.dir).unwrap_or(&no_spots);
            // Where it stands in each project's folder, with the project's title.
            let projects: Vec<(String, String, &Spots)> = self
                .skill_add
                .project_spots
                .get(&a.dir)
                .map(|ps| {
                    ps.iter()
                        .map(|(id, s)| (id.clone(), self.skill_add.project_title(id), s))
                        .collect()
                })
                .unwrap_or_default();
            // One line: its name, what it does, the switch for all projects; at its left, only
            // what is out of the ordinary: on for some projects only, or not safe to switch on
            // without a look.
            let global = any_on(spots);
            let open = self.skill_add.open.contains(&a.dir);
            let in_projects: Vec<String> = projects
                .iter()
                .filter(|(_, _, s)| any_on(s))
                .map(|(_, title, _)| title.clone())
                .collect();
            // The new interface says where each comes from, and always shows its scan.
            let meta = if new_ui {
                skill_source(&a.fetched)
            } else {
                String::new()
            };
            let line = list::skill_row(ui, &a.dir, &a.fetched.name, &desc, &meta, open, t, |ui| {
                let mut on = global;
                if skill_switch(ui, &a.fetched.name, &mut on, !busy, l)
                    .on_hover_text(crate::tr!(
                        "Activé pour tous les projets : Claude Code, Codex, Copilot et Gemini le lisent à leur prochaine session. Pour un seul projet, ouvrez le skill.",
                        "Switched on for all projects: Claude Code, Codex, Copilot and Gemini read it from their next session. For one project only, open the skill."
                    ))
                    .changed()
                {
                    switch = Some((i, None, on));
                }
                use crate::skills::scan::Verdict;
                if new_ui {
                    if let Some(r) = &a.fetched.scan {
                        ui.add_space(8.0);
                        kit_scan_badge(ui, r);
                    }
                } else if let Some(r) = a.fetched.scan.as_ref().filter(|r| match r.verdict() {
                    Verdict::Danger => true,
                    Verdict::Review => !global && in_projects.is_empty(),
                    Verdict::Clean => false,
                }) {
                    ui.add_space(8.0);
                    scan_badge(ui, r);
                }
                let small = |text: String, color: Color32| {
                    RichText::new(text).size(super::style::SMALL).color(color)
                };
                if let Some(where_) = project_only_line(global, &in_projects) {
                    ui.add_space(8.0);
                    ui.label(small(where_, t.tertiary));
                }
            });
            let line_clicked = line.clicked();
            // Opened: its full description, for which AIs and projects it is switched on,
            // where it comes from, its uses, a new version and what the scan found, then
            // « Pour un projet ▾ », « Mettre à jour… », « Retirer… » and the autonomous box.
            if open {
                skill_details(ui, |ui| {
                    ui.vertical(|ui| {
                        added_skill_status(
                            ui,
                            a,
                            spots,
                            &projects,
                            self.skill_add.updates.get(&a.dir),
                            uses.get(i).copied().flatten(),
                            self.skill_add.on_request.contains(&a.dir),
                            t,
                        )
                    });
                    // « Utilisable en session autonome »: off by default, its tools shown before,
                    // ticked only once validated.
                    let label = crate::tr!("Sessions autonomes", "Autonomous sessions");
                    list::fact(ui, label, t, |ui| {
                        if let Some(on) = autonomous_toggle(ui, a, busy, t) {
                            autonomous = Some((i, on));
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let label = if in_projects.is_empty() {
                            crate::tr!("Pour un projet ▾", "For one project ▾")
                        } else {
                            crate::tr!("Projets ▾", "Projects ▾")
                        };
                        let btn = button(ui, label, t, l).on_hover_text(crate::tr!(
                            "Activer ou désactiver ce skill pour tous les projets, ou pour un seul projet.",
                            "Switch this skill on or off for all projects, or for one project only."
                        ));
                        if let Some(s) = switch_menu(&btn, spots, &projects, t) {
                            switch = Some((i, s.0, s.1));
                        }
                        if new_version {
                            let r = ui.add_enabled_ui(!busy, |ui| {
                                button(ui, crate::tr!("Mettre à jour…", "Update…"), t, l)
                            });
                            if r.inner
                                .on_hover_text(crate::tr!(
                                    "Récupère la nouvelle version et la scanne, puis montre ce qui change. La copie d'Orchestra n'est remplacée que si vous cliquez « Mettre à jour ».",
                                    "Fetches the new version and scans it, then shows what changes. Orchestra's copy is only replaced if you click « Update »."
                                ))
                                .clicked()
                                && !busy
                            {
                                update = Some(i);
                            }
                        }
                        let r = ui.add_enabled_ui(!busy, |ui| {
                            button(ui, crate::tr!("Retirer…", "Remove…"), t, l)
                        });
                        if r.inner
                            .on_hover_text(crate::tr!(
                                "Retire ce skill de toutes les IA, pour tous les projets et dans chaque projet, puis supprime sa copie d'Orchestra. Demande confirmation.",
                                "Removes this skill from every AI, for all projects and in each project, then deletes Orchestra's copy. Asks for confirmation."
                            ))
                            .clicked()
                            && !busy
                        {
                            remove_asked = Some(i);
                        }
                    });
                });
            }
            if let Some((dir, contents)) = &self.skill_add.autonomous_ask
                && *dir == a.dir
            {
                let (yes, no) = autonomous_confirmation(ui, &a.fetched.name, contents, t, l);
                autonomous_yes |= yes;
                autonomous_no |= no;
            }
            if self.skill_add.confirm.as_ref().map(|c| &c.0) == Some(&a.dir)
                && let Some(r) = &a.fetched.scan
            {
                if std::mem::take(&mut self.skill_add.reveal_confirm) {
                    ui.scroll_to_cursor(Some(egui::Align::Center));
                }
                let (yes, no) = danger_confirmation(ui, &a.fetched.name, r, t, l);
                confirmed |= yes;
                cancel |= no;
            }
            if self.skill_add.remove.as_ref() == Some(&a.dir) {
                // The AIs it is switched on for, for all projects or in a project.
                let mut all: Spots = spots.clone();
                for (_, _, s) in &projects {
                    all.extend(s.iter().cloned());
                }
                let agents = agents_at(&all, crate::skills::link::Spot::On);
                let (yes, no) = removal_confirmation(ui, &a.fetched.name, &agents, t, l);
                remove_now |= yes;
                remove_cancel |= no;
            }
            if let Some((dir, ok, note)) = &self.skill_add.switch_note
                && *dir == a.dir
            {
                ui.add(
                    egui::Label::new(
                        RichText::new(note)
                            .size(super::style::SMALL)
                            .color(if *ok { t.secondary } else { super::style::RED }),
                    )
                    .wrap(),
                );
            }
            // Its new version, fetched and scanned, shown under it before it replaces it.
            let here = AddFrom::Update(a.dir.clone());
            if line_clicked {
                let dir = a.dir.clone();
                self.skill_add.toggle(&dir);
            }
            self.skill_add_status(ui, t, l, &here);
        }
        if let Some(a) = update.and_then(|i| self.skill_add.added.get(i).cloned()) {
            self.skill_add.start(AddFrom::Update(a.dir.clone()));
            let (done, c) = (self.skill_add.done.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let got = crate::skills::update::preview(
                    &a.fetched,
                    &crate::skills::github::store_dir(),
                );
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
        if cancel {
            self.skill_add.confirm = None;
        }
        if remove_cancel {
            self.skill_add.remove = None;
        }
        if let Some(i) = remove_asked
            && let Some(a) = self.skill_add.added.get(i)
        {
            self.skill_add.remove = Some(a.dir.clone());
            self.skill_add.confirm = None;
            self.skill_add.switch_note = None;
        }
        if remove_now && let Some(dir) = self.skill_add.remove.take() {
            self.remove_skill(&dir);
            return;
        }
        if autonomous_no {
            self.skill_add.autonomous_ask = None;
        }
        if autonomous_yes && let Some((dir, _)) = self.skill_add.autonomous_ask.take() {
            self.set_autonomous(&dir, true);
        } else if let Some((i, on)) = autonomous
            && let Some(a) = self.skill_add.added.get(i)
        {
            let dir = a.dir.clone();
            let asked = self.skill_add.autonomous_ask.as_ref().is_some_and(|x| x.0 == dir);
            if on {
                // Its tools and what it runs, read now, shown before it is validated.
                self.skill_add.autonomous_ask =
                    Some((dir.clone(), crate::skills::preview::read(&dir)));
                self.skill_add.switch_note = None;
            } else if asked {
                self.skill_add.autonomous_ask = None;
            } else {
                self.set_autonomous(&dir, false);
            }
        }
        if confirmed
            && let Some((dir, project)) = self.skill_add.confirm.take()
            && let Some(i) = self.skill_add.added.iter().position(|a| a.dir == dir)
        {
            self.switch_skill(i, project, true, true);
        } else if let Some((i, project, on)) = switch {
            self.switch_skill(i, project, on, false);
        }
    }

    /// Switches the skill `i` of Orchestra on (`on`) or off for all the AIs, for all projects
    /// (`project` None) or for the project of that id only; `confirmed`: the person accepted
    /// the danger its scan found. A danger not confirmed yet asks first.
    fn switch_skill(&mut self, i: usize, project: Option<String>, on: bool, confirmed: bool) {
        use crate::skills::link::{self, Refused};
        let Some(a) = self.skill_add.added.get(i).cloned() else {
            return;
        };
        let folder = match &project {
            None => None,
            Some(id) => {
                let Some(p) = self.skill_add.projects.iter().find(|p| p.id == *id) else {
                    return;
                };
                Some((p.folder.clone(), p.title.clone()))
            }
        };
        let roots = match &folder {
            None => link::user_roots(),
            Some((f, _)) => link::project_roots(f),
        };
        let name = &a.fetched.name;
        self.skill_add.confirm = None;
        let note = if !on {
            match link::switch_off(&a.dir, &roots) {
                Ok(()) => {
                    self.skill_add.respot(&a.dir);
                    (
                        true,
                        self.switched_off_note(&a.dir, name, folder.as_ref().map(|f| f.1.as_str())),
                    )
                }
                Err(e) => (false, e),
            }
        } else {
            let report = a.fetched.scan.as_ref();
            let got = match &folder {
                None => link::switch_on(&a.dir, report, confirmed, &roots),
                Some((f, _)) => link::switch_on_in_project(&a.dir, report, confirmed, f),
            };
            match got {
                Ok(spots) => {
                    let agents = agents_at(&spots, link::Spot::On);
                    let note = match &folder {
                        None => crate::trf!(
                            "« {name} » est activé pour tous les projets : {agents} le liront à leur prochaine session.",
                            "« {name} » is switched on for all projects: {agents} read it from their next session."
                        ),
                        Some((_, title)) => crate::trf!(
                            "« {name} » est activé pour le projet « {title} » seulement : {agents} le liront à leur prochaine session dans ce projet. Git ignore ses liens.",
                            "« {name} » is switched on for the project « {title} » only: {agents} read it from their next session in this project. Git ignores its links."
                        ),
                    };
                    (true, note)
                }
                Err(Refused::Danger) => {
                    self.skill_add.confirm = Some((a.dir.clone(), project));
                    self.skill_add.switch_note = None;
                    return;
                }
                Err(why) => {
                    if matches!(why, Refused::NotScanned | Refused::Changed) {
                        // Listing the skills again scans it again.
                        self.skills_seen = None;
                    }
                    (false, refused_note(name, &why))
                }
            }
        };
        self.skill_add.switch_note = Some((a.dir.clone(), note.0, note.1));
        self.skill_add.respot(&a.dir);
    }

    /// Makes the skill of Orchestra in `dir` usable in autonomous sessions (`on`, after its
    /// confirmation) or not, then lists the skills again.
    fn set_autonomous(&mut self, dir: &std::path::Path, on: bool) {
        use crate::skills::autonomous::{self, Refused};
        let name = self
            .skill_add
            .added
            .iter()
            .find(|a| a.dir == dir)
            .map(|a| a.fetched.name.clone())
            .unwrap_or_default();
        let note = match autonomous::set(dir, on) {
            Ok(()) if on => (
                true,
                crate::trf!(
                    "« {name} » est utilisable dans les sessions autonomes : il leur est proposé à partir de leur prochain lancement. Une nouvelle version, ou un fichier modifié, devra être validé de nouveau.",
                    "« {name} » is usable in autonomous sessions: it is offered to them from their next start. A new version, or a file changed, will have to be validated again."
                ),
            ),
            Ok(()) => (
                true,
                crate::trf!(
                    "« {name} » n'est plus proposé aux sessions autonomes, à partir de leur prochain lancement.",
                    "« {name} » is no longer offered to autonomous sessions, from their next start."
                ),
            ),
            Err(Refused::Danger) => (
                false,
                crate::trf!(
                    "« {name} » ne peut pas servir dans les sessions autonomes : la vérification de sécurité y a trouvé un danger.",
                    "« {name} » can't be used in autonomous sessions: the security check found a danger in it."
                ),
            ),
            Err(Refused::NotScanned | Refused::Changed) => (
                false,
                crate::trf!(
                    "Les fichiers de « {name} » ont changé depuis sa vérification de sécurité : elle vient d'être refaite, lisez son résultat puis cochez encore.",
                    "The files of « {name} » changed since its security check: it was just made again, read its result then tick again."
                ),
            ),
            Err(Refused::Io(e)) => (false, e),
        };
        self.skill_add.switch_note = Some((dir.to_path_buf(), note.0, note.1));
        // Listing them again reads the validation (and scans again what changed).
        let store = crate::skills::github::store_dir();
        self.skill_add.added = crate::skills::github::added(&store);
    }

    /// Removes the skill of Orchestra in `dir`: from every AI, for all projects and in each
    /// project's folder, then its copy (`link::uninstall`); the list is read again.
    fn remove_skill(&mut self, dir: &std::path::Path) {
        use crate::skills::link;
        let Some(a) = self.skill_add.added.iter().find(|a| a.dir == dir).cloned() else {
            return;
        };
        let mut roots = link::user_roots();
        for p in &self.skill_add.projects {
            roots.extend(link::project_roots(&p.folder));
        }
        let store = crate::skills::github::store_dir();
        let name = &a.fetched.name;
        let note = match link::uninstall(&store, dir, &roots) {
            Ok(agents) if agents.is_empty() => (
                true,
                crate::trf!(
                    "« {name} » est retiré d'Orchestra : sa copie est supprimée.",
                    "« {name} » is removed from Orchestra: its copy is deleted."
                ),
            ),
            Ok(agents) => {
                let agents = agents.iter().map(|a| a.label()).collect::<Vec<_>>().join(", ");
                (
                    true,
                    crate::trf!(
                        "« {name} » est retiré d'Orchestra et de {agents}, pour tous les projets et dans chaque projet : sa copie est supprimée.",
                        "« {name} » is removed from Orchestra and from {agents}, for all projects and in each project: its copy is deleted."
                    ),
                )
            }
            Err(e) => (
                false,
                crate::trf!(
                    "« {name} » n'est pas retiré : {e}",
                    "« {name} » isn't removed: {e}"
                ),
            ),
        };
        // Its new version, shown and not installed, goes with it.
        if self.skill_add.from == AddFrom::Update(dir.to_path_buf()) && !self.skill_add.busy {
            self.skill_add.pending = None;
            self.skill_add.note = None;
        }
        self.skill_add.updates.remove(dir);
        self.skill_add.removed_note = Some(note);
        self.skill_add.added = crate::skills::github::added(&store);
        self.skill_add.refresh_spots(&store);
        // The AIs' list no longer shows its links.
        self.skills_seen = None;
    }

    /// Once the skill `name` (in `dir`) is switched off for all projects (`project` None) or
    /// for the project titled `project`: what it means, and where it stays switched on.
    fn switched_off_note(
        &self,
        dir: &std::path::Path,
        name: &str,
        project: Option<&str>,
    ) -> String {
        let global = self.skill_add.spots.get(dir).is_some_and(|s| any_on(s));
        let still: Vec<String> = self
            .skill_add
            .project_spots
            .get(dir)
            .map(|ps| {
                ps.iter()
                    .filter(|(_, s)| any_on(s))
                    .map(|(id, _)| format!("« {} »", self.skill_add.project_title(id)))
                    .collect()
            })
            .unwrap_or_default();
        switched_off_sentence(name, project, global, &still)
    }

    /// Under the control that started it: « Fetching the skill… » while an addition runs, then
    /// what it found, to be installed or not, then what the installation gave.
    fn skill_add_status(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look, from: &AddFrom) {
        let here = match (from, &self.skill_add.from) {
            (AddFrom::Catalog(..), AddFrom::Catalog(..)) => true,
            (a, b) => a == b,
        };
        if !here {
            return;
        }
        if self.skill_add.pending.is_some() && !self.skill_add.busy {
            self.skill_preview(ui, t, l);
        } else if self.skill_add.busy {
            ui.label(
                RichText::new(if self.skill_add.from == AddFrom::Folder {
                    crate::tr!("Copie du skill…", "Copying the skill…")
                } else if matches!(self.skill_add.from, AddFrom::Update(_)) {
                    crate::tr!(
                        "Récupération et vérification de la nouvelle version…",
                        "Fetching and checking the new version…"
                    )
                } else if let AddFrom::Pack(id) = self.skill_add.from
                    && crate::skills::packs::SELECTION.iter().any(|p| p.id == id)
                {
                    crate::tr!(
                        "Récupération et vérification depuis GitHub…",
                        "Fetching and checking from GitHub…"
                    )
                } else if matches!(self.skill_add.from, AddFrom::Pack(_)) {
                    crate::tr!(
                        "Récupération et vérification des skills du pack…",
                        "Fetching and checking the pack's skills…"
                    )
                } else {
                    crate::tr!("Récupération du skill…", "Fetching the skill…")
                })
                .size(super::style::SMALL)
                .color(t.secondary),
            );
        } else if let Some((ok, note)) = &self.skill_add.note {
            let color = if *ok { t.secondary } else { super::style::RED };
            ui.add(
                egui::Label::new(RichText::new(note).size(super::style::SMALL).color(color))
                    .wrap(),
            );
        }
    }

    /// The skills fetched or copied, before they are added: for each its name, description and
    /// origin, its files and what it can run; then « Installer » and « Annuler ».
    fn skill_preview(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let Some(pending) = &self.skill_add.pending else {
            return;
        };
        let n = pending.skills.len();
        let shown = if self.skill_add.pending_all {
            n
        } else {
            n.min(SKILLS_SHOWN)
        };
        let updating = matches!(
            self.skill_add.from,
            AddFrom::Update(_) | AddFrom::UpdateAll
        );
        // Many updates: one sentence for those whose new version brings nothing to look at, so
        // that the others are read.
        let quiet: Vec<usize> = if updating && n > 1 && !self.skill_add.pending_all {
            (0..n)
                .filter(|i| nothing_new(&pending.skills[*i]))
                .collect()
        } else {
            Vec::new()
        };
        let in_full: Vec<usize> = if updating && n > 1 {
            (0..n).filter(|i| !quiet.contains(i)).collect()
        } else {
            (0..shown).collect()
        };
        let mut toggle: Option<usize> = None;
        let (mut install, mut cancel, mut all) = (false, false, false);
        let small = |text: String, color: Color32| {
            egui::Label::new(RichText::new(text).size(super::style::SMALL).color(color)).wrap()
        };
        ui.add_space(6.0);
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, l.border))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(
                    RichText::new(if updating && n > 1 {
                        crate::trf!(
                            "{n} nouvelles versions à vérifier avant la mise à jour",
                            "{n} new versions to check before updating"
                        )
                    } else if updating {
                        crate::tr!(
                            "Nouvelle version à vérifier avant la mise à jour",
                            "New version to check before updating"
                        )
                        .to_string()
                    } else if n == 1 {
                        crate::tr!(
                            "À vérifier avant de l'ajouter",
                            "To check before adding it"
                        )
                        .to_string()
                    } else {
                        crate::trf!(
                            "{n} skills à vérifier avant de les ajouter",
                            "{n} skills to check before adding them"
                        )
                    })
                    .font(semibold(super::style::SMALL))
                    .color(t.secondary),
                );
                if !pending.missing.is_empty() {
                    let names: Vec<String> =
                        pending.missing.iter().map(|m| format!("« {m} »")).collect();
                    ui.add(small(
                        crate::trf!(
                            "Introuvable dans son dépôt, laissé de côté : {}",
                            "Not found in its repository, left out: {}",
                            joined(&names, 6)
                        ),
                        super::style::ORANGE,
                    ));
                }
                if !quiet.is_empty() {
                    let names: Vec<&str> = quiet
                        .iter()
                        .map(|i| pending.skills[*i].fetched.name.as_str())
                        .collect();
                    ui.add(small(
                        crate::trf!(
                            "La vérification de sécurité ne trouve rien de nouveau dans {} d'entre elles : {}.",
                            "The security check finds nothing new in {} of them: {}.",
                            names.len(),
                            names.join(", ")
                        ),
                        t.text,
                    ));
                    let more = crate::tr!("Voir ce qui change dans chacune", "See what changes in each");
                    all = super::projects::quiet_link_flush(ui, more, t).clicked();
                    if !in_full.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(crate::trf!(
                                "À regarder de plus près ({})",
                                "To look at more closely ({})",
                                in_full.len()
                            ))
                            .font(semibold(super::style::SMALL))
                            .color(t.secondary),
                        );
                    }
                }
                for (at, &i) in in_full.iter().enumerate() {
                    let s = &pending.skills[i];
                    ui.add_space(if at == 0 { 6.0 } else { 14.0 });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(&s.fetched.name)
                                .font(semibold(super::style::BODY))
                                .color(t.text),
                        );
                        ui.label(
                            RichText::new(staged_origin(&s.fetched))
                                .size(super::style::SMALL)
                                .color(t.tertiary),
                        )
                        .on_hover_text(s.fetched.url());
                        if let Some(r) = &s.fetched.scan {
                            scan_badge(ui, r);
                        }
                    });
                    if let Some(line) = replaces_line(&s.fetched, &s.replaces) {
                        ui.add(small(line, t.secondary));
                    }
                    // What changes from the copy it replaces: its files, then the scan.
                    if let Some((_, old)) = s.replaces.first() {
                        ui.label(
                            RichText::new(if s.changes.is_empty() {
                                crate::tr!(
                                    "Mêmes fichiers que sa copie",
                                    "Same files as its copy"
                                )
                                .to_string()
                            } else {
                                crate::trf!(
                                    "Changements depuis sa copie : {} fichier(s)",
                                    "Changes since its copy: {} file(s)",
                                    s.changes.len()
                                )
                            })
                            .font(semibold(super::style::SMALL))
                            .color(t.secondary),
                        );
                        // Rows as tall as their text, not as a button.
                        ui.spacing_mut().interact_size.y = 0.0;
                        let most = if updating && n > 1 { 4 } else { 12 };
                        for line in change_lines(&s.changes, most) {
                            ui.horizontal(|ui| {
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(line)
                                        .font(FontId::monospace(super::style::SMALL))
                                        .color(t.text),
                                );
                            });
                        }
                        if let Some(r) = &s.fetched.scan {
                            for (danger, line) in update_scan_lines(old.scan.as_ref(), r, 8) {
                                let color = if danger { super::style::RED } else { t.secondary };
                                ui.add(small(line, color));
                            }
                        }
                    }
                    if s.description.trim().is_empty() {
                        ui.add(small(
                            crate::tr!("Sans description.", "No description.").into(),
                            t.tertiary,
                        ));
                    } else {
                        ui.add(small(s.description.clone(), t.secondary));
                    }
                    let c = &s.contents;
                    let open = self.skill_add.details_open.contains(&i);
                    // One line: its files and whether it runs anything; the files, the
                    // commands and the findings only in its detail, on a click.
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let parts = preview_digest(c);
                        for (k, (part, color)) in parts.into_iter().enumerate() {
                            if k > 0 {
                                ui.label(
                                    RichText::new(" · ")
                                        .size(super::style::SMALL)
                                        .color(t.secondary),
                                );
                            }
                            ui.label(
                                RichText::new(part)
                                    .size(super::style::SMALL)
                                    .color(color.unwrap_or(t.secondary)),
                            );
                        }
                        ui.add_space(10.0);
                        let link = if open {
                            crate::tr!("Masquer le détail", "Hide the detail")
                        } else {
                            crate::tr!("Voir le détail", "Show the detail")
                        };
                        if super::projects::quiet_link(ui, link, t)
                            .on_hover_text(crate::tr!(
                                "Ses fichiers, ce qu'il peut exécuter et ce que la vérification de sécurité a trouvé.",
                                "Its files, what it can run and what the security check found."
                            ))
                            .clicked()
                        {
                            toggle = Some(i);
                        }
                    });
                    if open {
                        preview_details(ui, c, s.fetched.scan.as_ref(), t);
                    }
                    // A danger is said under the line, the detail open or not.
                    if let Some(r) = &s.fetched.scan
                        && r.verdict() == crate::skills::scan::Verdict::Danger
                    {
                        ui.add(small(
                            if updating {
                                crate::tr!(
                                    "Vous pouvez le mettre à jour pour le regarder de près, mais il ne pourra être activé qu'après votre confirmation.",
                                    "You can update it to look at it closely, but it can only be switched on once you confirm."
                                )
                            } else {
                                crate::tr!(
                                    "Vous pouvez l'ajouter pour le regarder de près, mais il ne pourra être activé qu'après votre confirmation.",
                                    "You can add it to look at it closely, but it can only be switched on once you confirm."
                                )
                            }
                            .into(),
                            super::style::RED,
                        ));
                    }
                }
                if n > shown && !updating {
                    ui.add_space(6.0);
                    let more = format!("{} ({n})", crate::tr!("Afficher tout", "Show all"));
                    all = super::projects::quiet_link(ui, &more, t).clicked();
                }
                ui.add_space(10.0);
                ui.add(small(
                    if updating {
                        crate::tr!(
                            "La vérification de sécurité lit ses fichiers sans rien exécuter : elle repère des signes connus, elle ne prouve pas qu'un skill est sûr. La copie d'Orchestra n'est remplacée que si vous cliquez « Mettre à jour ». Si elle est activée, la nouvelle version le reste, sauf si la vérification y trouve un danger : il faudra alors la réactiver.",
                            "The security check reads its files without running anything: it spots known signs, it doesn't prove a skill is safe. Orchestra's copy is only replaced if you click « Update ». If it is switched on, the new version stays switched on, unless the check finds a danger in it: you'll then have to switch it on again."
                        )
                    } else {
                        crate::tr!(
                            "La vérification de sécurité lit ses fichiers sans rien exécuter : elle repère des signes connus, elle ne prouve pas qu'un skill est sûr. Rien n'est ajouté tant que vous ne cliquez pas « Ajouter ». Une fois ajouté, il n'est encore lu par aucune IA tant qu'il n'est pas activé.",
                            "The security check reads its files without running anything: it spots known signs, it doesn't prove a skill is safe. Nothing is added until you click « Add ». Once added, no AI reads it until it is switched on."
                        )
                    }
                    .into(),
                    t.tertiary,
                ));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let label = if updating && n > 1 {
                        crate::trf!("Mettre à jour les {n} skills", "Update the {n} skills")
                    } else if updating {
                        crate::tr!("Mettre à jour", "Update").to_string()
                    } else if n == 1 {
                        crate::tr!("Ajouter", "Add").to_string()
                    } else {
                        crate::trf!("Ajouter les {n} skills", "Add the {n} skills")
                    };
                    install = super::style::primary(ui, &label).clicked();
                    cancel = cancel_button(ui, t, l);
                });
            });
        if let Some(i) = toggle
            && !self.skill_add.details_open.remove(&i)
        {
            self.skill_add.details_open.insert(i);
        }
        if all {
            self.skill_add.pending_all = true;
        }
        if cancel {
            self.skill_add.pending = None;
        } else if install && let Some(pending) = self.skill_add.pending.take() {
            // The copies each skill replaces, by folder: their switch goes to the new one.
            let replaced: Vec<Vec<String>> = pending
                .skills
                .iter()
                .map(|s| s.replaces.iter().map(|(f, _)| f.clone()).collect())
                .collect();
            // The copies replaced, for the sentence once updated.
            let before: Vec<Option<crate::skills::github::Fetched>> = pending
                .skills
                .iter()
                .map(|s| s.replaces.first().map(|(_, f)| f.clone()))
                .collect();
            self.skill_add.note = Some(match pending.install() {
                Ok(added) => {
                    if self.skill_add.from == AddFrom::Github {
                        self.skill_add.url.clear();
                    }
                    // Added from the window: back to the list, the sentence under the button.
                    if self.skill_add.from.in_window() {
                        self.skill_add.adding = false;
                    }
                    // Up to date now: no « new version » left on them, and the sentence goes
                    // under the new copy (renamed at its origin, it has another folder).
                    let store = crate::skills::github::store_dir();
                    for (a, old) in added.iter().zip(&replaced) {
                        self.skill_add.updates.remove(&a.dir);
                        for f in old {
                            self.skill_add.updates.remove(&store.join(f));
                        }
                    }
                    if matches!(self.skill_add.from, AddFrom::Update(_))
                        && let Some(a) = added.first()
                    {
                        self.skill_add.from = AddFrom::Update(a.dir.clone());
                    }
                    use crate::skills::link;
                    let (store, roots) = (crate::skills::github::store_dir(), link::user_roots());
                    // For all projects and in each project, each on its own: (switched on
                    // somewhere, and still switched on everywhere it was).
                    let carried: Vec<(bool, bool)> = added
                        .iter()
                        .zip(&replaced)
                        .map(|(a, old)| {
                            let report = a.fetched.scan.as_ref();
                            let mut all =
                                vec![link::carry_over(&store, old, &a.dir, report, &roots)];
                            for p in &self.skill_add.projects {
                                all.push(link::carry_over_in_project(
                                    &store, old, &a.dir, report, &p.folder,
                                ));
                            }
                            let was = all.iter().any(|c| c.0);
                            (was, was && all.iter().all(|c| c.0 == c.1))
                        })
                        .collect();
                    if updating {
                        (true, skills_updated_note(&added, &before, &carried))
                    } else {
                        (true, skills_added_carried_note(&added, &carried))
                    }
                }
                Err(e) => (false, e),
            });
            // Read the folders again at once, to list what was just added.
            self.skills_seen = None;
        }
    }

    /// Settings › Skills › Suggestions, last: the suggested packs of skills (`skills::packs`),
    /// each with what it brings, the template it comes with, its skills (✓: already in
    /// Orchestra) and « Voir et ajouter… », which fetches those not in Orchestra yet, to be
    /// shown and scanned like any addition before they are added together.
    fn skill_packs(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let head = ui.label(
            RichText::new(crate::tr!("Pour commencer", "To start with"))
                .font(semibold(super::style::HEADING))
                .color(t.text),
        );
        if std::mem::take(&mut self.skill_add.reveal_packs) {
            head.scroll_to_me(Some(egui::Align::TOP));
        }
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Des lots de skills publics, selon le genre de projet. Vous voyez leurs fichiers et leur vérification de sécurité avant de les ajouter.",
                    "Sets of public skills, by kind of project. You see their files and their security check before adding them."
                ))
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        self.skill_pack_rows(ui, t, l, &crate::skills::packs::PACKS);
    }

    /// The tab « Catalogue » of « Ajouter un skill »: the catalog's selection
    /// (`skills::packs::SELECTION`), a few well-known skills listed under the skills.sh search,
    /// each fetched, shown and scanned like a pack's skills on a click.
    fn skill_selection(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        ui.add_space(8.0);
        ui.label(
            RichText::new(crate::tr!("Sélection du catalogue", "The catalog's selection"))
                .font(semibold(super::style::BODY))
                .color(t.text),
        );
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Des skills connus, prêts à ajouter.",
                    "Well-known skills, ready to add."
                ))
                .size(super::style::SMALL)
                .color(t.tertiary),
            )
            .wrap(),
        );
        self.skill_pack_rows(ui, t, l, &crate::skills::packs::SELECTION);
    }

    /// One row per pack of `packs`: what it brings, its template, its skills (✓: already in
    /// Orchestra), its repositories and « Voir et ajouter… ».
    fn skill_pack_rows(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        l: &Look,
        packs: &'static [crate::skills::packs::Pack],
    ) {
        use crate::skills::packs::PackSkill;
        let mut go: Option<(&'static str, Vec<PackSkill>)> = None;
        for pack in packs {
            let added = &self.skill_add.added;
            let to_add = pack.to_add(added);
            let names: Vec<String> = pack
                .skills
                .iter()
                .map(|s| {
                    if s.is_in(added) {
                        format!("{} ✓", s.name())
                    } else {
                        s.name().to_string()
                    }
                })
                .collect();
            let mut repos: Vec<&str> = pack.skills.iter().map(|s| s.repo).collect();
            repos.sort_unstable();
            repos.dedup();
            let with = match pack.templates.first() {
                Some(tpl) => crate::trf!(
                    " Proposé avec le modèle de projet « {} ».",
                    " Suggested with the « {} » project template.",
                    tpl.label()
                ),
                None => String::new(),
            };
            let desc = format!(
                "{}{with}\n{} · {}",
                pack.description(),
                names.join(", "),
                repos.join(", ")
            );
            let title = if pack.skills.len() == 1 {
                pack.label().to_string()
            } else {
                crate::trf!(
                    "{} ({} skills)",
                    "{} ({} skills)",
                    pack.label(),
                    pack.skills.len()
                )
            };
            let installing = self.skill_add.busy && self.skill_add.from == AddFrom::Pack(pack.id);
            row(ui, &title, &desc, t, |ui| {
                if installing {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if to_add.is_empty() {
                    ui.label(
                        RichText::new(crate::tr!("Ajouté ✓", "Added ✓"))
                            .size(super::style::SMALL)
                            .color(t.tertiary),
                    );
                } else {
                    let free = !self.skill_add.busy;
                    let label = if to_add.len() == pack.skills.len() {
                        crate::tr!("Voir et ajouter…", "See and add…").to_string()
                    } else {
                        crate::trf!(
                            "Voir et ajouter les {} autres…",
                            "See and add the {} others…",
                            to_add.len()
                        )
                    };
                    let r = ui.add_enabled_ui(free, |ui| button(ui, &label, t, l));
                    if r.inner.clicked() && free {
                        go = Some((pack.id, to_add.clone()));
                    }
                }
            });
            for s in pack.skills {
                if let Some(other) = s.taken_by(added) {
                    let text = if pack.in_selection() {
                        crate::trf!(
                            "« {} » : un autre skill de ce nom est déjà dans Orchestra ({}), celui de la sélection est laissé de côté.",
                            "« {} »: another skill of that name is already in Orchestra ({}), the selection's one is left out.",
                            s.name(),
                            other.fetched.url()
                        )
                    } else {
                        crate::trf!(
                            "« {} » : un autre skill de ce nom est déjà dans Orchestra ({}), celui du pack est laissé de côté.",
                            "« {} »: another skill of that name is already in Orchestra ({}), the pack's one is left out.",
                            s.name(),
                            other.fetched.url()
                        )
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(text)
                            .size(super::style::SMALL)
                            .color(t.tertiary),
                        )
                        .wrap(),
                    );
                }
            }
            self.skill_add_status(ui, t, l, &AddFrom::Pack(pack.id));
        }
        if let Some((id, skills)) = go {
            self.fetch_pack_skills(ui.ctx(), AddFrom::Pack(id), skills);
        }
    }

    /// The tab « Catalogue » of « Ajouter un skill »: « Rechercher dans skills.sh », the words
    /// under it, then the skills found, each with « Ajouter » (fetched from GitHub like an
    /// address, that skill only) or « Ajouté » once it is in Orchestra's folder.
    fn skill_from_catalog(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::skills::catalog;
        if let Some(found) = self.skill_add.searched.lock_or_recover().take() {
            self.skill_add.searching = false;
            self.skill_add.found_all = false;
            self.skill_add.found = Some(found);
        }
        ui.add_space(8.0);
        let ready = !self.skill_add.searching
            && self.skill_add.query.trim().chars().count() >= catalog::MIN_CHARS;
        let mut go = false;
        row(
            ui,
            crate::tr!("Rechercher dans skills.sh", "Search skills.sh"),
            crate::tr!(
                "Le catalogue public de skills. Seuls les mots tapés sont envoyés à skills.sh ; un skill trouvé est récupéré depuis GitHub.",
                "The public catalog of skills. Only the words typed are sent to skills.sh; a skill found is fetched from GitHub."
            ),
            t,
            |ui| {
                if self.skill_add.searching {
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    let r = ui.add_enabled_ui(ready, |ui| {
                        button(ui, crate::tr!("Rechercher", "Search"), t, l)
                    });
                    go |= r.inner.clicked() && ready;
                }
            },
        );
        let r = ui.add(field(
            &mut self.skill_add.query,
            crate::tr!(
                "pdf, revue de code, tests…",
                "pdf, code review, tests…"
            ),
            f32::INFINITY,
            t,
            l,
        ));
        go |= ready && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if go {
            self.skill_add.searching = true;
            let (query, slot, c) = (
                self.skill_add.query.trim().to_string(),
                self.skill_add.searched.clone(),
                ui.ctx().clone(),
            );
            std::thread::spawn(move || {
                let got = catalog::search(&query);
                *slot.lock_or_recover() = Some((query, got));
                c.request_repaint();
            });
        }
        let Some((query, found)) = &self.skill_add.found else {
            return;
        };
        let list = match found {
            Err(e) => {
                ui.add(
                    egui::Label::new(
                        RichText::new(e)
                            .size(super::style::SMALL)
                            .color(super::style::RED),
                    )
                    .wrap(),
                );
                return;
            }
            Ok(list) if list.is_empty() => {
                ui.label(
                    RichText::new(crate::trf!(
                        "Aucun skill trouvé pour « {query} ».",
                        "No skill found for « {query} »."
                    ))
                    .size(super::style::SMALL)
                    .color(t.tertiary),
                );
                return;
            }
            Ok(list) => list.clone(),
        };
        let shown = if self.skill_add.found_all {
            list.len()
        } else {
            list.len().min(SKILLS_SHOWN)
        };
        let mut add: Option<catalog::Found> = None;
        for f in &list[..shown] {
            let desc = format!("{} · {}", f.repo, catalog::installs_label(f.installs));
            let installing = self.skill_add.busy
                && self.skill_add.from == AddFrom::Catalog(f.repo.clone(), f.skill.clone());
            let added = f.is_in(&self.skill_add.added);
            row(ui, &f.name, &desc, t, |ui| {
                if installing {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if added {
                    // As high as the button it replaces: the rows below don't move.
                    let text = crate::tr!("Ajouté ✓", "Added ✓");
                    let w = ui
                        .painter()
                        .layout_no_wrap(
                            text.to_string(),
                            FontId::proportional(super::style::SMALL),
                            t.tertiary,
                        )
                        .size()
                        .x;
                    ui.add_sized(
                        egui::vec2(w + 2.0, 30.0),
                        egui::Label::new(
                            RichText::new(text)
                                .size(super::style::SMALL)
                                .color(t.tertiary),
                        ),
                    );
                } else {
                    let free = !self.skill_add.busy;
                    let r = ui.add_enabled_ui(free, |ui| {
                        button(ui, crate::tr!("Ajouter", "Add"), t, l)
                    });
                    if r.inner.clicked() && free {
                        add = Some(f.clone());
                    }
                }
                let page = f.page();
                if super::projects::quiet_link(ui, "skills.sh ↗", t)
                    .on_hover_text(&page)
                    .clicked()
                    && let Err(e) = crate::opener::open_url(&page)
                {
                    eprintln!("orchestra: {e}");
                }
            });
        }
        if list.len() > shown {
            let more = format!(
                "{} ({})",
                crate::tr!("Afficher tout", "Show all"),
                list.len()
            );
            if super::projects::quiet_link(ui, &more, t).clicked() {
                self.skill_add.found_all = true;
            }
        }
        if let Some(f) = add {
            self.skill_add
                .start(AddFrom::Catalog(f.repo.clone(), f.skill.clone()));
            let (done, c) = (self.skill_add.done.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let got = crate::skills::github::preview_skill(
                    &f.repo,
                    &f.skill,
                    &crate::skills::github::store_dir(),
                );
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
        self.skill_add_status(ui, t, l, &AddFrom::Catalog(String::new(), String::new()));
    }
}

#[cfg(test)]
mod skill_uses_tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// Settings › AI › Skills: a skill's uses are written under it, and pointing at them
    /// says where they were counted.
    #[test]
    fn a_skills_uses_are_shown_and_explained() {
        let mut h = Harness::builder().with_size([700.0, 300.0]).build_ui_state(
            |ui, draw: &mut bool| {
                if !*draw {
                    return;
                }
                let t = tone(ui.visuals().dark_mode);
                skill_uses_label(ui, 3, true, &t);
                skill_uses_label(ui, 0, false, &t);
            },
            false,
        );
        setup_style(&h.ctx);
        setup_fonts(&h.ctx);
        h.run();
        *h.state_mut() = true;
        h.run();
        h.get_by_label(&skill_uses_line(0));
        h.get_by_label(&skill_uses_line(3)).hover();
        h.run();
        let said = crate::tr!("les sessions de ce projet", "this project's sessions");
        assert!(h.query_by_label_contains(said).is_some());
    }
}

#[cfg(test)]
mod recommendation_tests {
    use super::*;
    use crate::skills::recommend::Recommendation;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct S {
        draw: bool,
        free: bool,
        have: Option<std::path::PathBuf>,
        clicks: usize,
    }

    /// A recommended skill says why it is there; its button only gives the click, and waits
    /// while another addition runs.
    #[test]
    fn a_recommended_skill_waits_for_a_click() {
        let state = S {
            draw: false,
            free: false,
            have: None,
            clicks: 0,
        };
        let mut h = Harness::builder()
            .with_size([700.0, 300.0])
            .build_ui_state(
                |ui, s: &mut S| {
                    if !s.draw {
                        return;
                    }
                    let dark = ui.visuals().dark_mode;
                    let (t, l) = (tone(dark), super::super::settings::look(dark));
                    let r = Recommendation {
                        skill: crate::skills::packs::find("pdf").unwrap(),
                        what: "Lit des PDF",
                        why: "modèle".into(),
                        have: s.have.clone(),
                        record: None,
                    };
                    s.clicks += recommendation_row(ui, &r, false, s.free, &t, &l) as usize;
                },
                state,
            );
        setup_style(&h.ctx);
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().draw = true;
        h.run();
        h.get_by_label("Lit des PDF · modèle\nAnthropic");
        let add = crate::tr!("Voir et ajouter…", "See and add…");
        h.get_by_label(add).click();
        h.run();
        assert_eq!(h.state().clicks, 0, "another addition runs");
        h.state_mut().free = true;
        h.run();
        assert_eq!(h.state().clicks, 0, "nothing without a click");
        h.get_by_label(add).click();
        h.run();
        assert_eq!(h.state().clicks, 1);
        h.state_mut().have = Some("/store/pdf".into());
        h.run();
        let on = crate::tr!("Activer pour ce projet", "Switch on for this project");
        h.get_by_label(on);
        assert!(h.query_by_label(add).is_none());
    }

    /// The skills read in a project: those of all projects and its own, not another's.
    #[test]
    fn the_skills_of_another_project_are_not_active_here() {
        use crate::skills::{Agent, Origin, Scope, Skill};
        let skill = |name: &str, folder: &str, scope: Scope| Skill {
            name: name.into(),
            description: String::new(),
            scope,
            agents: vec![Agent::ClaudeCode],
            paths: vec![std::path::Path::new("/skills").join(folder)],
            origin: Origin::Installed,
        };
        let of = |id: &str| Scope::Project {
            id: id.into(),
            title: id.into(),
        };
        let installed = [
            skill("PDF", "pdf-tools", Scope::Global),
            skill("tdd", "tdd", of("here")),
            skill("ponytail", "ponytail", of("there")),
        ];
        let got = active_names(&active_skills(&SkillAdd::default(), &installed, "here"));
        let mut got: Vec<&str> = got.iter().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, ["pdf", "pdf-tools", "tdd"]);
    }

    /// Skills of a same category are pointed at before any AI is asked; what it finds takes
    /// their place, and nothing shows when no AI reads two skills.
    #[test]
    fn skills_that_may_clash_are_said_then_compared_on_a_click() {
        use crate::skills::Agent;
        use crate::skills::overlap::{Active, Clash, Kind};
        struct S {
            draw: bool,
            agents: [Agent; 2],
            more: usize,
            found: Option<Result<Vec<Clash>, String>>,
            clicks: usize,
        }
        let state = S {
            draw: false,
            agents: [Agent::ClaudeCode, Agent::Codex],
            more: 0,
            found: None,
            clicks: 0,
        };
        let mut h = Harness::builder()
            .with_size([700.0, 300.0])
            .build_ui_state(
                |ui, s: &mut S| {
                    if !s.draw {
                        return;
                    }
                    let dark = ui.visuals().dark_mode;
                    let (t, l) = (tone(dark), super::super::settings::look(dark));
                    let skill = |name: &str, agent| Active {
                        name: name.into(),
                        description: String::new(),
                        agents: vec![agent],
                        paths: vec![],
                        fingerprint: String::new(),
                        chosen: true,
                        on_request: false,
                    };
                    let mut skills = vec![
                        skill("tdd", s.agents[0]),
                        skill("webapp-testing", s.agents[1]),
                    ];
                    skills.extend((0..s.more).map(|i| skill(&format!("s{i}"), s.agents[0])));
                    let found = s.found.as_ref();
                    s.clicks += overlap_row(ui, &skills, found, false, &t, &l) as usize;
                },
                state,
            );
        setup_style(&h.ctx);
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().draw = true;
        h.run();
        let compare = crate::tr!("Comparer", "Compare");
        assert!(h.query_by_label(compare).is_none(), "no AI reads both");
        h.state_mut().agents[1] = Agent::ClaudeCode;
        h.run();
        h.get_by_label_contains("Tests : tdd, webapp-testing");
        assert_eq!(h.state().clicks, 0, "no AI is asked without a click");
        h.get_by_label(compare).click();
        h.run();
        assert_eq!(h.state().clicks, 1);
        h.state_mut().found = Some(Ok(vec![Clash {
            kind: Kind::Duplicate,
            a: "tdd".into(),
            b: "webapp-testing".into(),
            why: "Les deux testent.".into(),
        }]));
        h.run();
        h.get_by_label("Les deux testent.");
        assert!(h.query_by_label_contains("Tests : tdd").is_none());
        h.state_mut().more = 4;
        h.run();
        assert!(h.query_by_label_contains("Claude Code 6").is_none());
        h.state_mut().more = 5;
        h.run();
        h.get_by_label_contains("Claude Code 7");
    }
}

#[cfg(test)]
mod line_tests {
    #[test]
    fn a_skill_on_for_some_projects_only_says_where() {
        let one = vec!["Site".to_string()];
        let two = vec!["Site".to_string(), "Blog".to_string()];
        // Switched on for all projects: the switch says it all.
        assert_eq!(super::project_only_line(true, &one), None);
        assert_eq!(super::project_only_line(false, &[]), None);
        let site = super::project_only_line(false, &one).unwrap();
        assert!(site.contains("« Site »"), "{site}");
        let both = super::project_only_line(false, &two).unwrap();
        assert!(both.starts_with("2 "), "{both}");
    }
}

#[cfg(test)]
mod wording_tests {
    /// The tools a skill allows are said in words; a rule the words don't know stays as is.
    #[test]
    fn a_tool_rule_is_said_in_words() {
        use super::tool_rule_words as words;
        assert_eq!(words("Bash").unwrap(), "lancer n'importe quelle commande");
        assert_eq!(words("Bash(*)").unwrap(), "lancer n'importe quelle commande");
        assert_eq!(
            words("Bash(python3 scripts/extract.py:*)").unwrap(),
            "lancer « python3 scripts/extract.py … »"
        );
        assert_eq!(words("Bash(git status)").unwrap(), "lancer « git status »");
        assert_eq!(words("Read").unwrap(), "lire des fichiers");
        assert_eq!(words("WebFetch(domain:x.com)").unwrap(), "lire des pages web");
        assert_eq!(words("mcp__x__y"), None);
    }

    /// An open skill says the words to type, and whether the AI may start it by itself.
    #[test]
    fn a_skill_says_how_to_use_it() {
        let asked = super::how_to_use("grill-me", true);
        assert!(asked.starts_with("Seulement") && asked.contains("/grill-me"));
        let free = super::how_to_use("tdd", false);
        assert!(free.contains("d'elle-même") && free.contains("/tdd"));
    }

    /// Each row of « Pour un projet ▾ » says what a click does.
    #[test]
    fn the_switch_menu_says_on_or_off() {
        use super::switch_menu_label as label;
        assert_eq!(label(None, false), "Activer pour tous les projets");
        assert_eq!(label(None, true), "Désactiver pour tous les projets");
        assert_eq!(label(Some("Site"), true), "Désactiver pour le projet « Site »");
    }
}

#[cfg(test)]
mod removal_tests {
    use super::*;

    #[test]
    fn removing_a_skill_says_which_ais_lose_it() {
        let on = removal_sentence("pdf", "Claude Code, Codex");
        assert!(on.contains("(Claude Code, Codex)") && on.contains("dans chaque projet"));
        let off = removal_sentence("pdf", "");
        assert!(off.contains("aucune IA") && !off.contains("()"));
    }
}

#[cfg(test)]
mod skills_tests {
    use crate::skills::{Agent, Origin, Scope, Skill};

    fn skill(name: &str, scope: Scope, origin: Origin) -> Skill {
        Skill {
            name: name.into(),
            description: String::new(),
            scope,
            agents: vec![Agent::ClaudeCode, Agent::Codex],
            paths: Vec::new(),
            origin,
        }
    }

    /// Settings › AI › Skills: each skill says how many times it was used in the sessions.
    #[test]
    fn skill_uses_are_written_out() {
        let said = [0, 1, 12].map(super::skill_uses_line);
        if !crate::i18n::en() {
            assert_eq!(
                said,
                [
                    "pas utilisé en 60 jours",
                    "utilisé 1 fois en 60 jours",
                    "utilisé 12 fois en 60 jours"
                ]
            );
        } else {
            assert_eq!(said, ["not used in 60 days", "used once in 60 days", "used 12 times in 60 days"]);
        }
    }

    /// Settings › Skills: one list; a skill an AI reads from its own folder says who manages
    /// it and, when it is a project's, which project; the AIs that read it are in its detail.
    #[test]
    fn a_skill_of_an_ai_says_who_manages_it() {
        let p = Scope::Project {
            id: "p1".into(),
            title: "Orchestra".into(),
        };
        let skills = [
            skill("pdf", Scope::Global, Origin::Installed),
            skill("imagegen", Scope::Global, Origin::BuiltIn),
            skill("release", p.clone(), Origin::Installed),
        ];
        assert_eq!(super::managed_by(&skills[0]), "géré par Claude Code, Codex");
        assert_eq!(
            super::managed_by(&skills[2]),
            "géré par Claude Code, Codex · projet « Orchestra »"
        );
        assert_eq!(super::skill_where(&skills[0]), "Claude Code · Codex");
        assert!(super::skill_where(&skills[1]).starts_with("Claude Code · Codex · "));
    }

    /// After « Ajouter depuis GitHub »: the skills, the repository and the short commit.
    #[test]
    fn the_github_note_names_the_skills_and_their_commit() {
        use crate::skills::github::{Added, Fetched};
        let added = |name: &str| Added {
            fetched: Fetched {
                name: name.into(),
                repo: "acme/skills".into(),
                path: format!("skills/{name}"),
                commit: "0123456789abcdef0123456789abcdef01234567".into(),
                reference: String::new(),
                added_at: 0,
                folder: String::new(),
                scan: None,
                autonomous: None,
                facts: Default::default(),
            },
            description: String::new(),
            dir: std::path::PathBuf::new(),
        };
        let one = super::skills_added_note(&[added("pdf")]);
        assert!(one.contains("« pdf »") && one.contains("acme/skills") && one.contains("0123456"));
        assert!(!one.contains("01234567"));
        let two = super::skills_added_note(&[added("pdf"), added("notes")]);
        assert!(two.contains("2 ") && two.contains("« notes »"));
        assert!(super::skills_added_note(&[]).is_empty());
        assert_eq!(
            super::skill_fetched_where(&added("pdf")),
            "acme/skills, version 0123456"
        );

        // Copied from a folder of this computer: the folder chosen, and that it is a copy.
        let local = |folder: &str, name: &str| Added {
            fetched: Fetched {
                name: name.into(),
                repo: String::new(),
                path: String::new(),
                commit: String::new(),
                reference: String::new(),
                added_at: 0,
                folder: folder.into(),
                scan: None,
                autonomous: None,
                facts: Default::default(),
            },
            description: String::new(),
            dir: std::path::PathBuf::new(),
        };
        let one = super::skills_added_note(&[local("/opt/skills/pdf", "pdf")]);
        assert!(
            one.contains("« pdf »") && one.contains("/opt/skills/pdf") && one.contains("copie")
        );
        assert!(!one.contains("commit"));
        let two = super::skills_added_note(&[
            local("/opt/skills/a/pdf", "pdf"),
            local("/opt/skills/notes", "notes"),
        ]);
        assert!(
            two.contains("2 skills ajoutés depuis /opt/skills : "),
            "{two}"
        );
        assert_eq!(
            super::skill_fetched_where(&local("/opt/skills/pdf", "pdf")),
            "copie de /opt/skills/pdf"
        );
        let long =
            super::skill_fetched_where(&local(&format!("/opt/{}/pdf", "x".repeat(80)), "pdf"));
        assert!(
            long.starts_with("copie de …") && long.ends_with("xxx/pdf"),
            "{long}"
        );
    }

    /// A skill of Orchestra says for which AIs it is switched on, and which AIs already have
    /// another skill of its name.
    #[test]
    fn a_skill_says_which_ais_it_is_switched_on_for() {
        use crate::skills::link::{Refused, Spot, roots};
        let rs = roots(std::path::Path::new("/h"), &|_| None);
        let at = |s: [Spot; 3]| -> Vec<_> { rs.iter().cloned().zip(s).collect() };
        let (on, line, taken) = super::switch_status("pdf", None, &at([Spot::Off; 3]));
        assert!(!on && line == "pas encore activé" && taken.is_none());
        let (on, line, taken) =
            super::switch_status("pdf", None, &at([Spot::On, Spot::On, Spot::Taken]));
        assert!(on);
        assert_eq!(line, "tous les projets · Claude Code, Codex, Gemini");
        assert_eq!(taken.unwrap(), "Copilot : déjà un autre « pdf »");
        // For one project only.
        let ps = crate::skills::link::project_roots(std::path::Path::new("/p"));
        let at = |s: [Spot; 3]| -> Vec<_> { ps.iter().cloned().zip(s).collect() };
        let (on, line, taken) =
            super::switch_status("pdf", Some("Site"), &at([Spot::On, Spot::On, Spot::Taken]));
        assert!(on);
        assert_eq!(line, "projet « Site » · Claude Code, Codex, Gemini");
        assert_eq!(
            taken.unwrap(),
            "projet « Site », Copilot : déjà un autre « pdf »"
        );
        // Switched off somewhere, it says where it stays switched on.
        use super::switched_off_sentence as off;
        assert!(off("pdf", None, false, &[]).contains("ne le liront plus"));
        assert!(
            off("pdf", None, false, &["« Site »".into()])
                .contains("reste activé pour le projet « Site »")
        );
        assert!(off("pdf", Some("Site"), true, &[]).contains("les IA le lisent encore"));
        assert!(off("pdf", Some("Site"), false, &[]).contains("ne l'y liront plus"));
        assert!(super::refused_note("pdf", &Refused::Nowhere(String::new()))
            .contains("aucune IA"));
        assert!(super::refused_note("pdf", &Refused::Changed).contains("ont changé"));

        // A skill replacing a switched-on copy says whether it stays switched on.
        use crate::skills::github::{Added, Fetched};
        let added = Added {
            fetched: Fetched {
                name: "pdf".into(),
                repo: "acme/skills".into(),
                path: String::new(),
                commit: "0123456789".into(),
                reference: String::new(),
                added_at: 0,
                folder: String::new(),
                scan: None,
                autonomous: None,
                facts: Default::default(),
            },
            description: String::new(),
            dir: std::path::PathBuf::new(),
        };
        let plain = super::skills_added_carried_note(&[added.clone()], &[(false, false)]);
        assert!(plain.ends_with("Il n'est encore lu par aucune IA."), "{plain}");
        let kept = super::skills_added_carried_note(&[added.clone()], &[(true, true)]);
        assert!(!kept.contains("aucune IA") && kept.ends_with("il reste activé."), "{kept}");
        let off = super::skills_added_carried_note(&[added], &[(true, false)]);
        assert!(off.contains("Il n'est encore lu par aucune IA.") && off.contains("désactivé"));
    }

    /// Before a skill is added: what it can run, one line per kind, and its files' tags.
    #[test]
    fn what_a_skill_runs_is_written_out() {
        use crate::skills::preview::{Contents, File, Kind};
        let file = |path: &str, kind, executable| File {
            path: path.into(),
            bytes: 10,
            kind,
            executable,
        };
        let mut c = Contents {
            files: vec![
                file("SKILL.md", Kind::Other, false),
                file("scripts/a.py", Kind::Script, false),
                file("bin/tool", Kind::Program, true),
            ],
            ..Default::default()
        };
        assert_eq!(super::file_tag(&c.files[0]), None);
        assert_eq!(super::file_tag(&c.files[1]), Some("script"));
        assert_eq!(super::file_tag(&c.files[2]), Some("programme"));
        assert_eq!(
            super::file_tag(&file("x.md", Kind::Other, true)),
            Some("exécutable")
        );
        let runs = super::skill_runs(&c);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].1, "scripts/a.py, bin/tool");
        c.allowed_tools = vec!["Bash(git:*)".into()];
        c.load_commands = vec!["date".into()];
        c.commands = (0..12).map(|i| format!("c{i}")).collect();
        c.hooks = true;
        let runs = super::skill_runs(&c);
        assert_eq!(runs.len(), 5);
        assert!(runs[1].0.contains("chargé") && runs[1].1 == "date");
        assert_eq!(runs[2].1, "Bash(git:*)");
        assert!(runs[2].0.contains("seulement si vous validez le skill"), "{}", runs[2].0);
        assert!(runs[3].1.ends_with("c9 et 2 autres"), "{}", runs[3].1);
        assert!(super::skill_runs(&Contents::default()).is_empty());

        assert_eq!(super::size_label(800), "800 octets");
        assert_eq!(super::size_label(1500), "2 Ko");
        assert_eq!(super::size_label(3 * 1024 * 1024), "3.0 Mo");
    }

    /// Before a skill is added, one line says what its detail holds: its files and whether it
    /// runs anything; the scan's verdict is its badge.
    #[test]
    fn a_skill_to_add_is_summed_up_on_one_line() {
        use crate::skills::preview::{Contents, File, Kind};
        let text = |parts: Vec<(String, Option<super::Color32>)>| {
            parts.into_iter().map(|(s, _)| s).collect::<Vec<_>>().join(" · ")
        };
        let mut c = Contents {
            files: vec![File {
                path: "SKILL.md".into(),
                bytes: 800,
                kind: Kind::Other,
                executable: false,
            }],
            bytes: 800,
            ..Default::default()
        };
        assert_eq!(
            text(super::preview_digest(&c)),
            "1 fichier(s) · 800 octets · ne lance rien"
        );
        c.commands = vec!["git status".into()];
        let parts = super::preview_digest(&c);
        assert_eq!(
            parts[1],
            (
                "peut exécuter des commandes".into(),
                Some(super::super::style::ORANGE)
            )
        );
        assert_eq!(parts.len(), 2);
    }

    /// A scan's verdict is one word on the skill's line: sûr, à vérifier or bloqué, its color
    /// and, on hover, what it means and what the scan found.
    #[test]
    fn the_scan_is_one_badge() {
        use super::super::style::{GREEN, ORANGE, RED};
        use crate::skills::scan::{Finding, Level, Report, Rule};
        let finding = |level| Finding {
            rule: Rule::Network,
            level,
            file: "scripts/a.sh".into(),
            line: 5,
            excerpt: "wget x".into(),
        };
        let mut r = Report {
            rules: crate::skills::scan::RULES,
            at: 0,
            fingerprint: String::new(),
            findings: vec![],
            more: 0,
        };
        assert_eq!(super::scan_badge_label(&r), ("sûr", GREEN));
        assert!(super::scan_badge_hover(&r).contains("rien trouvé de suspect"));
        r.more = 1;
        assert_eq!(super::scan_badge_label(&r), ("à vérifier", ORANGE));
        r.more = 0;
        r.findings = vec![finding(Level::Review)];
        assert_eq!(super::scan_badge_label(&r), ("à vérifier", ORANGE));
        r.findings.insert(0, finding(Level::Danger));
        assert_eq!(super::scan_badge_label(&r), ("bloqué", RED));
        let hover = super::scan_badge_hover(&r);
        assert!(hover.starts_with("Vérification de sécurité : 1 danger, 1 point à vérifier\n"));
        assert!(hover.contains("qu'après votre confirmation"));
        assert!(hover.contains("scripts/a.sh:5"));
    }

    /// The new interface says the verdict in its own words, and where a skill comes from.
    #[test]
    fn the_new_interface_names_the_scan_and_the_source() {
        use super::super::style::{GREEN, ORANGE, RED};
        use crate::skills::github::Fetched;
        use crate::skills::scan::{Finding, Level, Report, Rule};
        let mut r = Report {
            rules: crate::skills::scan::RULES,
            at: 0,
            fingerprint: String::new(),
            findings: vec![],
            more: 0,
        };
        assert_eq!(super::kit_scan_label(&r), ("Scan sûr", GREEN));
        r.more = 1;
        assert_eq!(super::kit_scan_label(&r), ("À vérifier", ORANGE));
        r.findings = vec![Finding {
            rule: Rule::Network,
            level: Level::Danger,
            file: "a.sh".into(),
            line: 1,
            excerpt: "wget x".into(),
        }];
        assert_eq!(super::kit_scan_label(&r), ("Bloqué", RED));
        let mut f = Fetched {
            name: "pdf".into(),
            repo: "acme/skills".into(),
            path: "skills/pdf".into(),
            commit: "0123456789abcdef0123456789abcdef01234567".into(),
            reference: String::new(),
            added_at: 0,
            folder: String::new(),
            scan: None,
            autonomous: None,
            facts: Default::default(),
        };
        assert_eq!(super::skill_source(&f), "Source : acme/skills · skills/pdf");
        f.path.clear();
        assert_eq!(super::skill_source(&f), "Source : acme/skills");
        f.folder = "/tmp/mes-skills/pdf".into();
        assert_eq!(super::skill_source(&f), "Source : /tmp/mes-skills/pdf");
        f.folder.clear();
        f.repo.clear();
        assert_eq!(super::skill_source(&f), "", "nothing to say");
    }

    /// The scan's findings, one line each with where they are, cut with « et n autres ».
    #[test]
    fn what_the_scan_found_is_written_out() {
        use crate::skills::scan::{Finding, Level, Report, Rule};
        let finding = |rule, level, line, excerpt: &str| Finding {
            rule,
            level,
            file: "scripts/a.sh".into(),
            line,
            excerpt: excerpt.into(),
        };
        let mut r = Report {
            rules: crate::skills::scan::RULES,
            at: 0,
            fingerprint: String::new(),
            findings: vec![],
            more: 0,
        };
        assert_eq!(r.summary(), "rien de suspect");
        assert_eq!(super::scan_color(&r), super::super::style::GREEN);
        assert!(super::scan_lines(&r, 8).is_empty());
        r.findings = vec![
            finding(Rule::RemoteScript, Level::Danger, 3, "curl -s x | sh"),
            finding(Rule::Program, Level::Review, 0, ""),
            finding(Rule::Network, Level::Review, 5, "wget x"),
        ];
        r.more = 2;
        assert_eq!(r.summary(), "1 danger, 4 points à vérifier");
        assert_eq!(super::scan_color(&r), super::super::style::RED);
        let lines = super::scan_lines(&r, 2);
        assert_eq!(
            lines,
            [
                (
                    true,
                    "• Télécharge un script et le lance — scripts/a.sh:3 · curl -s x | sh".into()
                ),
                (
                    false,
                    "• Programme compilé, dont le contenu ne peut pas être lu — scripts/a.sh"
                        .into()
                ),
                (false, "… et 3 autre(s)".into()),
            ]
        );
    }

    /// What « Ajouter un skill » adds closes it; a pack or a new version stays in the list.
    #[test]
    fn the_add_window_holds_the_catalog_an_address_and_a_folder() {
        assert!(super::AddFrom::Github.in_window());
        assert!(super::AddFrom::Folder.in_window());
        assert!(super::AddFrom::Catalog("o/r".into(), "s".into()).in_window());
        assert!(super::AddFrom::Pack("ponytail").in_window());
        assert!(!super::AddFrom::Pack("code").in_window());
        assert!(!super::AddFrom::Update("x".into()).in_window());
    }

    #[test]
    fn a_long_description_is_cut_on_one_line() {
        assert_eq!(super::cut_chars("Lit\n  et écrit", 50), "Lit et écrit");
        assert_eq!(super::cut_chars("abcdef ghij", 7), "abcdef…");
    }

    /// Before it is added, a skill already in Orchestra says which copy it replaces, by name
    /// when it was renamed at its origin.
    #[test]
    fn the_copy_a_skill_replaces_is_named() {
        use crate::skills::github::Fetched;
        let f = |name: &str, commit: &str| Fetched {
            name: name.into(),
            repo: "acme/skills".into(),
            path: "skills/pdf".into(),
            commit: commit.repeat(40),
            reference: String::new(),
            added_at: 0,
            folder: String::new(),
            scan: None,
            autonomous: None,
            facts: Default::default(),
        };
        let new = f("pdf-tools", "b");
        assert_eq!(super::replaces_line(&new, &[]), None);
        assert_eq!(
            super::replaces_line(&new, &[("pdf-tools".into(), f("pdf-tools", "a"))]).unwrap(),
            "Remplace sa copie déjà dans Orchestra (acme/skills, version aaaaaaa · skills/pdf)."
        );
        assert_eq!(
            super::replaces_line(&new, &[("pdf".into(), f("pdf", "a"))]).unwrap(),
            "Remplace « pdf », sa copie déjà dans Orchestra sous un autre nom \
             (acme/skills, version aaaaaaa · skills/pdf)."
        );
    }

    /// A new version is said under the skill, then shown with its changes and what the new
    /// scan finds, and once updated the commits are named.
    #[test]
    fn a_new_version_is_said_with_its_changes() {
        use crate::skills::github::{Added, Fetched};
        use crate::skills::scan::{Finding, Level, Report, Rule};
        use crate::skills::update::{Change, ChangeKind, Status};
        let f = |name: &str, commit: &str| Fetched {
            name: name.into(),
            repo: "acme/skills".into(),
            path: "skills/pdf".into(),
            commit: commit.repeat(40),
            reference: String::new(),
            added_at: 0,
            folder: String::new(),
            scan: None,
            autonomous: None,
            facts: Default::default(),
        };
        let old = f("pdf", "a");
        assert_eq!(super::update_label(&Ok(Status::UpToDate), &old), None);
        assert_eq!(super::update_label(&Ok(Status::Pinned), &old), None);
        let (new, line, _) =
            super::update_label(&Ok(Status::Commit("b".repeat(40))), &old).unwrap();
        assert!(new);
        assert_eq!(line, "nouvelle version disponible");
        let (_, _, hover) =
            super::update_label(&Ok(Status::Commit("b".repeat(40))), &old).unwrap();
        assert!(hover.contains("(aaaaaaa → bbbbbbb)"), "{hover}");
        let local = Fetched {
            folder: "/x/pdf".into(),
            ..old.clone()
        };
        let (_, line, _) = super::update_label(&Ok(Status::Folder(2)), &local).unwrap();
        assert_eq!(
            line,
            "nouvelle version : 2 fichier(s) modifié(s) dans son dossier"
        );
        // A failed check is said once above the list, not under the skill.
        let failed: Result<Status, String> = Err("hors ligne".into());
        assert_eq!(super::update_label(&failed, &old), None);
        let up: Result<Status, String> = Ok(Status::UpToDate);
        assert_eq!(super::update_failure_line([&up]), None);
        assert_eq!(
            super::update_failure_line([&up, &failed]).unwrap(),
            "Orchestra n'a pas pu savoir si un skill a une nouvelle version."
        );
        let also: Result<Status, String> = Err("dépôt introuvable".into());
        assert_eq!(
            super::update_failure_line([&failed, &also]).unwrap(),
            "Orchestra n'a pas pu savoir si 2 skills ont une nouvelle version."
        );

        let change = |path: &str, kind, before, after| Change {
            path: path.into(),
            kind,
            before,
            after,
        };
        let lines = super::change_lines(
            &[
                change("a.md", ChangeKind::Added, 0, 10),
                change("b.sh", ChangeKind::Modified, 10, 2048),
                change("c.md", ChangeKind::Removed, 5, 0),
            ],
            2,
        );
        assert_eq!(
            lines,
            [
                "+ a.md (ajouté, 10 octets)",
                "~ b.sh (modifié, 10 octets → 2 Ko)",
                "… et 1 autre(s)"
            ]
        );

        let finding = |rule, level, file: &str| Finding {
            rule,
            level,
            file: file.into(),
            line: 1,
            excerpt: String::new(),
        };
        let report = |findings| Report {
            rules: crate::skills::scan::RULES,
            at: 0,
            fingerprint: String::new(),
            findings,
            more: 0,
        };
        let before = report(vec![finding(Rule::Network, Level::Review, "a.sh")]);
        let same = super::update_scan_lines(Some(&before), &before, 8);
        assert_eq!(
            same,
            [(
                false,
                "La vérification de sécurité ne trouve rien de nouveau par rapport à sa copie."
                    .into()
            )]
        );
        let after = report(vec![finding(Rule::RemoteScript, Level::Danger, "b.sh")]);
        let lines = super::update_scan_lines(Some(&before), &after, 8);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].0 && lines[0].1.contains("(1)"), "{:?}", lines[0]);
        assert!(lines[1].0 && lines[1].1.contains("b.sh"));
        assert_eq!(
            lines[2],
            (
                false,
                "1 point(s) relevé(s) dans sa copie ne le sont plus.".into()
            )
        );

        let added = |name: &str, commit: &str| Added {
            fetched: f(name, commit),
            description: String::new(),
            dir: std::path::PathBuf::from("/s").join(name),
        };
        assert_eq!(
            super::skills_updated_note(&[added("pdf", "b")], &[Some(old.clone())], &[(true, true)]),
            "« pdf » est mis à jour : version aaaaaaa → bbbbbbb. Il reste activé là où il l'était."
        );
        let note = super::skills_updated_note(
            &[added("pdf", "b")],
            &[Some(old.clone())],
            &[(true, false)],
        );
        assert!(note.contains("il est désactivé"), "{note}");
        assert_eq!(
            super::skills_updated_note(&[added("pdf-tools", "a")], &[Some(old)], &[(false, false)]),
            "« pdf » est mis à jour et s'appelle maintenant « pdf-tools »."
        );
        // Many at once: a number, and only those to switch on again.
        let many = ["a", "b", "c", "d"].map(|n| added(n, "b"));
        let mut carried = [(true, true); 4];
        assert_eq!(super::skills_updated_note(&many, &[], &carried), "4 skills sont à jour.");
        carried[2] = (true, false);
        let note = super::skills_updated_note(&many, &[], &carried);
        assert!(note.contains("« c »") && !note.contains("« a »"), "{note}");
    }
}
