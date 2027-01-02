//! "Versions" card of a project: where its git repository stands, and three buttons,
//! Enregistrer, Envoyer, Publier une version. Everything runs in the background with the
//! person's own git and gh; nothing leaves without a click.

use super::icons::Icon;
use super::parts::kit::menu::{self, Item, Menu};
use super::projects::{BLUE, GREEN, ORANGE};
use super::*;
use crate::git::GitState;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type Slot<T> = Arc<Mutex<Option<T>>>;
/// The AI's word on a branch: whether its work is all in main, and why.
type Word = Result<(crate::git::Verdict, String), String>;

struct Entry {
    /// (generation asked, result): a read started before an action finished is ignored.
    state: Slot<(u64, Result<GitState, String>)>,
    last: Option<Result<GitState, String>>,
    fetched: Instant,
    generation: u64,
    /// An action just finished: the state shown is older than it, buttons wait.
    stale: bool,
    /// Asked the remote (git fetch) once since the app started.
    checked: bool,
    /// GitHub Actions runs: slot, last known, when asked.
    runs: Slot<Vec<crate::git::Run>>,
    runs_last: Vec<crate::git::Run>,
    runs_at: Option<Instant>,
    /// Just pushed or published: watch for the new runs more often for a while.
    hot: Option<Instant>,
}

enum Outcome {
    Done(String),
    /// Finished, nothing to say.
    Quiet,
    Failed(String),
    /// A commit message, and the AI that wrote it.
    Message(String, crate::sessions::Tool),
    /// A version number and its notes, and the AI that wrote them.
    Release(String, String, crate::sessions::Tool),
}

struct Job {
    folder: String,
    what: &'static str,
    out: Slot<Outcome>,
}

/// What the person is about to save or publish. `by`: the AI that wrote the text, once it
/// has answered.
#[derive(Clone)]
enum Draft {
    Commit {
        msg: String,
        by: Option<crate::sessions::Tool>,
    },
    Release {
        version: String,
        notes: String,
        by: Option<crate::sessions::Tool>,
    },
}

#[derive(Default)]
pub struct Versions {
    repos: HashMap<String, Entry>,
    /// Running job per project page.
    jobs: HashMap<String, Job>,
    drafts: HashMap<String, Draft>,
    pub status: Option<super::notices::Notice>,
    /// The person isn't a manager of the project's space: publishing a version is not theirs.
    /// Set each time the card is drawn.
    pub manager_only: bool,
    /// gh: (installed, signed in), and who a new repository can belong to; checked in the
    /// background every 30 s while needed.
    gh: Slot<((bool, bool), Option<crate::git::Owners>)>,
    gh_last: Option<(bool, bool)>,
    /// The project they were read for: each may have an account of its own.
    gh_of: String,
    owners: crate::git::Owners,
    gh_checked: Option<Instant>,
    /// The GitHub repository to create, per project.
    new_repo: HashMap<String, NewRepo>,
    /// The branches of each repository (by its root), read in the background each time the Branches part is drawn.
    branch_lists: HashMap<String, BranchList>,
    /// The AI's word on a branch, by (root, branch): None while it reads.
    verdicts: HashMap<(String, String), Slot<Word>>,
}

#[derive(Clone)]
struct NewRepo {
    /// The organisation chosen; empty: the personal account.
    org: String,
    name: String,
    private: bool,
}

#[derive(Default)]
struct BranchList {
    /// (generation asked, result): a read started before an action finished is ignored.
    slot: Slot<(u64, Result<Vec<crate::git::Branch>, String>)>,
    last: Option<Result<Vec<crate::git::Branch>, String>>,
    asked: Option<Instant>,
    generation: u64,
}

impl Versions {
    /// The last known state of the folder's repository, fetched again when older than 15 s.
    fn state(&mut self, folder: &str, ctx: &egui::Context) -> Option<Result<GitState, String>> {
        let e = self
            .repos
            .entry(folder.to_string())
            .or_insert_with(|| Entry {
                state: Arc::default(),
                last: None,
                fetched: Instant::now() - std::time::Duration::from_secs(60),
                generation: 0,
                stale: false,
                checked: false,
                runs: Arc::default(),
                runs_last: vec![],
                runs_at: None,
                hot: None,
            });
        if let Some((g, r)) = e.state.lock_or_recover().take()
            && g == e.generation
        {
            e.last = Some(r);
            e.stale = false;
        }
        if e.fetched.elapsed().as_secs() >= 15 {
            e.fetched = Instant::now();
            let (slot, f, c, g) = (
                e.state.clone(),
                folder.to_string(),
                ctx.clone(),
                e.generation,
            );
            std::thread::spawn(move || {
                let r = crate::git::state(&f);
                *slot.lock_or_recover() = Some((g, r));
                c.request_repaint();
            });
        }
        e.last.clone()
    }

    /// The branches of the repository at `folder`, as last read (read again every 15 s):
    /// the one checked out, the local ones, those only on the remote. None until read, or
    /// when the folder isn't a repository.
    pub(super) fn branch_names(
        &mut self,
        folder: &str,
        ctx: &egui::Context,
    ) -> Option<(String, Vec<String>, Vec<String>)> {
        match self.state(folder, ctx)? {
            Ok(s) => Some((s.branch, s.branches, s.remote_branches)),
            Err(_) => None,
        }
    }

    /// Whether `folder` is in a Git repository, as last read (read again every 15 s, in the
    /// background): None until known.
    pub(super) fn is_repo(&mut self, folder: &str, ctx: &egui::Context) -> Option<bool> {
        if folder.trim().is_empty() {
            return Some(false);
        }
        self.state(folder, ctx).map(|r| r.is_ok())
    }

    /// Another GitHub account was chosen for the project at `folder`.
    pub(super) fn account_changed(&mut self, folder: &str) {
        self.gh_of.clear();
        // An organisation picked for a repository to create was the other account's.
        self.new_repo.clear();
        self.refresh(folder);
    }

    /// Read the repository again now; until then the card waits (buttons greyed).
    fn refresh(&mut self, folder: &str) {
        if let Some(e) = self.repos.get_mut(folder) {
            e.fetched = Instant::now() - std::time::Duration::from_secs(60);
            e.generation += 1;
            e.stale = e.last.is_some();
            e.runs_at = None;
            e.hot = Some(Instant::now());
        }
        for b in self.branch_lists.values_mut() {
            b.asked = None;
            b.generation += 1;
        }
    }

    /// The branches of the repository at `root`, read again when older than 30 s.
    fn branch_list(
        &mut self,
        root: &str,
        ctx: &egui::Context,
    ) -> Option<Result<Vec<crate::git::Branch>, String>> {
        let e = self.branch_lists.entry(root.to_string()).or_default();
        if let Some((g, r)) = e.slot.lock_or_recover().take()
            && g == e.generation
        {
            e.last = Some(r);
        }
        if e.asked.is_none_or(|t| t.elapsed().as_secs() >= 30) {
            e.asked = Some(Instant::now());
            let (slot, r, c, g) = (e.slot.clone(), root.to_string(), ctx.clone(), e.generation);
            std::thread::spawn(move || {
                let list = crate::git::branches(&r);
                *slot.lock_or_recover() = Some((g, list));
                c.request_repaint();
            });
        }
        e.last.clone()
    }

    /// The folder's last version (its latest tag), once its repository is read; None for a
    /// folder that isn't a repository or has no version yet.
    pub(super) fn last_version(&mut self, folder: &str, ctx: &egui::Context) -> Option<String> {
        let folder = folder.trim();
        if folder.is_empty() {
            return None;
        }
        self.state(folder, ctx)?.ok()?.last_tag
    }

    /// How many files of the folder's repository are changed and not saved (0 until it is
    /// read, or for a folder that isn't one).
    pub(super) fn changed_count(&mut self, folder: &str, ctx: &egui::Context) -> usize {
        let folder = folder.trim();
        if folder.is_empty() {
            return 0;
        }
        match self.state(folder, ctx) {
            Some(Ok(s)) => s.changes.len(),
            _ => 0,
        }
    }

    /// The folder's `n` last commits, newest first; none until its repository is read, or for
    /// a folder that isn't one.
    pub(super) fn last_commits(
        &mut self,
        folder: &str,
        n: usize,
        ctx: &egui::Context,
    ) -> Vec<crate::git::Commit> {
        let folder = folder.trim();
        if folder.is_empty() {
            return vec![];
        }
        let Some(Ok(mut s)) = self.state(folder, ctx) else {
            return vec![];
        };
        s.commits.truncate(n);
        s.commits
    }

    fn stale(&self, folder: &str) -> bool {
        self.repos.get(folder).is_some_and(|e| e.stale)
    }

    /// The GitHub Actions runs of the repository, asked again every 20 s while one runs,
    /// every 3 min otherwise.
    fn runs(&mut self, folder: &str, root: &str, ctx: &egui::Context) -> Vec<crate::git::Run> {
        let Some(e) = self.repos.get_mut(folder) else {
            return vec![];
        };
        if let Some(r) = e.runs.lock_or_recover().take() {
            e.runs_last = r;
        }
        let every = if e.runs_last.iter().any(|r| r.running())
            || e.hot.is_some_and(|h| h.elapsed().as_secs() < 120)
        {
            15
        } else {
            180
        };
        if e.runs_at.is_none_or(|t| t.elapsed().as_secs() >= every) {
            e.runs_at = Some(Instant::now());
            let (slot, r, c) = (e.runs.clone(), root.to_string(), ctx.clone());
            let dir = crate::project::normalize_folder(folder);
            std::thread::spawn(move || {
                let who = crate::git::account::of_folder(&dir);
                if let Ok(list) = who.and_then(|w| crate::git::runs(&w, &r)) {
                    *slot.lock_or_recover() = Some(list);
                    c.request_repaint();
                }
            });
        }
        if e.runs_last.iter().any(|r| r.running()) {
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }
        e.runs_last.clone()
    }

