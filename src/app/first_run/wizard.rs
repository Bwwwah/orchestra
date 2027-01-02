//! The first use: five stages in one window. The AIs found on this computer, one line each with
//! its state and what to do; the space to work in (this one, a new one, or one joined by its
//! link); the repositories of `~/Code` to follow; the four teams with the AI and the skills
//! proposed for each; then what all this gives. Points at the top say where the person is;
//! « Précédent », « Plus tard » and « Continuer » at the bottom.
//!
//! The teams' choices go to the space's teams (`Workspace::teams`) when the person finishes
//! (`chosen_teams`).

use crate::app::parts::kit;
use crate::app::settings::ai::{AiActs, ai_state_text, login_button, plug_buttons};
use crate::app::style::{palette, typo};
use crate::claude_account::Account;
use crate::setup::{Ai, AiState};
use crate::skills::category::Category;
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};

/// The five stages, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Stage {
    Ais,
    Space,
    Repos,
    Teams,
    Summary,
}

impl Stage {
    const ALL: [Stage; 5] = [
        Stage::Ais,
        Stage::Space,
        Stage::Repos,
        Stage::Teams,
        Stage::Summary,
    ];

    fn index(self) -> usize {
        Stage::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    fn title(self) -> &'static str {
        match self {
            Stage::Ais => crate::tr!("Branchez vos IA", "Plug in your AIs"),
            Stage::Space => crate::tr!("Votre espace", "Your space"),
            Stage::Repos => crate::tr!("Les dépôts à suivre", "The repositories to follow"),
            Stage::Teams => crate::tr!("Vos quatre équipes", "Your four teams"),
            Stage::Summary => crate::tr!("Tout est prêt", "All set"),
        }
    }

    fn lead(self) -> &'static str {
        match self {
            Stage::Ais => crate::tr!(
                "Orchestra a cherché les IA de cet ordinateur. Une IA branchée lit et écrit vos projets ; vous pourrez tout changer dans Réglages › IA et comptes.",
                "Orchestra looked for the AIs of this computer. A plugged-in AI reads and writes your projects; you can change everything in Settings › AI and accounts."
            ),
            Stage::Space => crate::tr!(
                "Un espace regroupe vos projets et vos pages. Restez dans celui-ci, créez-en un autre, ou rejoignez celui d'une équipe par le lien qu'elle vous a envoyé.",
                "A space holds your projects and pages. Stay in this one, make another, or join a team's with the link it sent you."
            ),
            Stage::Repos => crate::tr!(
                "Chaque dépôt coché devient un projet : Orchestra suit ses étapes, ses sessions d'IA et son README.",
                "Each repository ticked becomes a project: Orchestra follows its steps, its AI sessions and its README."
            ),
            Stage::Teams => crate::tr!(
                "Une étape passe d'équipe en équipe jusqu'à la fusion. Voici l'IA et les skills proposés pour chacune.",
                "A step goes from team to team up to the merge. Here are the AI and the skills proposed for each."
            ),
            Stage::Summary => crate::tr!(
                "Voici ce que donne votre premier lancement. La visite guidée suit.",
                "Here is what your first run gives. The guided tour comes next."
            ),
        }
    }
}

/// A repository found in `~/Code`.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct Repo {
    pub name: String,
    pub folder: PathBuf,
    /// A project already follows it: shown ticked, nothing to do.
    pub followed: bool,
    pub picked: bool,
}

/// At most this many repositories listed, so a huge folder can't freeze the window.
const MAX_REPOS: usize = 200;

/// The repositories directly in `dir` (a folder holding `.git`), by name; `followed` are the
/// folders projects already have (normalised). Hidden folders are left out.
pub(in crate::app) fn repos_in(dir: &Path, followed: &[PathBuf]) -> Vec<Repo> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Repo> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join(".git").exists())
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().to_string();
            (!name.starts_with('.')).then(|| Repo {
                followed: followed.contains(&p),
                picked: false,
                name,
                folder: p,
            })
        })
        .collect();
    out.sort_by_key(|r| r.name.to_lowercase());
    out.truncate(MAX_REPOS);
    out
}

/// A team as proposed, and as the person changed it in this window.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct TeamDraft {
    pub id: String,
    pub name: String,
    pub color: Color32,
    /// The AI that works in it; None when no AI that runs sessions is installed.
    pub ai: Option<Ai>,
    /// The skills proposed, ticked or not.
    pub skills: Vec<(String, bool)>,
}

/// The domain of skills a team is proposed.
fn team_category(id: &str) -> Category {
    match id {
        "design" => Category::Design,
        "tests" => Category::Tests,
        "security" => Category::Security,
        _ => Category::Code,
    }
}