    /// Run `work` in the background for this project; an error becomes `Outcome::Failed`.
    fn start(
        &mut self,
        page_id: &str,
        folder: &str,
        what: &'static str,
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<Outcome, String> + Send + 'static,
    ) {
        let out: Slot<Outcome> = Arc::default();
        let (o, c) = (out.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = work().unwrap_or_else(Outcome::Failed);
            *o.lock_or_recover() = Some(r);
            c.request_repaint();
        });
        self.jobs.insert(
            page_id.to_string(),
            Job {
                folder: folder.to_string(),
                what,
                out,
            },
        );
    }

    /// Collect finished jobs (call once per frame).
    pub fn tick(&mut self, ctx: &egui::Context) {
        let done: Vec<String> = self
            .jobs
            .iter()
            .filter(|(_, j)| j.out.lock_or_recover().is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for id in done {
            let job = self.jobs.remove(&id).unwrap();
            let out = job.out.lock_or_recover().take().unwrap();
            match out {
                Outcome::Done(m) => {
                    self.status = Some(super::notices::Notice::Info(m));
                    self.drafts.remove(&id);
                }
                Outcome::Quiet => {}
                Outcome::Failed(e) => {
                    self.status = Some(super::notices::Notice::Error(format!("{} : {e}", job.what)))
                }
                Outcome::Message(m, tool) => {
                    if let Some(Draft::Commit { msg, by }) = self.drafts.get_mut(&id) {
                        *msg = m;
                        *by = Some(tool);
                    }
                }
                Outcome::Release(v, n, tool) => {
                    if let Some(Draft::Release { version, notes, by }) = self.drafts.get_mut(&id) {
                        *version = v;
                        *notes = n;
                        *by = Some(tool);
                    }
                }
            }
            self.refresh(&job.folder);
        }
        if !self.jobs.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
}

impl Versions {
    fn gh(&mut self, project: &str, ctx: &egui::Context) -> Option<(bool, bool)> {
        if self.gh_of != project {
            self.gh_of = project.to_string();
            // A new slot: what is still being read is about the other project.
            self.gh = Slot::default();
            self.gh_last = None;
            self.gh_checked = None;
            self.owners = Default::default();
        }
        if let Some((gh, owners)) = self.gh.lock_or_recover().take() {
            self.gh_last = Some(gh);
            // Not read this time: those known stay.
            if let Some(o) = owners {
                self.owners = o;
            }
        }
        if self.gh_checked.is_none_or(|t| t.elapsed().as_secs() >= 30) {
            self.gh_checked = Some(Instant::now());
            let (slot, c) = (self.gh.clone(), ctx.clone());
            let who = who_of(project, "");
            std::thread::spawn(move || {
                let who = who();
                let gh = who.as_ref().map_or((true, false), crate::git::gh_info);
                let owners = who.ok().filter(|_| gh.1);
                let owners = owners.and_then(|w| crate::git::owners(&w).ok());
                *slot.lock_or_recover() = Some((gh, owners));
                c.request_repaint();
            });
        }
        self.gh_last
    }
}

/// "Mettre le projet sur GitHub": name, private or public, one button; or what to do first
/// (install gh, sign in), each in the built-in terminal.
fn github_panel(ui: &mut egui::Ui, v: &mut Versions, c: &Card) {
    let &Card {
        page_id,
        folder,
        title,
        t,
        ..
    } = c;
    let (idle, ctx) = (c.idle(), ui.ctx().clone());
    let gh = v.gh(page_id, &ctx);
    egui::Frame::new()
        .fill(BLUE.gamma_multiply(0.06))
        .stroke(egui::Stroke::new(1.0, BLUE.gamma_multiply(0.25)))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(crate::tr!("Mettre le projet sur GitHub", "Put the project on GitHub")).font(semibold(13.5)).color(t.text));
            ui.add_space(2.0);
            match gh {
                None => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0));
                        ui.label(small(crate::tr!("Recherche de l'outil GitHub (gh)…", "Looking for GitHub's tool (gh)…"), t.tertiary));
                    });
                }
                Some((false, _)) => {
                    ui.label(small(crate::tr!("Il faut d'abord l'outil officiel de GitHub, « gh » : il se connecte avec votre compte, sans jeton à gérer.", "GitHub's official tool, « gh », is needed first: it signs in with your account, no token to handle."), t.secondary));
                    ui.add_space(4.0);
                    let mac_brew = cfg!(target_os = "macos") && crate::sync::which("brew", &crate::sync::shell_path()).is_some();
                    if mac_brew {
                        if super::projects::action_link(ui, crate::tr!("Installer gh et se connecter", "Install gh and sign in")).on_hover_text(crate::tr!("brew install gh, puis gh auth login, dans le terminal intégré", "brew install gh, then gh auth login, in the built-in terminal")).clicked() {
                            super::term_ui::request(ui.ctx(), "GitHub", folder, Some("brew install gh && gh auth login".into()));
                            v.gh_checked = None;
                        }
                    } else if super::projects::action_link(ui, crate::tr!("Télécharger gh", "Download gh")).clicked() {
                        open_url("https://cli.github.com");
                    }
                }
                Some((true, false)) => {
                    ui.label(small(crate::tr!("« gh » est installé ; connectez-vous une fois à votre compte GitHub.", "« gh » is installed; sign in once to your GitHub account."), t.secondary));
                    ui.add_space(4.0);
                    if super::projects::action_link(ui, crate::tr!("Se connecter à GitHub", "Sign in to GitHub")).on_hover_text(crate::tr!("gh auth login dans le terminal intégré", "gh auth login in the built-in terminal")).clicked() {
                        super::term_ui::request(ui.ctx(), "GitHub", folder, Some("gh auth login".into()));
                        v.gh_checked = None;
                    }
                }
                Some((true, true)) => {
                    let default = {
                        let base = std::path::Path::new(folder.trim_end_matches('/')).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        crate::git::repo_name(if base.is_empty() { title } else { &base })
                    };
                    let new = v.new_repo.entry(page_id.to_string()).or_insert(NewRepo { org: String::new(), name: default, private: true });
                    owner_choice(ui, &v.owners, &mut new.org, t);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(small(crate::tr!("Nom", "Name"), t.secondary));
                        ui.add(egui::TextEdit::singleline(&mut new.name).desired_width(180.0).font(faces::Faces::OURS.code(12.5)));
                        ui.radio_value(&mut new.private, true, small(crate::tr!("Privé", "Private"), t.text));
                        ui.radio_value(&mut new.private, false, small(crate::tr!("Public", "Public"), t.text));
                    });
                    let NewRepo { org, name, private } = new.clone();
                    let name = name.trim().to_string();
                    let valid = crate::git::valid_repo_name(&name);
                    let owner = if org.is_empty() { v.owners.login.clone() } else { org.clone() };
                    if valid && has_choice(&v.owners, &org) {
                        ui.add_space(4.0);
                        ui.label(small(crate::trf!("Dépôt à créer : {owner}/{name}", "Repository to create: {owner}/{name}"), t.text));
                    }
                    ui.add_space(4.0);
                    let r = ui.add_enabled(idle && valid, egui::Button::new(RichText::new(crate::tr!("Créer sur GitHub", "Create on GitHub")).size(13.0)));
                    let tip = if org.is_empty() {
                        crate::tr!("Crée le dépôt sur votre compte, le relie à ce dossier et y envoie tout (gh repo create)", "Creates the repository on your account, links it to this folder and pushes everything (gh repo create)").to_string()
                    } else {
                        crate::trf!("Crée le dépôt dans l'organisation « {org} », le relie à ce dossier et y envoie tout (gh repo create)", "Creates the repository in the « {org} » organisation, links it to this folder and pushes everything (gh repo create)")
                    };
                    if r.on_hover_text(tip).clicked() {
                        let (f, who) = (folder.to_string(), c.who());
                        v.start(page_id, folder, crate::tr!("Création sur GitHub", "Creating on GitHub"), &ctx, move || {
                            crate::git::create_github(&who()?, &f, &owner, &name, private).map(Outcome::Done)
                        });
                    }
                }
            }
        });
}

/// Whether the panel offers an owner: not with a personal account alone. An organisation
/// already chosen stays, even when GitHub no longer lists it: the repository must never go
/// to another owner than the one shown.
fn has_choice(owners: &crate::git::Owners, org: &str) -> bool {
    !owners.orgs.is_empty() || !org.is_empty()
}

/// Whose repository it will be: the personal account (`org` empty) or an organisation.
fn owner_choice(ui: &mut egui::Ui, owners: &crate::git::Owners, org: &mut String, t: &Tone) {
    if has_choice(owners, org) {
        let login = &owners.login;
        let mine = crate::trf!("{login} (compte personnel)", "{login} (personal account)");
        let shown = if org.is_empty() { mine.clone() } else { org.clone() };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(small(crate::tr!("Propriétaire", "Owner"), t.secondary));
            let r = egui::ComboBox::from_id_salt("github-owner")
                .selected_text(small(&shown, t.text))
                .show_ui(ui, |ui| {
                    ui.selectable_value(org, String::new(), &mine);
                    for o in &owners.orgs {
                        ui.selectable_value(org, o.clone(), o);
                    }
                });
            let says = crate::trf!("Propriétaire : {shown}", "Owner: {shown}");
            r.response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &says));
        });
        ui.add_space(4.0);
    }
    let why = match owners.missing {
        None => return,
        Some(crate::git::Missing::Sso) => crate::tr!(
            "Une organisation manque peut-être ici : elle demande une connexion SSO. Lancez « gh auth refresh » dans un terminal et autorisez-la sur GitHub.",
            "An organisation may be missing here: it asks for a single sign-on (SSO). Run « gh auth refresh » in a terminal and authorize it on GitHub."
        ),
        Some(crate::git::Missing::Unread) => crate::tr!(
            "Vos organisations GitHub n'ont pas pu être lues.",
            "Your GitHub organisations couldn't be read."
        ),
    };
    ui.label(small(why, t.tertiary));
    ui.add_space(4.0);
}

/// GitHub pages: their addresses come from GitHub's answers and the repository's remote,
/// so they go through the https-only opener.
fn open_url(url: &str) {
    if let Err(e) = crate::opener::open_url(url) {
        eprintln!("orchestra: {e}");
    }
}

fn small(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text).size(12.5).color(color)
}

/// A sub-heading inside the card ("Derniers commits"): sentence case, like the card titles.
fn sub_heading(ui: &mut egui::Ui, text: &str, t: &Tone) {
    ui.label(RichText::new(text).font(semibold(11.0)).color(t.tertiary));
    ui.add_space(4.0);
}

/// The GitHub account `project` works with, in `folder`: read when the job runs, not on the
/// UI thread.
fn who_of(
    project: &str,
    folder: &str,
) -> impl FnOnce() -> Result<crate::git::Who, String> + Send + 'static {
    let (p, f) = (project.to_string(), folder.to_string());
    move || {
        let dir = if f.is_empty() {
            std::env::temp_dir()
        } else {
            crate::project::normalize_folder(&f)
        };
        crate::git::account::of_project(&p, &dir)
    }
}

/// What the parts of the card share while it is drawn.
struct Card<'a> {
    page_id: &'a str,
    folder: &'a str,
    title: &'a str,
    prefer: Option<crate::sessions::Tool>,
    /// The action running on this project: the buttons wait for it.
    busy: Option<&'static str>,
    t: &'a Tone,
}

impl Card<'_> {
    fn idle(&self) -> bool {
        self.busy.is_none()
    }

    fn who(&self) -> impl FnOnce() -> Result<crate::git::Who, String> + Send + 'static {
        who_of(self.page_id, self.folder)
    }
}

/// From this width the versions put their two cards side by side.
const SPLIT_W: f32 = 640.0;
/// Between those two cards.
const SPLIT_GAP: f32 = 16.0;

/// The versions of the « Code » tab (drawn in `as_kit_cards`): once the repository is read and has commits,
/// the changes, the branch and the commit message in a card on the left, the history in a
/// card on the right; a single card otherwise, or on a narrow page. `prefer`: the agent that
/// worked on the project last.
#[allow(clippy::too_many_arguments)]
pub(super) fn versions_tab(
    ui: &mut egui::Ui,
    v: &mut Versions,
    page_id: &str,
    folder: &str,
    title: &str,
    prefer: Option<crate::sessions::Tool>,
    t: &Tone,
) {
    let ctx = ui.ctx().clone();
    let st = if folder.is_empty() {
        None
    } else {
        v.state(folder, &ctx)
    };
    let stale = !folder.is_empty() && v.stale(folder);
    let busy = v.jobs.get(page_id).map(|j| j.what).or(if stale {
        Some(crate::tr!("Mise à jour de l'état", "Updating the state"))
    } else {
        None
    });
    let head = match &st {
        Some(Ok(s)) => format!(
            "{}{}",
            s.branch,
            s.last_tag
                .as_ref()
                .map(|t| format!(" · {t}"))
                .unwrap_or_default()
        ),
        _ => String::new(),
    };
    let c = Card {
        page_id,
        folder,
        title,
        prefer,
        busy,
        t,
    };
    if ui.available_width() >= SPLIT_W
        && let Some(Ok(s)) = &st
        && !s.commits.is_empty()
    {
        split_cards(ui, v, &c, s, &head, &ctx);
        return;
    }
    super::projects::card(ui, t, 0.0, |ui| {
        super::projects::card_title(ui, "Versions", &head, t);
        let s = match st {
            _ if folder.is_empty() => {
                ui.label(small(
                    crate::tr!(
                        "Indiquez le dossier du projet pour suivre ses versions.",
                        "Set the project's folder to follow its versions."
                    ),
                    t.tertiary,
                ));
                return;
            }
            None => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0));
                    ui.label(small(
                        crate::tr!("Lecture du dépôt…", "Reading the repository…"),
                        t.tertiary,
                    ));
                });
                return;
            }
            Some(Err(e)) => {
                no_repository(ui, v, &c, &e);
                return;
            }
            Some(Ok(s)) => s,
        };
        check_once(v, &c, &s, &ctx);
        let runs = if s.gh
            && s.github.is_some()
            && std::path::Path::new(&s.root)
                .join(".github/workflows")
                .is_dir()
        {
            crate::git::runs_to_show(&v.runs(folder, &s.root, &ctx), &s)
        } else {
            vec![]
        };
        main_part(ui, v, &c, &s, &runs);
        if !s.commits.is_empty() {
            super::projects::card_rule(ui, t);
            sub_heading(ui, crate::tr!("Derniers commits", "Latest commits"), t);
            commit_list(ui, &s, t);
        }
        let count = s.branches.len() + s.remote_branches.len();
        if count > 1 {
            super::projects::card_rule(ui, t);
            branches_part(ui, v, &c, &s, count);
        }
    });
}

/// The versions' two cards side by side, ending on the same line: « Modifications »
/// (where the repository stands, the branch, the actions or the message being written, the
/// branches) on the left, « Historique » (the last commits) on the right.
fn split_cards(
    ui: &mut egui::Ui,
    v: &mut Versions,
    c: &Card,
    s: &GitState,
    head: &str,
    ctx: &egui::Context,
) {
    let t = c.t;
    check_once(v, c, s, ctx);
    let runs = if s.gh
        && s.github.is_some()
        && std::path::Path::new(&s.root)
            .join(".github/workflows")
            .is_dir()
    {
        crate::git::runs_to_show(&v.runs(c.folder, &s.root, ctx), s)
    } else {
        vec![]
    };
    // Both end on the tallest one's line (heights of the frame before).
    let key = egui::Id::unique(("versions-split", c.page_id));
    let tallest: f32 = ctx.data(|d| d.get_temp(key)).unwrap_or(0.0);
    let w = ui.available_width();
    let left_w = ((w - SPLIT_GAP) * 0.58).floor();
    let right_w = w - SPLIT_GAP - left_w;
    let (a, b) = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = SPLIT_GAP;
            let a_prev: f32 = ctx.data(|d| d.get_temp(key.with("a"))).unwrap_or(0.0);
            let b_prev: f32 = ctx.data(|d| d.get_temp(key.with("b"))).unwrap_or(0.0);
            let a = ui
                .vertical(|ui| {
                    ui.set_width(left_w);
                    super::projects::card(ui, t, (tallest - a_prev).max(0.0), |ui| {
                        super::projects::card_title(
                            ui,
                            crate::tr!("Modifications", "Changes"),
                            head,
                            t,
                        );
                        main_part(ui, v, c, s, &runs);
                        let count = s.branches.len() + s.remote_branches.len();
                        if count > 1 {
                            super::projects::card_rule(ui, t);
                            branches_part(ui, v, c, s, count);
                        }
                    })
                })
                .inner;
            let b = ui
                .vertical(|ui| {
                    ui.set_width(right_w);
                    super::projects::card(ui, t, (tallest - b_prev).max(0.0), |ui| {
                        super::projects::card_title(
                            ui,
                            crate::tr!("Historique", "History"),
                            "",
                            t,
                        );
                        commit_list(ui, s, t);
                    })
                })
                .inner;
            (a, b)
        })
        .inner;
    let now = a.max(b);
    ctx.data_mut(|d| {
        d.insert_temp(key.with("a"), a);
        d.insert_temp(key.with("b"), b);
    });
    if (now - tallest).abs() > 0.5 {
        ctx.data_mut(|d| d.insert_temp(key, now));
        ctx.request_repaint();
    }
}

/// The folder isn't a repository: create one here or on GitHub. Or it can't be read: `e`
/// says why.
fn no_repository(ui: &mut egui::Ui, v: &mut Versions, c: &Card, e: &str) {
    let t = c.t;
    let untracked = e.contains("dépôt") || e.contains("repository");
    ui.label(small(
        crate::trf!(
            "Ce dossier n'est {}.",
            "This folder is {}.",
            if untracked {
                crate::tr!("pas encore suivi par git", "not tracked by git yet")
            } else {
                crate::tr!("pas lisible", "not readable")
            }
        ),
        t.secondary,
    ));
    if !untracked {
        ui.label(small(e, t.tertiary));
        return;
    }
    ui.add_space(6.0);
    let label = crate::tr!("Créer le dépôt git", "Create the git repository");
    let r = ui.add_enabled(c.idle(), action_button(label));
    let tip = crate::tr!(
        "git init, puis un premier enregistrement de tous les fichiers",
        "git init, then a first commit of all the files"
    );
    if r.on_hover_text(tip).clicked() {
        let (f, who) = (c.folder.to_string(), c.who());
        v.start(
            c.page_id,
            c.folder,
            crate::tr!("Création du dépôt", "Creating the repository"),
            ui.ctx(),
            move || crate::git::init(&who()?, &f).map(Outcome::Done),
        );
    }
    ui.add_space(8.0);
    github_panel(ui, v, c);
}

/// Ask the remote once per session, quietly, so "à récupérer" is right from the start.
fn check_once(v: &mut Versions, c: &Card, s: &GitState, ctx: &egui::Context) {
    if s.remote.is_none() || !c.idle() {
        return;
    }
    let Some(e) = v.repos.get_mut(c.folder).filter(|e| !e.checked) else {
        return;
    };
    e.checked = true;
    let (root, who) = (s.root.clone(), c.who());
    v.start(
        c.page_id,
        c.folder,
        crate::tr!("Vérification auprès de GitHub", "Checking with GitHub"),
        ctx,
        move || crate::git::check(&who()?, &root).map(|_| Outcome::Quiet),
    );
}

/// Where the repository stands, then what can be done: the buttons, or the form of the
/// commit or version being prepared.
fn main_part(
    ui: &mut egui::Ui,
    v: &mut Versions,
    c: &Card,
    s: &GitState,
    runs: &[crate::git::Run],
) {
    state_row(ui, v, c, s);
    if !runs.is_empty() {
        ui.add_space(4.0);
        run_pills(ui, runs, c.t);
    }
    ui.add_space(6.0);
    // The branch: click to work on another one, or start a new one.
    ui.horizontal(|ui| {
        // Same gap after the label as the « Actions » row: the pills line up.
        ui.spacing_mut().item_spacing.x = 6.0;
        row_label(ui, crate::tr!("Branche", "Branch"), c.t);
        let btn = ui
            .add_enabled_ui(c.idle(), |ui| branch_pill(ui, &s.branch, c.t))
            .inner;
        branch_menu(&btn, v, c.page_id, c.folder, s, c.idle());
        test_button(ui, v, c, s);
    });
    ui.add_space(8.0);
    if let Some(what) = c.busy {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(12.0));
            ui.label(small(format!("{what}…"), c.t.secondary));
        });
        ui.add_space(6.0);
    }
    match v.drafts.get(c.page_id).cloned() {
        None => actions_part(ui, v, c, s),
        Some(Draft::Commit { msg, by }) => commit_form(ui, v, c, s, msg, by),
        Some(Draft::Release { version, notes, by }) => {
            release_form(ui, v, c, s, version, notes, by)
        }
    }
}