/// At most this many skills proposed to a team.
const SKILLS_PER_TEAM: usize = 4;

/// The four teams with what is proposed for each: the first AI of `ais` (those installed
/// that run sessions, Claude Code first), and the skills of `skills` (name, description) of
/// its domain, ticked.
pub(in crate::app) fn propose_teams(ais: &[Ai], skills: &[(String, String)]) -> Vec<TeamDraft> {
    crate::app::nav_column::default_teams()
        .into_iter()
        .map(|t| {
            let domain = team_category(&t.id);
            let mut names: Vec<(String, bool)> = Vec::new();
            for (name, description) in skills {
                let same = |n: &(String, bool)| n.0.eq_ignore_ascii_case(name);
                if crate::skills::category::of(name, description) == domain
                    && !names.iter().any(same)
                    && names.len() < SKILLS_PER_TEAM
                {
                    names.push((name.clone(), true));
                }
            }
            TeamDraft {
                id: t.id,
                name: t.name,
                color: t.color,
                ai: ais.first().copied(),
                skills: names,
            }
        })
        .collect()
}

/// The AIs a team can work with: installed, and able to run a session in a terminal.
pub(in crate::app) fn team_ais(states: &[AiState]) -> Vec<Ai> {
    Ai::ALL
        .into_iter()
        .filter(|a| a.launch().is_some())
        .filter(|a| states.iter().any(|s| s.ai == *a && s.installed))
        .collect()
}

/// The teams still without an AI get the first one of `states` that can work in a team.
pub(in crate::app) fn give_ais(teams: &mut [TeamDraft], states: &[AiState]) {
    let Some(first) = team_ais(states).first().copied() else {
        return;
    };
    for t in teams.iter_mut().filter(|t| t.ai.is_none()) {
        t.ai = Some(first);
    }
}

/// The space's teams with the choices of this window: each team proposed gets its AI (the
/// AIs it had before give way, its people stay) and the skills ticked. A team proposed that
/// the space doesn't have is added; the space's other teams stay as they are.
pub(in crate::app) fn chosen_teams(
    drafts: &[TeamDraft],
    teams: &[crate::model::Team],
) -> Vec<crate::model::Team> {
    let mut out = teams.to_vec();
    for d in drafts {
        let i = match out.iter().position(|t| t.id == d.id) {
            Some(i) => i,
            None => {
                let [r, g, b, _] = d.color.to_array();
                out.push(crate::model::Team {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    color: format!("#{r:02X}{g:02X}{b:02X}"),
                    rank: out.iter().map(|t| t.rank + 1).max().unwrap_or(0),
                    ..Default::default()
                });
                out.len() - 1
            }
        };
        let t = &mut out[i];
        if let Some(ai) = d.ai {
            let account = t
                .members
                .iter()
                .find(|m| m.ai == ai.key())
                .map(|m| m.account.clone())
                .unwrap_or_default();
            t.members.retain(|m| m.ai.is_empty());
            t.members.push(crate::model::TeamMember {
                ai: ai.key().into(),
                account,
                ..Default::default()
            });
        }
        t.skills = d
            .skills
            .iter()
            .filter(|(_, on)| *on)
            .map(|(name, _)| name.clone())
            .collect();
    }
    out
}

/// What the window holds while the person goes through it.
#[derive(Clone, Debug)]
pub(in crate::app) struct Wizard {
    pub stage: Stage,
    /// The repositories of `~/Code`, read when their stage first shows.
    pub repos: Option<Vec<Repo>>,
    /// The folders added with « Parcourir… », Git repositories or not.
    pub added: Vec<Repo>,
    /// The teams, proposed when their stage first shows.
    pub teams: Option<Vec<TeamDraft>>,
    /// A command of this window runs in the terminal: the window steps aside for it. True
    /// when it comes back by itself, once the install or the sign-in it waits for is over.
    pub away: Option<bool>,
}

impl Default for Wizard {
    fn default() -> Self {
        Wizard {
            stage: Stage::Ais,
            repos: None,
            added: Vec::new(),
            teams: None,
            away: None,
        }
    }
}

impl Wizard {
    /// The repositories ticked that no project follows yet.
    pub fn to_follow(&self) -> Vec<&Repo> {
        let all = self.repos.iter().flatten().chain(&self.added);
        all.filter(|r| r.picked && !r.followed).collect()
    }

    /// Ticks the folder `dir` picked by the person, added to the list when it isn't there.
    pub fn add_folder(&mut self, dir: PathBuf, followed: bool) {
        let mut all = self.repos.iter_mut().flatten().chain(&mut self.added);
        if let Some(r) = all.find(|r| r.folder == dir) {
            r.picked = !r.followed;
            return;
        }
        let name = dir.file_name().unwrap_or(dir.as_os_str());
        self.added.push(Repo {
            name: name.to_string_lossy().into_owned(),
            folder: dir,
            followed,
            picked: !followed,
        });
    }

    fn next(&mut self) {
        let i = self.stage.index();
        self.stage = Stage::ALL[(i + 1).min(Stage::ALL.len() - 1)];
    }

    fn back(&mut self) {
        let i = self.stage.index();
        self.stage = Stage::ALL[i.saturating_sub(1)];
    }
}

/// What the window shows of the app, read before it is drawn.
pub(in crate::app) struct Seen<'a> {
    /// None while the AIs are being looked for.
    pub states: Option<&'a [AiState]>,
    /// The AI being plugged in or out.
    pub busy: Option<&'a str>,
    pub installing: Option<Ai>,
    /// The space open, and whether others reach it.
    pub space: &'a str,
    pub shared: bool,
    /// Where the repositories are looked for, as shown (« ~/Code »).
    pub code_dir: &'a str,
}

/// What the person asked for in the window, done by the app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum Ask {
    Later,
    Finish,
    NewSpace,
    JoinSpace,
    /// « Parcourir… »: a folder to follow, out of `~/Code`.
    Browse,
}

/// The colour of an AI's connection to Orchestra, as in Settings › AI and accounts.
fn ai_color(st: Option<&AiState>, installing: bool) -> Color32 {
    match st {
        Some(x) if x.plugged && x.elsewhere.is_none() => palette::DONE,
        Some(x) if x.installed => palette::BLOCKED,
        Some(_) if installing => palette::ACCENT,
        _ => palette::TEXT_FAINT,
    }
}

fn body(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(typo::text(typo::TEXT))
                .color(color),
        )
        .wrap(),
    );
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(typo::text(typo::CAPTION))
                .color(palette::TEXT_FAINT),
        )
        .wrap(),
    );
}

/// The points at the top: one per stage, the current one longer and violet, those passed
/// violet, those to come grey. Says « Étape 2 sur 5 » to screen readers.
fn points(ui: &mut egui::Ui, stage: Stage) {
    const DOT: f32 = 8.0;
    const LONG: f32 = 24.0;
    const GAP: f32 = 6.0;
    let n = Stage::ALL.len();
    let at = stage.index();
    let w = LONG + (n - 1) as f32 * (DOT + GAP);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, DOT), egui::Sense::hover());
    let mut x = rect.left();
    for i in 0..n {
        let len = if i == at { LONG } else { DOT };
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(len, DOT));
        let color = if i <= at {
            palette::ACCENT
        } else {
            palette::RAISED
        };
        ui.painter().rect_filled(r, DOT / 2.0, color);
        x += len + GAP;
    }
    let said = crate::trf!("Étape {} sur {n}", "Step {} of {n}", at + 1);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
}

/// The window, over the page. `acts` gets what the AIs' buttons asked for.
pub(in crate::app) fn window(
    ctx: &egui::Context,
    w: &mut Wizard,
    seen: &Seen,
    acts: &mut AiActs,
) -> Option<Ask> {
    let screen = ctx.content_rect();
    let width = (screen.width() - 64.0).clamp(280.0, 600.0);
    let mut ask = None;
    egui::Modal::new(egui::Id::unique("first-run-wizard"))
        .backdrop_color(Color32::from_black_alpha(150))
        .frame(
            egui::Frame::new()
                .fill(palette::BG)
                .stroke(egui::Stroke::new(1.0, palette::BORDER))
                .corner_radius(16.0)
                .inner_margin(28),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                points(ui, w.stage);
                ui.add_space(8.0);
                caption(
                    ui,
                    &crate::trf!(
                        "{} sur {}",
                        "{} of {}",
                        w.stage.index() + 1,
                        Stage::ALL.len()
                    ),
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(w.stage.title())
                    .font(typo::title(26.0))
                    .color(palette::TEXT),
            );
            body(ui, w.stage.lead(), palette::TEXT_SECOND);
            ui.add_space(6.0);
            // The buttons stay under the scrolled part, in sight on a small window.
            egui::ScrollArea::vertical()
                .max_height((screen.height() - 260.0).max(120.0))
                .auto_shrink([false, true])
                .show(ui, |ui| match w.stage {
                    Stage::Ais => ais_stage(ui, seen, acts),
                    Stage::Space => {
                        if let Some(a) = space_stage(ui, seen) {
                            ask = Some(a);
                        }
                    }
                    Stage::Repos => {
                        repos_stage(ui, w, seen);
                        if other_folder(ui, w) {
                            ask = Some(Ask::Browse);
                        }
                    }
                    Stage::Teams => teams_stage(ui, w, seen),
                    Stage::Summary => summary_stage(ui, w, seen),
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if w.stage != Stage::Ais && kit::button(ui, crate::tr!("Précédent", "Back"), false).clicked() {
                    w.back();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let last = w.stage == Stage::Summary;
                    let main = if last {
                        crate::tr!("Commencer", "Start")
                    } else {
                        crate::tr!("Continuer", "Continue")
                    };
                    if kit::button(ui, main, true).clicked() {
                        if last {
                            ask = Some(Ask::Finish);
                        } else {
                            w.next();
                        }
                    }
                    if kit::button(ui, crate::tr!("Plus tard", "Later"), false)
                        .on_hover_text(crate::tr!(
                            "Ferme le premier lancement sans rien ajouter ; tout se règle ensuite dans Réglages.",
                            "Closes the first run without adding anything; everything can be set later in Settings."
                        ))
                        .clicked()
                    {
                        ask = Some(Ask::Later);
                    }
                });
            });
        });
    ask
}