/// What isn't saved, what isn't on GitHub, what is new since the last version.
fn state_row(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState) {
    let t = c.t;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        // Each piece stays whole and goes to the next line when it doesn't fit.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        let n = s.changes.len();
        if n == 0 {
            let text = crate::tr!("Tout est enregistré", "Everything is saved");
            ui.label(small(text, GREEN));
        } else {
            let files: Vec<&str> = s
                .changes
                .iter()
                .take(12)
                .map(|l| l.get(3..).unwrap_or(l))
                .collect();
            let more = if n > 12 {
                crate::trf!("\n… et {} autres", "\n… and {} more", n - 12)
            } else {
                String::new()
            };
            let text = crate::trf!(
                "{} modification{p} non enregistrée{p}",
                "{} unsaved change{p}",
                n,
                p = crate::i18n::plural(n)
            );
            ui.label(small(text, ORANGE))
                .on_hover_text(files.join("\n") + &more);
        }
        if s.ahead > 0 && s.behind > 0 {
            let text = crate::trf!(
                "Divergé : ↑ {} ici, ↓ {} sur GitHub",
                "Diverged: ↑ {} here, ↓ {} on GitHub",
                s.ahead,
                s.behind
            );
            let tip = crate::tr!(
                "Des commits des deux côtés. « Récupérer » replace les vôtres après ceux de GitHub, puis vous pourrez envoyer.",
                "Commits on both sides. « Pull » puts yours after GitHub's, then you can push."
            );
            ui.label(small(text, ORANGE)).on_hover_text(tip);
        } else if s.ahead > 0 {
            let text = crate::trf!("↑ {} à envoyer", "↑ {} to push", s.ahead);
            ui.label(small(text, BLUE));
        } else if s.behind > 0 {
            let text = crate::trf!("↓ {} à récupérer", "↓ {} to pull", s.behind);
            ui.label(small(text, BLUE));
        } else if s.upstream.is_some() && n == 0 {
            let text = crate::tr!("= identique à GitHub", "= same as GitHub");
            ui.label(small(text, t.tertiary));
        }
        if s.since_tag > 0
            && let Some(tag) = &s.last_tag
        {
            let text = crate::trf!(
                "{} commit{p} depuis {}",
                "{} commit{p} since {}",
                s.since_tag,
                tag,
                p = crate::i18n::plural(s.since_tag as usize)
            );
            ui.label(small(text, t.tertiary));
        }
        if s.remote.is_some() {
            let tip = crate::tr!(
                "Demande à GitHub ce qui a changé (git fetch) et compare avec vos fichiers",
                "Asks GitHub what changed (git fetch) and compares with your files"
            );
            let r = check_link(ui, c.idle()).on_hover_text(tip);
            if r.clicked() && c.idle() {
                let (root, who) = (s.root.clone(), c.who());
                v.start(
                    c.page_id,
                    c.folder,
                    crate::tr!("Vérification auprès de GitHub", "Checking with GitHub"),
                    ui.ctx(),
                    move || crate::git::check(&who()?, &root).map(Outcome::Done),
                );
            }
        }
        if !s.account.is_empty() {
            let text = crate::trf!("Compte GitHub : {}", "GitHub account: {}", s.account);
            ui.label(small(text, t.tertiary)).on_hover_text(crate::tr!(
                "Celui de ce projet, choisi dans ses réglages : il envoie, récupère, publie et signe les commits",
                "This project's own, chosen in its settings: it pushes, pulls, publishes and signs the commits"
            ));
        }
        // Grey: « Vérifier » is the row's one blue action.
        let open = crate::tr!("Ouvrir sur GitHub", "Open on GitHub");
        if let Some(g) = &s.github
            && super::projects::quiet_link_flush(ui, open, t).clicked()
        {
            open_url(g);
        }
    });
}

/// « TEST »: start the project as it is on this branch, in the built-in terminal.
fn test_button(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState) {
    let root = std::path::Path::new(&s.root);
    let cmd = test_command(root);
    let ready = c.idle() && cmd.is_some();
    let label = RichText::new(crate::tr!("▶ TEST", "▶ TEST"))
        .size(12.5)
        .color(if ready { GREEN } else { c.t.tertiary });
    let r = ui.add_enabled(ready, egui::Button::new(label));
    // Orchestra's own code works on a copy of the data, never on the real pages.
    let own = cmd.is_some() && crate::test_copy::is_orchestra(root);
    let tip = match &cmd {
        Some(cmd) => {
            let mut tip = crate::trf!(
                "Lance le projet tel qu'il est sur la branche {} (choisie à gauche), dans le terminal intégré : {cmd}",
                "Starts the project as it is on the branch {} (picked on the left), in the built-in terminal: {cmd}",
                s.branch
            );
            if own {
                tip.push_str(&crate::trf!(
                    "\n\nCette version de test travaille sur une copie de « Mon espace », refaite à chaque lancement dans {} : vos vraies pages ne changent pas, et aucune IA n'y est branchée.",
                    "\n\nThis test version works on a copy of « Mon espace », made afresh at each launch in {}: your real pages don't change, and no AI is plugged into it.",
                    crate::test_copy::copy_dir_for(&crate::store::data_dir()).display()
                ));
            }
            tip
        }
        None => String::new(),
    };
    let why = if !c.idle() {
        crate::tr!("Une action est en cours", "An action is running")
    } else {
        crate::tr!(
            "Rien n'indique comment lancer ce projet (Cargo.toml, script dev ou start de package.json, cible run d'un Makefile, main.py…)",
            "Nothing tells how to start this project (Cargo.toml, package.json's dev or start script, a Makefile's run target, main.py…)"
        )
    };
    if !r.on_hover_text(tip).on_disabled_hover_text(why).clicked() || cmd.is_none() {
        return;
    }
    let title = crate::trf!("Test · {}", "Test · {}", s.branch);
    if !own {
        super::term_ui::request(ui.ctx(), &title, &s.root, cmd);
        return;
    }
    let data = crate::store::data_dir();
    let copy = crate::test_copy::copy_dir_for(&data);
    match crate::test_copy::prepare(&data, &copy, &s.branch) {
        Ok(dir) => super::term_ui::request_with_env(
            ui.ctx(),
            &title,
            &s.root,
            cmd,
            vec![("ORCHESTRA_DIR".into(), dir.to_string_lossy().into_owned())],
        ),
        Err(e) => {
            v.status = Some(super::notices::Notice::Error(crate::trf!(
                "La version de test n'est pas lancée : la copie des données a échoué ({e}).",
                "The test version wasn't started: copying the data failed ({e})."
            )))
        }
    }
}

/// A button of the card's rows.
fn action_button(label: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label).size(13.0))
}

/// The buttons, then what is missing to publish on GitHub.
fn actions_part(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        commit_button(ui, v, c, s);
        if s.behind > 0 {
            pull_button(ui, v, c, s);
        }
        push_button(ui, v, c, s);
        // Already on the main branch: nothing to merge, no button.
        let base = crate::git::main_branch(s);
        if s.branch != base {
            merge_button(ui, v, c, s, base);
        }
        release_button(ui, v, c, s);
    });
    if s.remote.is_none() {
        ui.add_space(8.0);
        github_panel(ui, v, c);
    } else if !s.gh && s.github.is_some() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(small(
                crate::tr!("Pour les pages de version :", "For the release pages:"),
                c.t.tertiary,
            ));
            let sign_in = crate::tr!("se connecter avec gh", "sign in with gh");
            if super::projects::action_link(ui, sign_in).clicked() {
                let cmd = Some("gh auth login".into());
                super::term_ui::request(ui.ctx(), "GitHub", c.folder, cmd);
            }
        });
    }
}

fn commit_button(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState) {
    let r = ui.add_enabled(
        c.idle() && !s.changes.is_empty(),
        action_button(crate::tr!("Enregistrer", "Save")),
    );
    let tip = crate::tr!(
        "Un commit de toutes les modifications ; l'IA propose le message",
        "A commit of all the changes; the AI proposes the message"
    );
    let why = if c.idle() {
        crate::tr!("Rien à enregistrer", "Nothing to save")
    } else {
        crate::tr!("Une action est en cours", "An action is running")
    };
    if r.on_hover_text(tip).on_disabled_hover_text(why).clicked() {
        let draft = Draft::Commit {
            msg: String::new(),
            by: None,
        };
        v.drafts.insert(c.page_id.to_string(), draft);
        suggest_commit(v, c.page_id, s, c.prefer, ui.ctx());
    }
}

fn pull_button(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState) {
    let (diverged, who) = (s.ahead > 0, c.who());
    let label = RichText::new(crate::trf!("↓ Récupérer ({})", "↓ Pull ({})", s.behind))
        .size(13.0)
        .color(if c.idle() { BLUE } else { c.t.tertiary });
    let r = ui.add_enabled(c.idle(), egui::Button::new(label));
    let tip = if diverged {
        crate::tr!(
            "git pull --rebase : vos commits sont replacés après ceux de GitHub (annulé s'il y a un conflit)",
            "git pull --rebase: your commits go after GitHub's (undone on a conflict)"
        )
    } else {
        crate::tr!(
            "git pull : récupère les nouveautés de GitHub (vos modifications non enregistrées sont gardées)",
            "git pull: brings GitHub's new commits (your unsaved changes are kept)"
        )
    };
    if r.on_hover_text(tip).clicked() {
        let root = s.root.clone();
        v.start(
            c.page_id,
            c.folder,
            crate::tr!("Récupération", "Pulling"),
            ui.ctx(),
            move || crate::git::pull(&who()?, &root, diverged).map(Outcome::Done),
        );
    }
}

fn push_button(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState) {
    let can_push = c.idle()
        && s.remote.is_some()
        && s.behind == 0
        && (s.ahead > 0 || s.upstream.is_none())
        && !s.commits.is_empty();
    let r = ui.add_enabled(can_push, action_button(crate::tr!("Envoyer", "Push")));
    let tip = crate::tr!(
        "git push vers le dépôt distant",
        "git push to the remote repository"
    );
    let why = if !c.idle() {
        crate::tr!("Une action est en cours", "An action is running")
    } else if s.remote.is_none() {
        crate::tr!("Pas encore de dépôt distant", "No remote repository yet")
    } else if s.behind > 0 {
        crate::tr!(
            "Récupérez d'abord les nouveautés de GitHub",
            "Pull GitHub's new commits first"
        )
    } else {
        crate::tr!("Rien à envoyer", "Nothing to push")
    };
    if r.on_hover_text(tip).on_disabled_hover_text(why).clicked() {
        let (root, up, who) = (s.root.clone(), s.upstream.is_some(), c.who());
        v.start(
            c.page_id,
            c.folder,
            crate::tr!("Envoi", "Pushing"),
            ui.ctx(),
            move || crate::git::push(&who()?, &root, up).map(Outcome::Done),
        );
    }
}