/// One line per AI: its state in colour and in words, and what can be done with it.
fn ais_stage(ui: &mut egui::Ui, seen: &Seen, acts: &mut AiActs) {
    let Some(states) = seen.states else {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(16.0));
            caption(
                ui,
                crate::tr!(
                    "Recherche des IA installées…",
                    "Checking for installed AIs…"
                ),
            );
        });
        return;
    };
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, ai) in Ai::ALL.into_iter().enumerate() {
            let st = states.iter().find(|x| x.ai == ai);
            let mut state = ai_state_text(ai, st, seen.installing);
            if let Some(a) = st.and_then(|x| x.account.as_ref()) {
                let who = if a.signed_in() {
                    a.describe()
                } else {
                    crate::tr!("aucun compte connecté", "no account signed in").to_string()
                };
                state = format!("{state} · {who}");
            }
            if i > 0 {
                let (r, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 1.0),
                    egui::Sense::hover(),
                );
                ui.painter()
                    .hline(r.x_range(), r.center().y, (1.0, palette::BORDER));
            }
            ui.push_id(("first-run-ai", ai.key()), |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.add_space(f32::from(kit::ROW_PAD) + 5.0);
                        kit::status_dot(ui, ai_color(st, seen.installing == Some(ai)), &state);
                    });
                    ui.add_space(4.0);
                    kit::setting_row(ui, ai.label(), Some(&state), |ui| {
                        if seen.busy == Some(ai.key()) {
                            ui.add(egui::Spinner::new().size(16.0));
                        } else if let Some(x) = st {
                            if x.account == Some(Account::SignedOut) {
                                login_button(ui, x, acts);
                            }
                            plug_buttons(ui, x, seen.installing, acts);
                        }
                    });
                });
            });
        }
    });
    ui.add_space(4.0);
    caption(
        ui,
        crate::tr!(
            "Une installation ou une connexion se fait dans le terminal d'Orchestra : cette fenêtre s'écarte le temps qu'elle dure. Un modèle local (Ollama) ou une clé API se règlent dans Réglages › IA et comptes.",
            "An install or a sign-in runs in Orchestra's terminal: this window steps aside while it lasts. A local model (Ollama) or an API key are set in Settings › AI and accounts."
        ),
    );
}

/// The space open, and the two ways to another one.
fn space_stage(ui: &mut egui::Ui, seen: &Seen) -> Option<Ask> {
    let mut ask = None;
    kit::card(ui, |ui| {
        let reach = if seen.shared {
            crate::tr!("partagé avec votre équipe", "shared with your team")
        } else {
            crate::tr!("sur cet ordinateur seulement", "on this computer only")
        };
        kit::setting_row(
            ui,
            &crate::trf!("Espace « {} »", "Space « {} »", seen.space),
            Some(&crate::trf!(
                "L'espace ouvert, {reach}. Continuer le garde.",
                "The space open, {reach}. Continuing keeps it."
            )),
            |ui| kit::status_dot(ui, palette::DONE, crate::tr!("ouvert", "open")),
        );
    });
    ui.add_space(4.0);
    kit::card(ui, |ui| {
        kit::setting_row(
            ui,
            crate::tr!("Créer un espace", "Make a space"),
            Some(crate::tr!(
                "Privé sur cet ordinateur, ou partagé avec les membres que vous inviterez.",
                "Private on this computer, or shared with the members you invite."
            )),
            |ui| {
                if kit::button(ui, crate::tr!("Créer…", "Make…"), false).clicked() {
                    ask = Some(Ask::NewSpace);
                }
            },
        );
        kit::setting_row(
            ui,
            crate::tr!("Rejoindre un espace", "Join a space"),
            Some(crate::tr!(
                "Collez le lien d'invitation reçu d'une équipe.",
                "Paste the invitation link a team sent you."
            )),
            |ui| {
                if kit::button(ui, crate::tr!("Rejoindre…", "Join…"), false).clicked() {
                    ask = Some(Ask::JoinSpace);
                }
            },
        );
    });
    ask
}