/// Ask on GitHub to merge the branch into `base`, the main one.
fn merge_button(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState, base: &'static str) {
    let r = ui.add_enabled(
        c.idle() && s.remote.is_some() && s.changes.is_empty() && s.behind == 0,
        action_button(crate::trf!(
            "Demander la fusion dans {base}",
            "Request a merge into {base}"
        )),
    );
    let why = if !c.idle() {
        crate::tr!("Une action est en cours", "An action is running")
    } else if s.remote.is_none() {
        crate::tr!("Pas encore de dépôt distant", "No remote repository yet")
    } else if !s.changes.is_empty() {
        crate::tr!(
            "Enregistrez d'abord les modifications",
            "Save the changes first"
        )
    } else {
        crate::tr!(
            "Récupérez d'abord les nouveautés de GitHub",
            "Pull GitHub's new commits first"
        )
    };
    let tip = if s.gh {
        crate::trf!(
            "Envoie la branche, puis ouvre une demande de fusion (pull request) dans {base} sur GitHub",
            "Pushes the branch, then opens a pull request into {base} on GitHub"
        )
    } else {
        crate::trf!(
            "Envoie la branche, puis ouvre la page GitHub pour demander sa fusion dans {base}",
            "Pushes the branch, then opens GitHub's page to request its merge into {base}"
        )
    };
    if r.on_hover_text(tip).on_disabled_hover_text(why).clicked() {
        let (s, up, who) = (s.clone(), s.upstream.is_some(), c.who());
        v.start(
            c.page_id,
            c.folder,
            crate::tr!("Demande de fusion", "Merge request"),
            ui.ctx(),
            move || {
                let github = s.github.as_deref();
                let who = who()?;
                let (m, url) =
                    crate::git::request_merge(&who, &s.root, &s.branch, base, up, s.gh, github)?;
                if let Some(u) = url {
                    open_url(&u);
                }
                Ok(Outcome::Done(m))
            },
        );
    }
}

fn release_button(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState) {
    let r = ui.add_enabled(
        c.idle() && !v.manager_only && s.changes.is_empty() && s.since_tag > 0,
        action_button(crate::tr!("Publier une version", "Publish a version")),
    );
    let tip = crate::tr!(
        "Un numéro de version et ses notes, proposés par l'IA ; puis l'étiquette et la page de version sur GitHub",
        "A version number and its notes, proposed by the AI; then the tag and the release page on GitHub"
    );
    let why = if v.manager_only {
        crate::tr!(
            "Seul un manager de l'espace publie une version",
            "Only a manager of the space publishes a version"
        )
    } else if !c.idle() {
        crate::tr!("Une action est en cours", "An action is running")
    } else if !s.changes.is_empty() {
        crate::tr!(
            "Enregistrez d'abord les modifications",
            "Save the changes first"
        )
    } else {
        crate::tr!(
            "Rien de nouveau depuis la dernière version",
            "Nothing new since the last version"
        )
    };
    if r.on_hover_text(tip).on_disabled_hover_text(why).clicked() {
        let [_, minor, _] = crate::git::next_versions(s.last_tag.as_deref());
        let draft = Draft::Release {
            version: minor,
            notes: String::new(),
            by: None,
        };
        v.drafts.insert(c.page_id.to_string(), draft);
        suggest_release(v, c.page_id, s, c.prefer, ui.ctx());
    }
}

/// The message of the commit being prepared.
fn commit_form(
    ui: &mut egui::Ui,
    v: &mut Versions,
    c: &Card,
    s: &GitState,
    mut msg: String,
    by: Option<crate::sessions::Tool>,
) {
    let &Card {
        page_id,
        folder,
        prefer,
        busy,
        t,
        ..
    } = c;
    let (idle, ctx) = (c.idle(), ui.ctx().clone());
    ui.label(small(
        crate::tr!("Message de l'enregistrement", "Commit message"),
        t.secondary,
    ));
    let hint = if busy.is_some() {
        crate::tr!(
            "L'IA lit les modifications…",
            "The AI is reading the changes…"
        )
    } else {
        crate::tr!("Ce qui change, en une ligne", "What changes, in one line")
    };
    ui.add_enabled(
        idle,
        egui::TextEdit::multiline(&mut msg)
            .hint_text(faces::hint(ui, hint))
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .font(faces::Faces::OURS.text(13.0)),
    );
    if let Some(line) = written_by(by, &msg, busy.is_some(), false) {
        ui.label(small(line, t.tertiary));
    }
    let mut close = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                idle && !msg.trim().is_empty(),
                egui::Button::new(RichText::new(crate::tr!("Enregistrer", "Save")).size(13.0)),
            )
            .clicked()
        {
            let (root, m, who) = (s.root.clone(), msg.clone(), who_of(page_id, folder));
            v.start(
                page_id,
                folder,
                crate::tr!("Enregistrement", "Saving"),
                &ctx,
                move || crate::git::commit(&who()?, &root, &m).map(Outcome::Done),
            );
        }
        // Grey, beside « Enregistrer », the form's action.
        if idle
            && super::projects::quiet_link(ui, crate::tr!("Reproposer", "Propose again"), t)
                .clicked()
        {
            suggest_commit(v, page_id, s, prefer, &ctx);
        }
        if ui
            .add_enabled(
                idle,
                egui::Button::new(small(crate::tr!("Annuler", "Cancel"), t.tertiary)).frame(false),
            )
            .clicked()
        {
            close = true;
        }
    });
    if close {
        v.drafts.remove(page_id);
    } else if v.drafts.contains_key(page_id) {
        v.drafts
            .insert(page_id.to_string(), Draft::Commit { msg, by });
    }
}

/// The number and the notes of the version being prepared.
fn release_form(
    ui: &mut egui::Ui,
    v: &mut Versions,
    c: &Card,
    s: &GitState,
    mut version: String,
    mut notes: String,
    by: Option<crate::sessions::Tool>,
) {
    let &Card {
        page_id,
        folder,
        prefer,
        busy,
        t,
        ..
    } = c;
    let (idle, ctx) = (c.idle(), ui.ctx().clone());
    let [patch, minor, major] = crate::git::next_versions(s.last_tag.as_deref());
    ui.horizontal_wrapped(|ui| {
        ui.label(small(crate::tr!("Version", "Version"), t.secondary));
        ui.add(
            egui::TextEdit::singleline(&mut version)
                .desired_width(90.0)
                .font(faces::Faces::OURS.code(13.0)),
        );
        for (label, val) in [
            ("correctif", &patch),
            (crate::tr!("nouveautés", "new features"), &minor),
            ("majeure", &major),
        ] {
            if ui
                .add(
                    egui::Button::new(small(
                        format!("{label} {val}"),
                        if version == *val { BLUE } else { t.tertiary },
                    ))
                    .frame(false),
                )
                .clicked()
            {
                version = val.clone();
            }
        }
    });
    ui.add_space(4.0);
    ui.label(small(
        crate::tr!("Notes de version", "Release notes"),
        t.secondary,
    ));
    let hint = if busy.is_some() {
        crate::tr!(
            "L'IA lit les commits depuis la dernière version…",
            "The AI is reading the commits since the last version…"
        )
    } else {
        crate::tr!(
            "Ce qui change pour les utilisateurs",
            "What changes for the users"
        )
    };
    ui.add_enabled(
        idle,
        egui::TextEdit::multiline(&mut notes)
            .hint_text(faces::hint(ui, hint))
            .desired_rows(6)
            .desired_width(f32::INFINITY)
            .font(faces::Faces::OURS.text(13.0)),
    );
    if let Some(line) = written_by(by, &notes, busy.is_some(), true) {
        ui.label(small(line, t.tertiary));
    }
    let builds = std::path::Path::new(&s.root)
        .join(".github/workflows")
        .is_dir();
    let what = match (s.gh, builds) {
        (true, true) => crate::tr!(
            "Publier : étiquette envoyée, page de version créée ; GitHub fabrique ensuite les apps (quelques minutes).",
            "Publish: tag pushed, release page created; GitHub then builds the apps (a few minutes)."
        ),
        (true, false) => crate::tr!(
            "Publier : étiquette envoyée et page de version créée sur GitHub.",
            "Publish: tag pushed and release page created on GitHub."
        ),
        (false, _) => crate::tr!(
            "Publier : étiquette envoyée (connectez « gh » pour créer aussi la page de version).",
            "Publish: tag pushed (sign in with « gh » to also create the release page)."
        ),
    };
    ui.label(small(what, t.tertiary));
    let mut close = false;
    ui.horizontal(|ui| {
        let ok = idle && crate::git::valid_version(version.trim()) && s.remote.is_some();
        let r = ui.add_enabled(
            ok,
            egui::Button::new(
                RichText::new(crate::trf!("Publier {}", "Publish {}", version.trim())).size(13.0),
            ),
        );
        if r.on_disabled_hover_text(if s.remote.is_none() {
            crate::tr!("Pas encore de dépôt distant", "No remote repository yet")
        } else {
            crate::tr!(
                "Numéro de version attendu, ex. v1.2.0",
                "Version number expected, e.g. v1.2.0"
            )
        })
        .clicked()
        {
            let (root, ver, n, gh) = (
                s.root.clone(),
                version.trim().to_string(),
                notes.clone(),
                s.gh,
            );
            let who = who_of(page_id, folder);
            v.start(
                page_id,
                folder,
                crate::tr!("Publication", "Publishing"),
                &ctx,
                move || crate::git::release(&who()?, &root, &ver, &n, gh).map(Outcome::Done),
            );
        }
        // Grey, beside « Publier », the form's action.
        if idle
            && super::projects::quiet_link(ui, crate::tr!("Reproposer", "Propose again"), t)
                .clicked()
        {
            suggest_release(v, page_id, s, prefer, &ctx);
        }
        if ui
            .add_enabled(
                idle,
                egui::Button::new(small(crate::tr!("Annuler", "Cancel"), t.tertiary)).frame(false),
            )
            .clicked()
        {
            close = true;
        }
    });
    if close {
        v.drafts.remove(page_id);
    } else if v.drafts.contains_key(page_id) {
        v.drafts
            .insert(page_id.to_string(), Draft::Release { version, notes, by });
    }
}