/// The repositories of `~/Code`, each with its box.
fn repos_stage(ui: &mut egui::Ui, w: &mut Wizard, seen: &Seen) {
    // Read by the app before the next frame.
    let Some(repos) = w.repos.as_mut() else {
        ui.add(egui::Spinner::new().size(16.0));
        return;
    };
    if repos.is_empty() {
        body(
            ui,
            &crate::trf!(
                "Aucun dépôt Git dans {}. Choisissez le dossier d'un projet ci-dessous, ou plus tard depuis Projets › Nouveau projet.",
                "No Git repository in {}. Pick a project's folder below, or later from Projects › New project.",
                seen.code_dir
            ),
            palette::TEXT_SECOND,
        );
        return;
    }
    let open: Vec<usize> = (0..repos.len()).filter(|&i| !repos[i].followed).collect();
    let all = !open.is_empty() && open.iter().all(|&i| repos[i].picked);
    ui.horizontal(|ui| {
        caption(
            ui,
            &crate::trf!(
                "{} dépôts dans {}",
                "{} repositories in {}",
                repos.len(),
                seen.code_dir
            ),
        );
        if !open.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if all {
                    crate::tr!("Tout décocher", "Untick all")
                } else {
                    crate::tr!("Tout cocher", "Tick all")
                };
                if kit::button(ui, label, false).clicked() {
                    for &i in &open {
                        repos[i].picked = !all;
                    }
                }
            });
        }
    });
    kit::card(ui, |ui| repo_rows(ui, repos));
}

/// A box per repository, those already followed greyed out.
fn repo_rows(ui: &mut egui::Ui, repos: &mut [Repo]) {
    ui.spacing_mut().item_spacing.y = 6.0;
    for r in repos {
        ui.horizontal(|ui| {
            if r.followed {
                let mut on = true;
                ui.add_enabled(false, egui::Checkbox::new(&mut on, &r.name));
                caption(ui, crate::tr!("déjà suivi", "already followed"));
            } else {
                ui.checkbox(
                    &mut r.picked,
                    RichText::new(&r.name)
                        .font(typo::text(typo::TEXT))
                        .color(palette::TEXT),
                );
            }
        });
    }
}

/// The folders added by hand, and the way to add one from anywhere: true when it is clicked.
fn other_folder(ui: &mut egui::Ui, w: &mut Wizard) -> bool {
    ui.add_space(4.0);
    kit::card(ui, |ui| {
        let pick = kit::setting_row(
            ui,
            crate::tr!("Un projet rangé ailleurs", "A project kept elsewhere"),
            Some(crate::tr!(
                "Choisissez son dossier, avec ou sans Git.",
                "Pick its folder, with or without Git."
            )),
            |ui| crate::app::projects::folder::browse_button(ui, false),
        );
        repo_rows(ui, &mut w.added);
        pick
    })
    .inner
}

/// The four teams: each one's colour, name, AI and skills.
fn teams_stage(ui: &mut egui::Ui, w: &mut Wizard, seen: &Seen) {
    let ais = seen.states.map(team_ais).unwrap_or_default();
    // Proposed by the app once the AIs are known.
    let Some(teams) = w.teams.as_mut() else {
        ui.add(egui::Spinner::new().size(16.0));
        return;
    };
    for t in teams.iter_mut() {
        ui.push_id(("first-run-team", t.id.clone()), |ui| {
            kit::card(ui, |ui| {
                ui.horizontal(|ui| {
                    kit::status_dot(ui, t.color, &t.name);
                    ui.label(
                        RichText::new(&t.name)
                            .font(typo::semibold(typo::CARD_TITLE))
                            .color(palette::TEXT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if seen.states.is_none() {
                            caption(ui, crate::tr!("recherche des IA…", "looking for the AIs…"));
                            return;
                        }
                        if ais.is_empty() {
                            caption(ui, crate::tr!("aucune IA installée", "no AI installed"));
                            return;
                        }
                        let shown = t.ai.map(Ai::label).unwrap_or("—");
                        egui::ComboBox::from_id_salt("ai")
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for a in &ais {
                                    ui.selectable_value(&mut t.ai, Some(*a), a.label());
                                }
                            });
                    });
                });
                if t.skills.is_empty() {
                    caption(
                        ui,
                        crate::tr!(
                            "Aucun skill de ce domaine sur cet ordinateur : Réglages › Skills en propose.",
                            "No skill of this domain on this computer: Settings › Skills offers some."
                        ),
                    );
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for (name, on) in t.skills.iter_mut() {
                            ui.checkbox(on, RichText::new(name.as_str()).font(typo::text(typo::CAPTION)));
                        }
                    });
                }
            });
        });
        ui.add_space(4.0);
    }
}

/// What the first run gives, one line per stage.
fn summary_stage(ui: &mut egui::Ui, w: &Wizard, seen: &Seen) {
    let plugged: Vec<&str> = seen
        .states
        .unwrap_or_default()
        .iter()
        .filter(|s| s.plugged && s.elsewhere.is_none())
        .map(|s| s.ai.label())
        .collect();
    let ais = if plugged.is_empty() {
        crate::tr!("aucune pour l'instant", "none for now").to_string()
    } else {
        plugged.join(", ")
    };
    let follow: Vec<&str> = w.to_follow().iter().map(|r| r.name.as_str()).collect();
    let repos = match follow.len() {
        0 => crate::tr!("aucun nouveau projet", "no new project").to_string(),
        1 => crate::trf!("1 nouveau projet : {}", "1 new project: {}", follow[0]),
        n => crate::trf!(
            "{n} nouveaux projets : {}",
            "{n} new projects: {}",
            follow.join(", ")
        ),
    };
    let teams: Vec<String> = w
        .teams
        .iter()
        .flatten()
        .map(|t| match t.ai {
            Some(a) => format!("{} · {}", t.name, a.label()),
            None => t.name.clone(),
        })
        .collect();
    let teams = if teams.is_empty() {
        "—".to_string()
    } else {
        teams.join(" — ")
    };
    kit::card(ui, |ui| {
        for (label, value) in [
            (crate::tr!("IA branchées", "AIs plugged in"), ais),
            (crate::tr!("Espace", "Space"), format!("« {} »", seen.space)),
            (crate::tr!("Dépôts", "Repositories"), repos),
            (crate::tr!("Équipes", "Teams"), teams),
        ] {
            kit::setting_row(ui, label, Some(&value), |_| {});
        }
    });
}