/// « Branches »: each branch here or on GitHub, whether all its work is in main, and the
/// ways to delete it (here, on GitHub) or to ask an AI when git can't tell. Always
/// shown under a plain title; read in the background each time the card is drawn.
fn branches_part(ui: &mut egui::Ui, v: &mut Versions, c: &Card, s: &GitState, count: usize) {
    use crate::git::Verdict;
    let &Card {
        page_id,
        folder,
        prefer,
        t,
        ..
    } = c;
    let (idle, ctx) = (c.idle(), ui.ctx().clone());
    let head = format!("{}  {}", crate::tr!("Branches", "Branches"), count);
    ui.add(egui::Label::new(
        RichText::new(head).font(semibold(11.0)).color(t.tertiary),
    ))
    .on_hover_text(crate::tr!(
        "Chaque branche, ici et sur GitHub : ce qui n'est pas dans main, et de quoi la supprimer",
        "Each branch, here and on GitHub: what isn't in main, and how to delete it"
    ));
    ui.add_space(4.0);
    let list = match v.branch_list(&s.root, &ctx) {
        None => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(small(
                    crate::tr!("Lecture des branches…", "Reading the branches…"),
                    t.tertiary,
                ));
            });
            return;
        }
        Some(Err(e)) => {
            ui.label(small(e, t.tertiary));
            return;
        }
        Some(Ok(l)) => l,
    };
    let base = crate::git::main_branch(s);
    let confirm_key = egui::Id::unique(("branch-confirm", page_id));
    let mut confirm: Option<(String, bool, bool)> = ui.ctx().data(|d| d.get_temp(confirm_key));
    let mut delete: Option<(crate::git::Branch, bool, bool)> = None;
    for (i, b) in list.iter().enumerate() {
        if i > 0 {
            ui.add_space(6.0);
        }
        // Name and where it is.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(&b.name)
                    .font(FontId::monospace(12.5))
                    .color(t.text),
            );
            let mut tags: Vec<&str> = vec![];
            if b.current {
                tags.push(crate::tr!("branche du dossier", "folder's branch"));
            }
            match (b.local, b.remote) {
                (true, true) => tags.push(crate::tr!("ici et sur GitHub", "here and on GitHub")),
                (true, false) => tags.push(crate::tr!("ici seulement", "here only")),
                (false, true) => tags.push(crate::tr!("sur GitHub seulement", "on GitHub only")),
                _ => {}
            }
            ui.label(small(tags.join(" · "), t.tertiary));
            if let Some(wt) = &b.worktree {
                ui.label(small(crate::tr!("copie de session", "session copy"), BLUE))
                    .on_hover_text(crate::trf!("Ouverte dans {wt}", "Checked out in {wt}"));
            }
            if b.last_at > 0 {
                ui.label(small(super::chrome::relative_time(b.last_at), t.tertiary))
                    .on_hover_text(&b.last_subject);
            }
        });
        if b.main {
            continue;
        }
        // Where it stands against main.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if b.missing == 0 {
                ui.label(small(crate::trf!("Tout est dans {base}", "All in {base}"), GREEN));
            } else {
                ui.label(small(
                    crate::trf!(
                        "{} commit{p} absent{p} de {base}",
                        "{} commit{p} not in {base}",
                        b.missing,
                        p = crate::i18n::plural(b.missing as usize)
                    ),
                    ORANGE,
                ))
                .on_hover_text(crate::tr!(
                    "git ne retrouve pas ces changements tels quels dans la branche principale. Après une fusion écrasée (squash) ou réécrite, ils peuvent y être quand même : demandez à l'IA.",
                    "git doesn't find these changes as they are in the main branch. After a squash or rewritten merge they may be there anyway: ask the AI."
                ));
            }
            if b.behind > 0 {
                ui.label(small(
                    crate::trf!("↓ {} en retard sur {base}", "↓ {} behind {base}", b.behind),
                    t.tertiary,
                ));
            }
            if b.out_of_sync {
                ui.label(small(crate::tr!("ici et GitHub diffèrent", "here and GitHub differ"), ORANGE));
            }
        });
        // The AI's word, when asked.
        let key = (s.root.clone(), b.name.clone());
        let word = v
            .verdicts
            .get(&key)
            .map(|slot| slot.lock_or_recover().clone());
        match &word {
            Some(None) => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(11.0));
                    ui.label(small(
                        crate::trf!(
                            "L'IA compare avec {base}…",
                            "The AI is comparing with {base}…"
                        ),
                        t.tertiary,
                    ));
                });
            }
            Some(Some(Ok((verdict, why)))) => {
                let (text, color) = match verdict {
                    Verdict::InMain => (
                        crate::trf!("L'IA : tout est dans {base}", "The AI: all in {base}"),
                        GREEN,
                    ),
                    Verdict::Missing => (
                        crate::trf!(
                            "L'IA : il manque du travail dans {base}",
                            "The AI: work is missing from {base}"
                        ),
                        ORANGE,
                    ),
                    Verdict::Unsure => (
                        crate::tr!("L'IA n'a pas pu trancher", "The AI couldn't tell").to_string(),
                        t.secondary,
                    ),
                };
                ui.label(small(text, color));
                if !why.is_empty() {
                    ui.label(small(why.as_str(), t.secondary));
                }
            }
            Some(Some(Err(e))) => {
                ui.label(small(
                    crate::trf!("L'IA n'a pas répondu : {e}", "The AI didn't answer: {e}"),
                    ORANGE,
                ));
            }
            None => {}
        }
        // Confirmation before losing commits.
        if let Some((name, here, there)) = confirm.clone()
            && name == b.name
        {
            let place = match (here, there) {
                (true, true) => crate::tr!("ici et sur GitHub", "here and on GitHub"),
                (true, false) => crate::tr!("ici", "here"),
                _ => crate::tr!("sur GitHub", "on GitHub"),
            };
            let verb = if b.missing > 1 { "seront" } else { "sera" };
            ui.label(small(
                crate::trf!(
                    "{} commit{p} absent{p} de {base} {verb} perdu{p} {place}. Supprimer quand même ?",
                    "{} commit{p} not in {base} will be lost {place}. Delete anyway?",
                    b.missing,
                    p = crate::i18n::plural(b.missing as usize)
                ),
                ORANGE,
            ));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if super::projects::action_link(ui, crate::tr!("Supprimer", "Delete")).clicked()
                    && idle
                {
                    delete = Some((b.clone(), here, there));
                    confirm = None;
                }
                if super::projects::quiet_link(ui, crate::tr!("Annuler", "Cancel"), t).clicked() {
                    confirm = None;
                }
            });
            continue;
        }
        // The actions.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let mut ask = |here: bool, there: bool| {
                if b.missing > 0 {
                    confirm = Some((b.name.clone(), here, there));
                } else {
                    delete = Some((b.clone(), here, there));
                }
            };
            ui.add_enabled_ui(idle, |ui| {
                let here_ok = b.local && !b.current;
                if here_ok {
                    let tip = if b.worktree.is_some() {
                        crate::tr!(
                            "Supprime la branche sur cet ordinateur, et la copie de session qui l'utilise si rien n'y reste à enregistrer",
                            "Deletes the branch on this computer, and the session copy using it when nothing is left unsaved there"
                        )
                    } else {
                        crate::tr!("Supprime la branche sur cet ordinateur", "Deletes the branch on this computer")
                    };
                    // The deletions are grey: blue on every branch of the list would make
                    // them the screen's main action.
                    if super::projects::quiet_link(ui, crate::tr!("Supprimer ici", "Delete here"), t).on_hover_text(tip).clicked() {
                        ask(true, false);
                    }
                }
                if b.remote
                    && super::projects::quiet_link(ui, crate::tr!("Supprimer sur GitHub", "Delete on GitHub"), t)
                        .on_hover_text(crate::tr!("Supprime la branche du dépôt distant (git push --delete)", "Deletes the branch from the remote repository (git push --delete)"))
                        .clicked()
                {
                    ask(false, true);
                }
                if here_ok
                    && b.remote
                    && super::projects::quiet_link(ui, crate::tr!("Supprimer partout", "Delete everywhere"), t).clicked()
                {
                    ask(true, true);
                }
            });
            let asking = matches!(word, Some(None));
            if b.missing > 0
                && !asking
                && super::projects::action_link(ui, crate::tr!("Demander à l'IA", "Ask the AI"))
                    .on_hover_text(crate::trf!(
                        "Une IA compare, sans rien modifier, le travail de cette branche avec {base} : utile après une fusion écrasée ou réécrite",
                        "An AI compares, changing nothing, this branch's work with {base}: useful after a squash or rewritten merge"
                    ))
                    .clicked()
            {
                let slot: Slot<Word> = Arc::default();
                let (o, c, root, br) = (slot.clone(), ctx.clone(), s.root.clone(), b.clone());
                std::thread::spawn(move || {
                    let r = crate::git::ask_in_main(&root, &br, base, prefer);
                    *o.lock_or_recover() = Some(r);
                    c.request_repaint();
                });
                v.verdicts.insert(key.clone(), slot);
            }
        });
    }
    ui.ctx().data_mut(|d| match &confirm {
        Some(c) => {
            d.insert_temp(confirm_key, c.clone());
        }
        None => d.remove::<(String, bool, bool)>(confirm_key),
    });
    if let Some((b, here, there)) = delete {
        let (root, who) = (s.root.clone(), who_of(page_id, folder));
        v.verdicts.remove(&(root.clone(), b.name.clone()));
        v.start(
            page_id,
            folder,
            crate::tr!("Suppression de la branche", "Deleting the branch"),
            &ctx,
            move || crate::git::delete_branch(&who()?, &root, &b, here, there).map(Outcome::Done),
        );
    }
    if v.verdicts
        .values()
        .any(|slot| slot.lock_or_recover().is_none())
    {
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }
}

/// How to start the project for a try, read from its folder: `cargo run`, npm's `dev` or
/// `start` script (installing the packages first when they aren't there), `make run`, or a
/// Python entry point. None when nothing tells how.
pub(super) fn test_command(root: &std::path::Path) -> Option<String> {
    if root.join("Cargo.toml").is_file() {
        return Some("cargo run".into());
    }
    if let Some(pkg) = std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    {
        let scripts = &pkg["scripts"];
        let run = ["dev", "start", "serve", "preview"]
            .into_iter()
            .find(|k| scripts.get(*k).is_some_and(|v| v.is_string()))
            .map(|k| {
                if k == "start" {
                    "npm start".to_string()
                } else {
                    format!("npm run {k}")
                }
            });
        if let Some(run) = run {
            return Some(if root.join("node_modules").is_dir() {
                run
            } else {
                format!("npm install && {run}")
            });
        }
    }
    if let Ok(make) = std::fs::read_to_string(root.join("Makefile"))
        && make.lines().any(|l| l.starts_with("run:"))
    {
        return Some("make run".into());
    }
    if root.join("manage.py").is_file() {
        return Some("python3 manage.py runserver".into());
    }
    ["main.py", "app.py"]
        .into_iter()
        .find(|f| root.join(f).is_file())
        .map(|f| format!("python3 {f}"))
}

/// The name of a row ("Branche", "Actions") in a fixed-width column: the pills on the
/// right of the rows start at the same place.
fn row_label(ui: &mut egui::Ui, text: &str, t: &Tone) {
    let w = ["Branche", "Branch", "Actions"]
        .iter()
        .map(|x| {
            ui.painter()
                .layout_no_wrap(x.to_string(), FontId::proportional(12.5), t.tertiary)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w + 4.0, 20.0), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::proportional(12.5),
        t.tertiary,
    );
}

/// The last commits as a small timeline; the time sits on the right.
fn commit_list(ui: &mut egui::Ui, s: &GitState, t: &Tone) {
    let n = s.commits.len().min(5);
    for (i, c) in s.commits.iter().take(5).enumerate() {
        let bg = super::projects::hover_begin(ui);
        let w = ui.available_width();
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // A dot per commit, joined by a line; the newest is filled.
            let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 20.0), egui::Sense::hover());
            let c0 = r.center();
            if i + 1 < n {
                ui.painter().line_segment(
                    [
                        c0 + egui::vec2(0.0, 4.0),
                        egui::pos2(c0.x, r.bottom() + 6.0),
                    ],
                    egui::Stroke::new(1.2, t.border),
                );
            }
            if i == 0 {
                ui.painter().circle_filled(c0, 4.0, BLUE);
            } else {
                ui.painter()
                    .circle_stroke(c0, 3.5, egui::Stroke::new(1.3, t.tertiary));
            }
            let when = super::chrome::relative_time(c.at);
            let when_w = ui
                .painter()
                .layout_no_wrap(when.clone(), FontId::proportional(12.5), t.tertiary)
                .size()
                .x;
            let show_hash = w >= 300.0;
            let hash_w = if show_hash {
                ui.painter()
                    .layout_no_wrap(c.hash.clone(), FontId::monospace(11.5), t.tertiary)
                    .size()
                    .x
                    + 8.0
            } else {
                0.0
            };
            if show_hash {
                ui.label(
                    RichText::new(&c.hash)
                        .font(FontId::monospace(11.5))
                        .color(t.tertiary),
                );
            }
            let room = (w - 20.0 - hash_w - when_w - 16.0).max(40.0);
            let mut job = egui::text::LayoutJob::single_section(
                c.subject.clone(),
                egui::TextFormat::simple(FontId::proportional(12.5), t.secondary),
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            ui.allocate_ui_with_layout(
                egui::vec2(room, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(room);
                    super::projects::cut_label(ui, job)
                        .on_hover_text(format!("{} · {} · {}", c.hash, c.author, c.subject));
                },
            );
            ui.label(small(when, t.tertiary));
        });
        super::projects::hover_end(
            ui,
            bg,
            row.response.rect,
            egui::Id::unique(("commit", &c.hash)),
            t,
        );
    }
}

/// « Vérifier », the state row's blue action.
fn check_link(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    super::projects::action_link_enabled(ui, crate::tr!("Vérifier", "Check"), enabled)
}

/// GitHub Actions for the current commit: one pill per branch or tag, colour by result;
/// a click opens the run on GitHub.
fn run_pills(ui: &mut egui::Ui, runs: &[crate::git::Run], t: &Tone) {
    let red = super::style::RED;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        row_label(ui, crate::tr!("Actions", "Actions"), t);
        for r in runs {
            let (word, color) = match (r.status.as_str(), r.conclusion.as_str()) {
                ("completed", "success") => (crate::tr!("réussi", "passed"), GREEN),
                ("completed", "failure" | "startup_failure" | "timed_out") => {
                    (crate::tr!("échoué", "failed"), red)
                }
                ("completed", "cancelled") => (crate::tr!("annulé", "cancelled"), t.tertiary),
                ("completed", _) => (crate::tr!("terminé", "finished"), t.tertiary),
                ("queued" | "waiting" | "pending" | "requested", _) => {
                    (crate::tr!("en attente", "queued"), t.secondary)
                }
                _ => (crate::tr!("en cours", "running"), BLUE),
            };
            let label = format!("{} · {word}", r.branch);
            let font = FontId::proportional(12.0);
            let g = ui.painter().layout_no_wrap(label, font, t.text);
            let (rect, resp) =
                ui.allocate_exact_size(g.size() + egui::vec2(26.0, 8.0), egui::Sense::click());
            let a = ui
                .ctx()
                .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.15);
            let p = ui.painter();
            p.rect_filled(rect, 10.0, color.gamma_multiply(0.10 + 0.08 * a));
            p.rect_stroke(
                rect,
                10.0,
                egui::Stroke::new(1.0, color.gamma_multiply(0.35 + 0.4 * a)),
                egui::StrokeKind::Inside,
            );
            let dot = egui::pos2(rect.left() + 10.0, rect.center().y);
            if r.running() {
                super::projects::pulse_dot(ui, dot, color);
            } else {
                ui.painter().circle_filled(dot, 3.5, color);
            }
            ui.painter().galley(
                egui::pos2(rect.left() + 18.0, rect.center().y - g.size().y / 2.0),
                g,
                t.text,
            );
            let when = super::chrome::relative_time(r.at);
            if resp
                .on_hover_text(format!(
                    "{} — {}\n{when}\n{}",
                    r.workflow,
                    r.title,
                    crate::tr!("Cliquer pour ouvrir sur GitHub", "Click to open on GitHub")
                ))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                open_url(&r.url);
            }
        }
    });
}

/// The folder's branch as a pill (`branch_pill`) that opens the menu to work on another
/// one (`branch_menu`), for the head of a project's page. Nothing while the repository
/// isn't read yet, or when the folder isn't one.
pub(super) fn branch_switch(
    ui: &mut egui::Ui,
    v: &mut Versions,
    page_id: &str,
    folder: &str,
    t: &Tone,
) -> Option<egui::Response> {
    let folder = folder.trim();
    if folder.is_empty() {
        return None;
    }
    let s = v.state(folder, ui.ctx())?.ok()?;
    let idle = v.jobs.get(page_id).is_none() && !v.stale(folder);
    let btn = ui
        .add_enabled_ui(idle, |ui| branch_pill(ui, &s.branch, t))
        .inner;
    branch_menu(&btn, v, page_id, folder, &s, idle);
    Some(btn)
}

/// Under the branch pill `btn`: the branches to work on (here, then only on GitHub) and a
/// new one to start; the switch runs in the background.
fn branch_menu(
    btn: &egui::Response,
    v: &mut Versions,
    page_id: &str,
    folder: &str,
    s: &GitState,
    idle: bool,
) {
    let ctx = btn.ctx.clone();
    let switch = |v: &mut Versions, (branch, create): (String, bool)| {
        let root = s.root.clone();
        v.start(page_id, folder, crate::tr!("Changement de branche", "Switching branch"), &ctx, move || {
            crate::git::switch(&root, &branch, create).map(Outcome::Done)
        });
    };
    let key = egui::Id::unique(("new-branch", page_id));
    let mut name: String = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    let picked = menu::show(btn, |m| branch_rows(m, s, idle, &mut name));
    if let Some(r) = picked {
        ctx.data_mut(|d| d.insert_temp(key, name));
        if let Some(pick) = r.inner {
            ctx.data_mut(|d| d.remove::<String>(key));
            switch(v, pick);
        }
    }
}

/// The rows of the branch menu; `name`: the new branch's, as typed.
/// Gives the branch to work on, and whether it is to be made.
fn branch_rows(m: &mut Menu, s: &GitState, idle: bool, name: &mut String) -> Option<(String, bool)> {
    let mut pick = None;
    m.note(crate::tr!("Travailler sur", "Work on"));
    for b in &s.branches {
        let on = *b == s.branch;
        if m.choice(Item::new(b).enabled(on || idle), on) && !on {
            pick = Some((b.clone(), false));
        }
    }
    if !s.remote_branches.is_empty() {
        m.separator();
        m.note(crate::tr!("Sur GitHub seulement", "Only on GitHub"));
        for b in &s.remote_branches {
            let help = crate::tr!("La récupère et la suit", "Fetches and follows it");
            if m.item(Item::new(b).icon(Icon::Download).help(help).enabled(idle)) {
                pick = Some((b.clone(), false));
            }
        }
    }
    m.separator();
    let new = Item::new(crate::tr!("Nouvelle branche", "New branch")).icon(Icon::Plus);
    m.sub(new.enabled(idle), |m| {
        let typed = name.trim().to_string();
        let ready = idle && crate::git::valid_branch(&typed) && !s.branches.contains(&typed);
        let hint = crate::tr!("nouvelle-branche", "new-branch");
        if m.field(name, hint, crate::tr!("Créer", "Create"), ready) {
            pick = Some((name.trim().to_string(), true));
        }
    });
    if !s.changes.is_empty() {
        m.separator();
        m.note(crate::tr!(
            "Vos modifications non enregistrées vous suivent (git refuse s'il ne peut pas).",
            "Your unsaved changes come along (git refuses if it can't)."
        ));
    }
    pick
}

/// "main ▾" as a soft pill that brightens under the pointer.
fn branch_pill(ui: &mut egui::Ui, name: &str, t: &Tone) -> egui::Response {
    let font = FontId::monospace(12.5);
    let g = ui.painter().layout_no_wrap(name.to_string(), font, t.text);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(g.size().x + 36.0, super::style::PILL_H),
        egui::Sense::click(),
    );
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.15);
    let p = ui.painter();
    p.rect_filled(rect, 7.0, t.fill.lerp_to_gamma(t.hover, a));
    p.rect_stroke(
        rect,
        7.0,
        egui::Stroke::new(1.0, t.border.lerp_to_gamma(BLUE, 0.6 * a)),
        egui::StrokeKind::Inside,
    );
    // A small branch mark: two dots and a fork.
    let c = egui::pos2(rect.left() + 11.0, rect.center().y);
    let st = egui::Stroke::new(1.3, BLUE);
    p.circle_stroke(c + egui::vec2(-2.0, 4.0), 1.8, st);
    p.circle_stroke(c + egui::vec2(-2.0, -4.0), 1.8, st);
    p.circle_stroke(c + egui::vec2(3.0, -3.0), 1.8, st);
    p.line_segment([c + egui::vec2(-2.0, -2.2), c + egui::vec2(-2.0, 2.2)], st);
    p.line_segment([c + egui::vec2(3.0, -1.2), c + egui::vec2(-1.0, 2.6)], st);
    p.galley(
        egui::pos2(rect.left() + 20.0, rect.center().y - g.size().y / 2.0),
        g,
        t.text,
    );
    p.text(
        egui::pos2(rect.right() - 9.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        "▾",
        FontId::proportional(11.0),
        t.tertiary,
    );
    // For a screen reader and the tests: a painted button says nothing by itself.
    let label = name.to_string();
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            ui.is_enabled(),
            label.clone(),
        )
    });
    resp.on_hover_text(crate::tr!("Changer de branche", "Switch branch"))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn suggest_commit(
    v: &mut Versions,
    page_id: &str,
    s: &GitState,
    prefer: Option<crate::sessions::Tool>,
    ctx: &egui::Context,
) {
    let st = s.clone();
    v.start(
        page_id,
        &s.root.clone(),
        crate::tr!("L'IA rédige le message", "The AI is writing the message"),
        ctx,
        move || crate::git::suggest_commit(&st, prefer).map(|(m, by)| Outcome::Message(m, by)),
    );
}