/// The small card left at the top while the window stands aside; true when the person asks
/// to bring it back.
pub(in crate::app) fn away_card(ctx: &egui::Context) -> bool {
    let screen = ctx.content_rect();
    let mut back = false;
    egui::Area::new(egui::Id::unique("first-run-away"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 12.0))
        .constrain_to(screen)
        .show(ctx, |ui| {
            kit::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0));
                    ui.label(
                        RichText::new(crate::tr!(
                            "Premier lancement en attente du terminal",
                            "First run waiting for the terminal"
                        ))
                        .font(typo::text(typo::TEXT))
                        .color(palette::TEXT),
                    );
                    back = kit::button(ui, crate::tr!("Reprendre", "Resume"), true).clicked();
                });
            });
        });
    back
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn state(ai: Ai, installed: bool, plugged: bool) -> AiState {
        AiState {
            ai,
            installed,
            plugged,
            elsewhere: None,
            install: None,
            account: None,
        }
    }

    #[test]
    fn the_repositories_are_the_git_folders_by_name() {
        let root = std::env::temp_dir().join(format!("orchestra-first-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (name, git) in [
            ("site", true),
            ("Blog", true),
            ("notes", false),
            (".cache", true),
        ] {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            if git {
                std::fs::create_dir_all(dir.join(".git")).unwrap();
            }
        }
        std::fs::write(root.join("file.txt"), "x").unwrap();
        let repos = repos_in(&root, &[root.join("site")]);
        let names: Vec<&str> = repos.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Blog", "site"]);
        assert!(!repos[0].followed && repos[1].followed);
        assert!(repos_in(&root.join("absent"), &[]).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn each_team_gets_the_first_ai_and_the_skills_of_its_domain() {
        let skills = [
            ("frontend-design", ""),
            ("security-audit", ""),
            ("tdd", ""),
            ("TDD", ""),
            ("brainstorming", ""),
        ]
        .map(|(n, d)| (n.to_string(), d.to_string()));
        let teams = propose_teams(&[Ai::Codex, Ai::ClaudeCode], &skills);
        let ids: Vec<&str> = teams.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["design", "dev", "tests", "security"]);
        assert!(teams.iter().all(|t| t.ai == Some(Ai::Codex)));
        let names =
            |i: usize| -> Vec<&str> { teams[i].skills.iter().map(|s| s.0.as_str()).collect() };
        assert_eq!(names(0), ["frontend-design"]);
        assert!(names(1).is_empty(), "a plan's skill isn't code");
        assert_eq!(names(2), ["tdd"], "one copy of a name");
        assert_eq!(names(3), ["security-audit"]);
        assert!(teams[0].skills[0].1, "proposed ticked");
        assert!(propose_teams(&[], &[]).iter().all(|t| t.ai.is_none()));
    }

    #[test]
    fn only_the_installed_session_ais_work_in_a_team() {
        let states = [
            state(Ai::ClaudeCode, true, true),
            state(Ai::Codex, false, false),
            state(Ai::Cursor, true, true),
            state(Ai::Vibe, true, false),
        ];
        assert_eq!(team_ais(&states), [Ai::ClaudeCode, Ai::Vibe]);
        // Proposed before the AIs were known, the teams get the first one once they are.
        let mut teams = propose_teams(&[], &[]);
        teams[1].ai = Some(Ai::Vibe);
        give_ais(&mut teams, &states);
        let ais: Vec<_> = teams.iter().map(|t| t.ai).collect();
        assert_eq!(
            ais,
            [
                Some(Ai::ClaudeCode),
                Some(Ai::Vibe),
                Some(Ai::ClaudeCode),
                Some(Ai::ClaudeCode)
            ]
        );
    }

    #[test]
    fn the_teams_chosen_go_to_the_space() {
        let mut space = crate::teams::defaults();
        space[0].members = vec![
            crate::model::TeamMember {
                person: "cle".into(),
                ..Default::default()
            },
            crate::model::TeamMember {
                ai: "claude-code".into(),
                account: "pro".into(),
                ..Default::default()
            },
        ];
        space.push(crate::model::Team {
            id: "data".into(),
            name: "Données".into(),
            rank: 4,
            ..Default::default()
        });
        let mut drafts = propose_teams(&[Ai::ClaudeCode], &[("tdd".into(), String::new())]);
        drafts[2].skills.push(("brainstorming".into(), false));
        drafts[3].ai = Some(Ai::Codex);
        drafts[1].ai = None;
        let out = chosen_teams(&drafts, &space);
        assert_eq!(out.len(), 5, "the space's other team stays");
        assert_eq!(out[4], space[4]);
        // Design: its person stays, its AI keeps its account.
        assert_eq!(out[0].members.len(), 2);
        assert_eq!(out[0].members[0].person, "cle");
        assert_eq!(out[0].members[1].account, "pro");
        assert!(out[1].members.is_empty(), "no AI chosen: none given");
        assert_eq!(out[2].skills, ["tdd"], "only the ticked skills");
        assert_eq!(out[3].members[0].ai, "codex");
        // A team proposed that the space doesn't have is added, with its colour.
        let out = chosen_teams(&drafts[..1], &[]);
        assert_eq!(out[0].id, "design");
        assert_eq!(out[0].color, space[0].color);
    }

    #[test]
    fn only_the_new_repositories_ticked_are_followed() {
        let repo = |name: &str, followed, picked| Repo {
            name: name.into(),
            folder: PathBuf::from(name),
            followed,
            picked,
        };
        let w = Wizard {
            repos: Some(vec![
                repo("a", false, true),
                repo("b", true, true),
                repo("c", false, false),
            ]),
            ..Default::default()
        };
        let names: Vec<&str> = w.to_follow().iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["a"]);
    }

    type S = (Wizard, Option<Ask>);

    fn harness(size: [f32; 2], states: &'static [AiState]) -> Harness<'static, S> {
        Harness::builder().with_size(size).build_ui_state(
            move |ui, (w, ask): &mut S| {
                crate::app::setup_fonts(ui.ctx());
                let seen = Seen {
                    states: Some(states),
                    busy: None,
                    installing: None,
                    space: "Mon espace",
                    shared: false,
                    code_dir: "~/Code",
                };
                let mut acts = AiActs::default();
                if let Some(a) = window(ui.ctx(), w, &seen, &mut acts) {
                    *ask = Some(a);
                }
            },
            (Wizard::default(), None),
        )
    }

    /// A click, then a third of a second: the next click isn't taken for a double one.
    fn click(h: &mut Harness<'static, S>, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(24);
    }

    fn states() -> &'static [AiState] {
        Box::leak(Box::new([
            state(Ai::ClaudeCode, true, true),
            state(Ai::Codex, true, false),
        ]))
    }

    /// « Continuer » goes through the five stages, « Précédent » comes back, and the last
    /// one's button starts.
    #[test]
    fn the_five_stages_follow_each_other() {
        let mut h = harness([1000.0, 800.0], states());
        // The window finds its place in its first frames: a click before that would miss.
        h.run_steps(8);
        h.get_by_label(crate::tr!("Branchez vos IA", "Plug in your AIs"));
        h.get_by_label(crate::tr!("Étape 1 sur 5", "Step 1 of 5"));
        assert!(h.query_by_label(crate::tr!("Précédent", "Back")).is_none());
        // Codex is installed, not plugged in: its line offers to plug it.
        h.get_by_label(crate::tr!("Brancher", "Plug in"));
        for title in [
            crate::tr!("Votre espace", "Your space"),
            crate::tr!("Les dépôts à suivre", "The repositories to follow"),
            crate::tr!("Vos quatre équipes", "Your four teams"),
            crate::tr!("Tout est prêt", "All set"),
        ] {
            click(&mut h, crate::tr!("Continuer", "Continue"));
            h.get_by_label(title);
        }
        h.get_by_label(crate::tr!("Étape 5 sur 5", "Step 5 of 5"));
        click(&mut h, crate::tr!("Précédent", "Back"));
        assert_eq!(h.state().0.stage, Stage::Teams);
        click(&mut h, crate::tr!("Continuer", "Continue"));
        click(&mut h, crate::tr!("Commencer", "Start"));
        assert_eq!(h.state().1, Some(Ask::Finish));
    }

    #[test]
    fn the_space_stage_opens_the_space_windows() {
        let mut h = harness([1000.0, 800.0], states());
        h.state_mut().0.stage = Stage::Space;
        h.run_steps(3);
        h.get_by_label(crate::tr!("Espace « Mon espace »", "Space « Mon espace »"));
        click(&mut h, crate::tr!("Rejoindre…", "Join…"));
        assert_eq!(h.state().1, Some(Ask::JoinSpace));
        click(&mut h, crate::tr!("Créer…", "Make…"));
        assert_eq!(h.state().1, Some(Ask::NewSpace));
    }

    #[test]
    fn a_repository_is_ticked_and_the_summary_counts_it() {
        let mut h = harness([1000.0, 800.0], states());
        let repo = |name: &str, followed| Repo {
            name: name.into(),
            folder: PathBuf::from(name),
            followed,
            picked: false,
        };
        h.state_mut().0.stage = Stage::Repos;
        h.state_mut().0.repos = Some(vec![repo("site", false), repo("blog", true)]);
        h.run_steps(3);
        h.get_by_label(crate::tr!("déjà suivi", "already followed"));
        click(&mut h, crate::tr!("Tout cocher", "Tick all"));
        assert!(h.state().0.repos.as_ref().unwrap()[0].picked);
        h.state_mut().0.stage = Stage::Summary;
        h.run_steps(3);
        h.get_by_label_contains(crate::tr!("1 nouveau projet : site", "1 new project: site"));
    }

    /// A folder from anywhere is added ticked, once; one of the list is ticked there.
    #[test]
    fn a_folder_kept_elsewhere_is_followed_too() {
        let mut h = harness([1000.0, 800.0], states());
        h.state_mut().0.stage = Stage::Repos;
        h.state_mut().0.repos = Some(vec![]);
        h.run_steps(8);
        click(&mut h, crate::tr!("Parcourir…", "Browse…"));
        assert_eq!(h.state().1, Some(Ask::Browse));
        let w = &mut h.state_mut().0;
        w.repos = Some(vec![Repo {
            name: "site".into(),
            folder: "/code/site".into(),
            followed: false,
            picked: false,
        }]);
        for (dir, followed) in [
            ("/code/site", false),
            ("/docs/cours", false),
            ("/docs/cours", false),
            ("/docs/suivi", true),
        ] {
            w.add_folder(dir.into(), followed);
        }
        let names: Vec<&str> = w.to_follow().iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["site", "cours"]);
        assert_eq!(w.added.len(), 2);
        h.run_steps(3);
        h.get_by_label("cours");
        h.get_by_label(crate::tr!("déjà suivi", "already followed"));
    }

    /// On the smallest window, the buttons stay in sight under the scrolled stage.
    #[test]
    fn the_buttons_stay_in_sight_on_a_small_window() {
        use crate::model::original::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
        let size = [MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT];
        let mut h = harness(size, states());
        h.run_steps(3);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        for label in [
            crate::tr!("Continuer", "Continue"),
            crate::tr!("Plus tard", "Later"),
        ] {
            let r = h.get_by_label(label).rect();
            assert!(screen.contains_rect(r), "{label}: {r:?}");
        }
        click(&mut h, crate::tr!("Plus tard", "Later"));
        assert_eq!(h.state().1, Some(Ask::Later));
    }
}