fn suggest_release(
    v: &mut Versions,
    page_id: &str,
    s: &GitState,
    prefer: Option<crate::sessions::Tool>,
    ctx: &egui::Context,
) {
    let st = s.clone();
    v.start(
        page_id,
        &s.root.clone(),
        crate::tr!(
            "L'IA prépare les notes de version",
            "The AI is preparing the release notes"
        ),
        ctx,
        move || {
            crate::git::suggest_release(&st, prefer)
                .map(|(ver, notes, by)| Outcome::Release(ver, notes, by))
        },
    );
}

/// The discreet line under a commit message or release notes that says which AI wrote them.
/// None while an action runs (another AI may be answering) or once the text is erased.
fn written_by(
    by: Option<crate::sessions::Tool>,
    text: &str,
    busy: bool,
    notes: bool,
) -> Option<String> {
    let ai = by.filter(|_| !busy && !text.trim().is_empty())?.label();
    Some(if notes {
        crate::trf!("Notes rédigées par {ai}", "Notes written by {ai}")
    } else {
        crate::trf!("Message rédigé par {ai}", "Message written by {ai}")
    })
}

#[cfg(test)]
mod card_tests;

#[cfg(test)]
mod branch_menu_tests {
    use super::menu::testing::{click, opened};
    use super::*;

    type Picked = Option<(String, bool)>;

    fn state(idle: bool) -> (GitState, bool, String, Picked) {
        let s = GitState {
            branch: "main".into(),
            branches: vec!["main".into(), "dev".into()],
            remote_branches: vec!["essai".into()],
            ..Default::default()
        };
        (s, idle, "nouvelle".into(), None)
    }

    fn rows(m: &mut Menu, (s, idle, name, picked): &mut (GitState, bool, String, Picked)) {
        if let Some(p) = branch_rows(m, s, *idle, name) {
            *picked = Some(p);
        }
    }

    #[test]
    fn a_branch_is_chosen_or_made_from_the_menu() {
        let chosen = |labels: &[&str], idle: bool| {
            let mut h = opened(state(idle), rows);
            for l in labels {
                click(&mut h, l);
            }
            h.state().1.3.clone()
        };
        assert_eq!(chosen(&["dev"], true), Some(("dev".into(), false)));
        assert_eq!(chosen(&["main"], true), None, "already on it");
        assert_eq!(chosen(&["essai"], true), Some(("essai".into(), false)));
        let new = Some(("nouvelle".into(), true));
        assert_eq!(chosen(&["Nouvelle branche", "Créer"], true), new);
        assert_eq!(chosen(&["dev", "essai"], false), None, "git is at work");
    }
}

#[cfg(test)]
mod start_tests {
    use super::super::notices::Notice;
    use super::*;

    /// What the window says once `work` has run in the background, and whether the draft stays.
    fn said(work: fn() -> Result<Outcome, String>) -> (Option<Notice>, bool) {
        let ctx = egui::Context::default();
        let mut v = Versions::default();
        let draft = Draft::Commit {
            msg: "Corrige x".into(),
            by: None,
        };
        v.drafts.insert("p".into(), draft);
        v.start("p", "/x", "Envoi", &ctx, work);
        let asked = Instant::now();
        while !v.jobs.is_empty() {
            assert!(asked.elapsed().as_secs() < 10, "the job never finished");
            std::thread::sleep(std::time::Duration::from_millis(5));
            v.tick(&ctx);
        }
        (v.status, v.drafts.contains_key("p"))
    }

    #[test]
    fn an_error_names_the_action_and_keeps_the_draft() {
        assert_eq!(
            said(|| Err("panne".into())),
            (Some(Notice::Error("Envoi : panne".into())), true)
        );
        assert_eq!(
            said(|| Ok(Outcome::Done("Envoyé".into()))),
            (Some(Notice::Info("Envoyé".into())), false)
        );
        assert_eq!(said(|| Ok(Outcome::Quiet)), (None, true));
    }
}

#[cfg(test)]
mod written_by_tests {
    use super::*;
    use crate::sessions::Tool;

    /// The AI's answer reaching the draft, through the job the card started.
    fn answered(draft: Draft, out: Outcome) -> Draft {
        let mut v = Versions::default();
        v.drafts.insert("p".into(), draft);
        v.jobs.insert(
            "p".into(),
            Job {
                folder: "/x".into(),
                what: "",
                out: Arc::new(Mutex::new(Some(out))),
            },
        );
        v.tick(&egui::Context::default());
        v.drafts.remove("p").unwrap()
    }

    #[test]
    fn the_draft_keeps_the_ai_that_answered() {
        let empty = Draft::Commit {
            msg: String::new(),
            by: None,
        };
        let draft = answered(empty, Outcome::Message("Corrige x".into(), Tool::Codex));
        assert!(matches!(
            &draft,
            Draft::Commit { msg, by: Some(Tool::Codex) } if msg == "Corrige x"
        ));
        // A second proposal failing leaves the first text and its author.
        let draft = answered(draft, Outcome::Failed("panne".into()));
        assert!(matches!(
            draft,
            Draft::Commit {
                by: Some(Tool::Codex),
                ..
            }
        ));
        let empty = Draft::Release {
            version: "v0.2.0".into(),
            notes: String::new(),
            by: None,
        };
        let out = Outcome::Release("v0.1.1".into(), "- x".into(), Tool::ClaudeCode);
        assert!(matches!(
            answered(empty, out),
            Draft::Release {
                by: Some(Tool::ClaudeCode),
                ..
            }
        ));
    }

    #[test]
    fn the_line_names_the_ai_only_under_its_text() {
        for notes in [false, true] {
            let said = written_by(Some(Tool::Codex), "Corrige x", false, notes).unwrap();
            assert!(said.ends_with("Codex"), "{said}");
            assert_eq!(written_by(None, "Corrige x", false, notes), None);
            assert_eq!(written_by(Some(Tool::Codex), " \n", false, notes), None);
            assert_eq!(
                written_by(Some(Tool::Codex), "Corrige x", true, notes),
                None
            );
        }
    }
}

#[cfg(test)]
mod test_command_tests {
    use super::test_command;

    #[test]
    fn the_test_command_comes_from_the_project_folder() {
        let dir =
            std::env::temp_dir().join(format!("orch-test-cmd-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = |f: &str, s: &str| std::fs::write(dir.join(f), s).unwrap();
        assert_eq!(test_command(&dir), None);
        w("app.py", "");
        assert_eq!(test_command(&dir).as_deref(), Some("python3 app.py"));
        w("Makefile", "build:\n\tcc x.c\nrun: build\n\t./a.out\n");
        assert_eq!(test_command(&dir).as_deref(), Some("make run"));
        // npm: the dev script before start; packages installed first when missing.
        w(
            "package.json",
            r#"{"scripts":{"start":"node s.js","test":"jest"}}"#,
        );
        assert_eq!(
            test_command(&dir).as_deref(),
            Some("npm install && npm start")
        );
        w(
            "package.json",
            r#"{"scripts":{"start":"node s.js","dev":"vite"}}"#,
        );
        std::fs::create_dir_all(dir.join("node_modules")).unwrap();
        assert_eq!(test_command(&dir).as_deref(), Some("npm run dev"));
        // A package.json with no way to start it doesn't hide the others.
        w("package.json", r#"{"scripts":{"test":"jest"}}"#);
        assert_eq!(test_command(&dir).as_deref(), Some("make run"));
        w("Cargo.toml", "[package]\nname = \"x\"\n");
        assert_eq!(test_command(&dir).as_deref(), Some("cargo run"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod is_repo_tests {
    use super::*;

    /// Whether a folder is a Git repository is read in the background: unknown at first,
    /// then known (a dozen git commands and `gh`: slow on Windows runners, hence up to 30 s).
    fn known(v: &mut Versions, folder: &str, ctx: &egui::Context) -> bool {
        for _ in 0..1200 {
            if let Some(r) = v.is_repo(folder, ctx) {
                return r;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("never read");
    }

    #[test]
    fn a_folder_is_known_to_be_a_repository_or_not() {
        let ctx = egui::Context::default();
        let mut v = Versions::default();
        // This crate's own folder is in a repository.
        assert!(known(&mut v, env!("CARGO_MANIFEST_DIR"), &ctx));
        // An empty folder outside of it isn't.
        let dir =
            std::env::temp_dir().join(format!("orch-no-repo-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!known(&mut v, dir.to_str().unwrap(), &ctx));
        let _ = std::fs::remove_dir_all(&dir);
        // No folder: no repository, without asking.
        assert_eq!(v.is_repo("  ", &ctx), Some(false));
    }
}

#[cfg(test)]
mod state_row_tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// The state row as `main` draws it, in a column `col` points wide.
    fn row(ui: &mut egui::Ui, col: f32, t: &Tone) {
        ui.allocate_ui(egui::vec2(col, 200.0), |ui| {
            ui.set_width(col);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.label(small("Tout est enregistré", GREEN));
                ui.label(small("↑ 3 à envoyer", BLUE));
                ui.label(small("28 commits depuis v0.9.1", t.tertiary));
                check_link(ui, true);
                super::super::projects::quiet_link_flush(ui, "Ouvrir sur GitHub", t);
            });
        });
    }

    #[test]
    fn the_check_link_stays_whole_in_its_column() {
        for col in [200.0, 260.0, 330.0, 400.0] {
            let t = super::super::tone(false);
            let mut h = Harness::builder()
                .with_size([500.0, 200.0])
                .build_ui(move |ui| {
                    let ready = egui::Id::unique("fonts-ready");
                    if ui.data(|d| d.get_temp::<bool>(ready).is_none()) {
                        super::super::setup_fonts(ui.ctx());
                        ui.data_mut(|d| d.insert_temp(ready, true));
                        return;
                    }
                    row(ui, col, &t);
                });
            h.run();
            let c = h.get_by_label("Vérifier").rect();
            assert!(
                c.right() <= col + 1.0,
                "col {col}: Vérifier ends at {}",
                c.right()
            );
            let saved = h.get_by_label("Tout est enregistré").rect();
            let gh = h.get_by_label("Ouvrir sur GitHub").rect();
            // On its own line, the link starts where the text above does.
            if gh.top() >= c.bottom() {
                assert!(
                    (gh.left() - saved.left()).abs() < 1.0,
                    "col {col}: {gh:?} vs {saved:?}"
                );
            }
        }
    }
}
