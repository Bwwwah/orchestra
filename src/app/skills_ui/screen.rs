//! Settings › IA › Skills: the search (`search`), then one project at a time, who chooses
//! its skills (`auto`), the skills as cards, each with its switch and its state, those switched
//! off last, then the settings of the screen. What a skill asks or says (its details, a danger
//! to confirm, a new version, its deletion) shows in a window.

use super::*;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit;
use crate::app::parts::kit::menu::{self, Item, Menu};
use crate::app::style::{palette, typo};
use crate::skills::Origin;
use crate::skills::loads::Load;
use crate::skills::overlap::Active;
use crate::skills::picker::Picker;
use std::collections::HashMap;
use std::path::PathBuf;

/// Room on each side: the settings' cross (`settings::close_rect`) is over the right one.
const PAD: f32 = 44.0;
/// Above the title, as on the settings' other pages: clear of the cross.
const TOP: f32 = 40.0;
const MAX_W: f32 = 1160.0;
const GAP: f32 = 12.0;
/// A card's least width: two side by side when there is room for both.
const CARD_MIN_W: f32 = 380.0;
/// Under this width, « Ajouter depuis un dossier » goes under the title.
const HEAD_ONE_ROW_W: f32 = 560.0;
const PROJECT_H: f32 = 40.0;
const SWITCH: egui::Vec2 = egui::vec2(38.0, 22.0);
/// From a card's left to its words, after its switch.
const INDENT: f32 = SWITCH.x + 12.0;
/// The size of a card's state line.
const STATE: f32 = 12.5;

/// What a skill of Orchestra adds to its card.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ours {
    new_version: bool,
    /// Read by an AI working alone: by a former consent, or in the project shown (`mark_alone`).
    autonomous: bool,
    /// The person said no to that, in the project shown or by a former refusal.
    refused: bool,
    /// What the person answered for all projects at once, with the box there was before each
    /// project had its own answers: a consent, which gives its tools too, or a refusal.
    former: Option<bool>,
    /// Its security check found a danger.
    danger: bool,
}

/// A skill on the screen.
#[derive(Clone, Debug, Default, PartialEq)]
struct Card {
    /// Its folder in Orchestra, or its first copy in an AI's folder.
    dir: PathBuf,
    name: String,
    /// What it does, in one sentence.
    says: String,
    /// The teams whose AIs use it.
    teams: Vec<(String, Color32)>,
    /// Its uses this month, then in all the sessions read; None: they aren't read.
    uses: Option<(u32, u32)>,
    /// The AIs read it in the project shown; without a project, in all of them.
    on: bool,
    /// Switched on for all projects.
    everywhere: bool,
    /// Why it is of no use in the project shown, in one sentence.
    useless: Option<String>,
    /// None: an AI reads it from its own folder, Orchestra only shows it.
    ours: Option<Ours>,
}

/// A project's button.
#[derive(Clone, Debug, PartialEq)]
struct Choice {
    id: String,
    title: String,
    active: usize,
}

/// What the screen shows.
#[derive(Clone, Debug, Default, PartialEq)]
struct Page {
    /// The projects whose folder is on this computer.
    projects: Vec<Choice>,
    /// The one shown, by its id; None without any: the skills on for all projects.
    chosen: Option<String>,
    /// Those switched off come last.
    skills: Vec<Card>,
    /// The names of the skills that come with the AIs or the Claude account.
    provided: Vec<String>,
    /// The recurring lessons waiting for an answer.
    lessons: usize,
    /// What there is to tidy up; None without a project.
    tidy: Option<clean::Tidy>,
    /// « Suggestions pour ce projet »; None without a project.
    suggestions: Option<suggestions::Card>,
    /// « 1 skill attend ton accord », and those refused, in the project shown.
    consents: Vec<crate::skills::consent::Card>,
    /// « Refaire ce tri chaque mois »: the day of the next sort (days since 1970); None: off.
    next_sort: Option<i64>,
    /// Who chooses the skills of the project shown; None without a project.
    who: Option<auto::Who>,
    /// What the search found, shown in place of the skills once something is typed.
    search: search::Shown,
    /// What was just added, from there or from the suggestions, to be undone.
    gained: Option<String>,
    /// The skills just switched off here, to be undone, and whether it is said for the first
    /// time.
    switched_off: Option<(String, bool)>,
    /// The skill just deleted, to be undone.
    deleted: Option<String>,
    /// Who brings those of `provided`: an AI, the Claude account.
    provided_by: Vec<Origin>,
}

/// What the person asked for.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Project(String),
    /// « Ajouter depuis un dossier ».
    Folder,
    Lessons,
    /// The skill's window.
    Detail(PathBuf),
    /// On for the project shown only.
    Here(PathBuf),
    /// On (true) or off for all projects.
    Everywhere(PathBuf, bool),
    /// Takes back the former answer for all projects (`Ours::former`).
    Forget(PathBuf),
    Update(PathBuf),
    Delete(PathBuf),
    /// « Annuler » after a deletion.
    Undelete,
    /// Off for the project shown only, one or all the useless ones, or « Annuler » after that.
    Clean(clean::Asked),
    /// On « Suggestions pour ce projet », or « Annuler » after an addition.
    Suggestion(suggestions::Asked),
    /// « Autoriser » (true) or « Non » on one of `Page::consents`.
    Consent(usize, bool),
    /// « Refaire ce tri chaque mois », ticked or not.
    Monthly(bool),
    /// « Automatique » or « Manuel », for the project shown.
    Picker(Picker),
    /// In the search.
    Search(search::Asked),
}

/// What the screen leaves its caller to draw, where it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// The skills of the folder chosen, to check before they are added.
    Folder,
    /// The new versions there are.
    Versions,
}

/// The first sentence of `text`, on one line.
fn first_sentence(text: &str) -> String {
    let one = cut_chars(text, 220);
    match one.find(". ") {
        Some(i) => one[..=i].to_string(),
        None => one,
    }
}

/// How many times each skill (by its name in lower case) was used in the sessions of a project:
/// (in `month`, « 2026-12 », in all of them). A project's sessions work in one of its
/// `folders`, its own and Orchestra's copies of it; no folder: every session. A session counts
/// for the month of its last activity. `loads`: those read through Orchestra, by the
/// autonomous sessions, which `sessions` doesn't count.
fn tally(
    sessions: &[crate::sessions::SessionInfo],
    loads: &[Load],
    folders: &[PathBuf],
    month: &str,
) -> HashMap<String, (u32, u32)> {
    let mut out: HashMap<String, (u32, u32)> = HashMap::new();
    let mut add = |name: &str, n: u32, at: u64| {
        let e = out.entry(name.to_lowercase()).or_default();
        e.0 += if crate::dates::local_day(at).starts_with(month) { n } else { 0 };
        e.1 += n;
    };
    let here = |cwd: &str| folders.is_empty() || within(cwd, folders);
    for s in sessions.iter().filter(|s| !s.skills.is_empty() && here(&s.cwd)) {
        for (name, n) in &s.skills {
            add(name, *n, s.last_activity);
        }
    }
    for l in loads.iter().filter(|l| here(&l.copy)) {
        add(&l.skill, 1, l.at_ms);
    }
    out
}

/// Whether a session working in `cwd` works in one of `folders`.
fn within(cwd: &str, folders: &[PathBuf]) -> bool {
    let cwd = std::path::Path::new(cwd);
    folders.iter().any(|f| cwd.starts_with(f))
}

/// The uses of the skill known by `names` in a `tally`.
fn uses_of(tally: &HashMap<String, (u32, u32)>, names: &[String]) -> (u32, u32) {
    let mut keys: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    keys.sort();
    keys.dedup();
    keys.iter()
        .filter_map(|k| tally.get(k))
        .fold((0, 0), |sum, n| (sum.0 + n.0, sum.1 + n.1))
}

/// Where the sessions of the project `id` work: its `folder`, and the copies its autonomous
/// sessions (`runs`) worked in.
pub(super) fn work_folders(
    folder: &std::path::Path,
    runs: &[crate::model::RunRecord],
    id: &str,
) -> Vec<PathBuf> {
    let copies = runs.iter().filter(|r| r.project == id);
    let copies = copies.map(|r| PathBuf::from(&r.worktree));
    std::iter::once(folder.to_path_buf())
        .chain(copies)
        .filter(|f| !f.as_os_str().is_empty())
        .collect()
}

/// How many times a skill known by some names was used in the sessions working in `folders`.
/// None: no such session was read, so nothing can be said to be unused there.
pub(super) fn uses_in(
    sessions: &[crate::sessions::SessionInfo],
    loads: &[Load],
    folders: &[PathBuf],
) -> Option<impl Fn(&[String]) -> u32 + use<>> {
    let some = sessions.iter().any(|s| within(&s.cwd, folders));
    let tally = some.then(|| tally(sessions, loads, folders, ""))?;
    Some(move |names: &[String]| uses_of(&tally, names).1)
}

/// « 14 fois ce mois-ci ».
fn uses_label((month, ever): (u32, u32)) -> String {
    match (month, ever) {
        (_, 0) => crate::tr!("jamais utilisé", "never used").into(),
        (0, _) => crate::tr!("pas utilisé ce mois-ci", "not used this month").into(),
        (1, _) => crate::tr!("1 fois ce mois-ci", "once this month").into(),
        (n, _) => crate::trf!("{n} fois ce mois-ci", "{n} times this month"),
    }
}

/// « 14 fois ce mois-ci · actif ici », or in orange why the skill is of no use in place of its
/// uses. On, it serves with the person as when the AI works alone: only what differs is said.
/// `project`: one is shown.
fn state_line(c: &Card, project: bool) -> (String, Color32) {
    let mut said = Vec::new();
    match (&c.useless, c.uses) {
        (Some(why), _) => said.push(why.trim_end_matches('.').to_string()),
        // Never used and switched off: nothing to say.
        (None, Some(uses)) if c.on || uses.1 > 0 => said.push(uses_label(uses)),
        _ => {}
    }
    let place = match (c.on, c.everywhere) {
        (true, true) => crate::tr!("actif partout", "active everywhere"),
        (true, false) => crate::tr!("actif ici", "active here"),
        (false, _) if project => crate::tr!("éteint ici", "switched off here"),
        (false, _) => crate::tr!("éteint", "switched off"),
    };
    said.push(place.into());
    let alone = match (c.on, c.ours) {
        // A former consent holds in every project, switched on there or not.
        (false, Some(o)) if o.autonomous => crate::tr!(
            "encore lu quand l'IA est seule",
            "still read when the AI is alone"
        ),
        // An AI's own skill: Orchestra doesn't give it to its sessions.
        (true, None) => crate::tr!("seulement avec toi", "only with you"),
        (true, Some(o)) if o.danger => {
            crate::tr!("jamais quand l'IA est seule", "never when the AI is alone")
        }
        (true, Some(o)) if o.refused => {
            crate::tr!("refusé quand l'IA est seule", "refused when the AI is alone")
        }
        (true, Some(o)) if !o.autonomous && project => crate::tr!(
            "attend ton accord quand l'IA est seule",
            "waits for your consent when the AI is alone"
        ),
        _ => "",
    };
    if !alone.is_empty() {
        said.push(alone.into());
    }
    let ink = match c.useless {
        Some(_) => palette::BLOCKED,
        None => palette::TEXT_FAINT,
    };
    (said.join(" · "), ink)
}

/// The names a skill goes by: its own and those of its folders.
pub(super) fn names_of(name: &str, dirs: &[PathBuf]) -> Vec<String> {
    let folders = dirs.iter().filter_map(|d| d.file_name());
    let mut out = vec![name.to_string()];
    out.extend(folders.map(|f| f.to_string_lossy().into_owned()));
    out
}

/// The teams of `teams` that use a skill known by `names`.
pub(super) fn teams_of(teams: &[crate::model::Team], names: &[String]) -> Vec<(String, Color32)> {
    let uses = |t: &&crate::model::Team| {
        let mut skills = t.skills.iter();
        skills.any(|s| names.iter().any(|n| n.eq_ignore_ascii_case(s)))
    };
    let of = teams.iter().filter(uses).map(NavTeam::of);
    of.map(|t| (t.name, t.color)).collect()
}

/// The card of the skill of Orchestra `a`, read (`on`) or not in the project shown.
fn our_card(
    s: &SkillAdd,
    a: &crate::skills::github::Added,
    on: bool,
    teams: &[crate::model::Team],
    tally: Option<&HashMap<String, (u32, u32)>>,
) -> Card {
    use crate::skills::autonomous;
    let names = names_of(&a.fetched.name, std::slice::from_ref(&a.dir));
    let scan = a.fetched.scan.as_ref();
    let validated = autonomous::validated_as_listed(&a.fetched);
    let declined = autonomous::declined(&a.fetched);
    Card {
        dir: a.dir.clone(),
        name: a.fetched.name.clone(),
        says: match plain_summary(a) {
            Some(said) => said.to_string(),
            None => first_sentence(&a.description),
        },
        teams: teams_of(teams, &names),
        uses: tally.map(|t| uses_of(t, &names)),
        on,
        everywhere: s.spots.get(&a.dir).is_some_and(|sp| any_on(sp)),
        useless: None,
        ours: Some(Ours {
            new_version: has_new_version(s, &a.dir),
            autonomous: validated,
            refused: declined,
            former: (validated || declined).then_some(validated),
            danger: scan.is_some_and(|r| r.verdict() == crate::skills::scan::Verdict::Danger),
        }),
    }
}

/// Marks the skills on in the project of `open` that its autonomous sessions use without a former
/// consent (those safe enough on « Automatique », those the person allowed there), and those the
/// person refused there.
fn mark_alone(
    cards: &mut [Card],
    added: &[crate::skills::github::Added],
    open: &crate::skills::autonomous::Open,
) {
    for c in cards.iter_mut().filter(|c| c.on) {
        let Some(a) = added.iter().find(|a| a.dir == c.dir) else {
            continue;
        };
        if let Some(o) = &mut c.ours {
            o.autonomous |= open.accepts(&a.fetched);
            o.refused |= !o.autonomous && open.said().refuses(&a.fetched);
        }
    }
}

/// The skills of the project `id` (empty: those of all projects), those switched off last, then
/// the names of those that come with the AIs. By name.
fn cards(
    s: &SkillAdd,
    installed: &[crate::skills::Skill],
    id: &str,
    teams: &[crate::model::Team],
    tally: Option<&HashMap<String, (u32, u32)>>,
) -> (Vec<Card>, Vec<String>) {
    let active = active_skills(s, installed, id);
    let is_on = |dir: &PathBuf| active.iter().any(|k| k.paths.contains(dir));
    let ours = s.added.iter();
    let ours = ours.map(|a| our_card(s, a, is_on(&a.dir), teams, tally));
    let mut out: Vec<Card> = ours.collect();
    let theirs = |k: &&Active| !s.added.iter().any(|a| k.paths.contains(&a.dir));
    let mut provided = Vec::new();
    for k in active.iter().filter(theirs) {
        if !k.chosen {
            provided.push(k.name.clone());
            continue;
        }
        let names = names_of(&k.name, &k.paths);
        let mut copies = installed.iter().filter(|i| {
            let mut paths = i.paths.iter();
            paths.any(|p| k.paths.contains(p))
        });
        out.push(Card {
            dir: k.paths.first().cloned().unwrap_or_default(),
            name: k.name.clone(),
            says: first_sentence(&k.description),
            teams: teams_of(teams, &names),
            uses: tally.map(|t| uses_of(t, &names)),
            on: true,
            everywhere: copies.any(|i| i.scope == crate::skills::Scope::Global),
            useless: None,
            ours: None,
        });
    }
    out.sort_by_key(|c| (!c.on, c.name.to_lowercase()));
    provided.sort_by_key(|n| n.to_lowercase());
    (out, provided)
}

/// The number of columns of `width`, and the width of each.
fn grid(width: f32) -> (usize, f32) {
    if width >= 2.0 * CARD_MIN_W + GAP {
        (2, (width - GAP) / 2.0)
    } else {
        (1, width)
    }
}

fn faint(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .font(typo::text(typo::CAPTION))
        .color(palette::TEXT_FAINT)
}

/// The title, what a skill is, and « Ajouter depuis un dossier » on the right.
fn head(ui: &mut egui::Ui) -> bool {
    let title = RichText::new("Skills")
        .font(typo::title(typo::SCREEN_TITLE))
        .color(palette::TEXT);
    let add = crate::tr!("Ajouter depuis un dossier", "Add from a folder");
    let one_row = ui.available_width() >= HEAD_ONE_ROW_W;
    let mut asked = false;
    ui.horizontal(|ui| {
        ui.label(title);
        if one_row {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                asked = kit::button(ui, add, false).clicked();
            });
        }
    });
    let said = RichText::new(crate::tr!(
        "Un skill est une fiche que tes IA lisent pour mieux faire un travail précis.",
        "A skill is a sheet your AIs read to do a precise job better."
    ));
    ui.add(
        egui::Label::new(
            said.font(typo::text(typo::TEXT))
                .color(palette::TEXT_SECOND),
        )
        .wrap(),
    );
    if !one_row {
        asked = kit::button(ui, add, false).clicked();
    }
    asked
}

/// A project's button: its title and how many skills are active in it.
fn project_button(ui: &mut egui::Ui, c: &Choice, on: bool) -> egui::Response {
    let ink = if on {
        palette::TEXT
    } else {
        palette::TEXT_SECOND
    };
    let count_ink = if on {
        palette::ACCENT_LIGHT
    } else {
        palette::TEXT_FAINT
    };
    let p = ui.painter();
    let title = p.layout_no_wrap(cut_chars(&c.title, 32), typo::medium(typo::TEXT), ink);
    let count = p.layout_no_wrap(c.active.to_string(), typo::semibold(12.0), count_ink);
    let size = egui::vec2(title.size().x + 8.0 + count.size().x + 28.0, PROJECT_H);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let (fill, border) = if on {
        (palette::ACCENT_FILL, palette::ACCENT)
    } else if resp.hovered() {
        (palette::CARD_HOVER, palette::BUTTON_BORDER)
    } else {
        (palette::BUTTON, palette::BUTTON_BORDER)
    };
    let p = ui.painter();
    let line = egui::Stroke::new(1.0, border);
    p.rect(rect, 10.0, fill, line, egui::StrokeKind::Inside);
    let at = |x: f32, g: &egui::Galley| egui::pos2(x, rect.center().y - g.size().y / 2.0);
    let left = rect.left() + 14.0;
    let after = left + title.size().x + 8.0;
    p.galley(at(left, &title), title, ink);
    p.galley(at(after, &count), count, count_ink);
    let name = match c.active {
        1 => crate::trf!("{}, 1 skill actif", "{}, 1 active skill", c.title),
        n => crate::trf!("{}, {n} skills actifs", "{}, {n} active skills", c.title),
    };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A team that uses the skill, or a word on it, in its colour.
fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(text.into(), typo::semibold(11.0), color);
    let size = egui::vec2(g.size().x + 14.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, color.gamma_multiply(0.16));
    p.galley(rect.center() - g.size() / 2.0, g, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    resp
}

/// The menu « ⋯ » of a skill.
fn menu(btn: &egui::Response, c: &Card) -> Option<Asked> {
    menu::show(btn, |m| menu_rows(m, c)).and_then(|r| r.inner)
}

fn menu_rows(m: &mut Menu, c: &Card) -> Option<Asked> {
    let mut asked = None;
    let dir = || c.dir.clone();
    let see = Item::new(crate::tr!("Voir ce qu'il fait", "See what it does"));
    if m.item(see.icon(icons::Icon::Page)) {
        asked = Some(Asked::Detail(dir()));
    }
    let days = crate::trf!(
        "Reste {} jours dans la corbeille.",
        "Stays {} days in the trash.",
        crate::trash::KEEP_DAYS
    );
    let delete = Item::new(crate::tr!("Supprimer", "Delete")).help(&days);
    let delete = delete.icon(icons::Icon::Trash).danger();
    let Some(o) = c.ours else {
        m.separator();
        if m.item(delete) {
            asked = Some(Asked::Delete(dir()));
        }
        return asked;
    };
    let update = Item::new(crate::tr!("Mettre à jour…", "Update…")).icon(icons::Icon::Download);
    if o.new_version && m.item(update) {
        asked = Some(Asked::Update(dir()));
    }
    m.separator();
    let all = crate::tr!("Actif dans tous les projets", "Active in all projects");
    let mut now = c.everywhere;
    // Switched, the skill may change place on the screen, or ask to confirm: the menu closes.
    if m.check(Item::new(all), &mut now) {
        asked = Some(Asked::Everywhere(dir(), now));
        m.close();
    }
    if let Some(yes) = o.former {
        let (label, help) = if yes {
            (
                crate::tr!("Retirer l'accord d'avant", "Take back the former consent"),
                crate::tr!(
                    "Tu l'avais autorisé dans tous tes projets, avec ses outils, quand une IA travaille seule. Ensuite, chaque projet suivra son réglage.",
                    "You had allowed it in all your projects, with its tools, when an AI works alone. After that, each project will follow its setting."
                ),
            )
        } else {
            (
                crate::tr!("Lever le refus d'avant", "Lift the former refusal"),
                crate::tr!(
                    "Tu l'avais refusé dans tous tes projets quand une IA travaille seule. Ensuite, chaque projet suivra son réglage.",
                    "You had refused it in all your projects when an AI works alone. After that, each project will follow its setting."
                ),
            )
        };
        if m.item(Item::new(label).help(help)) {
            asked = Some(Asked::Forget(dir()));
        }
    }
    m.separator();
    if m.item(delete) {
        asked = Some(Asked::Delete(dir()));
    }
    asked
}

/// The switch of a skill, greyed for one Orchestra can't switch; whether it was clicked.
/// `project`: one is shown.
fn switch(ui: &mut egui::Ui, c: &Card, project: bool) -> bool {
    let enabled = c.ours.is_some();
    // Greyed, a click on it opens the card, as beside it.
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(SWITCH, sense);
    let name = if project {
        crate::trf!("Activer « {} » ici", "Switch « {} » on here", c.name)
    } else {
        crate::trf!(
            "Activer « {} » partout",
            "Switch « {} » on everywhere",
            c.name
        )
    };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, enabled, c.on, &name));
    let (track, knob) = match (enabled, c.on) {
        (true, true) => (palette::ACCENT, Color32::WHITE),
        (true, false) => (palette::MENU_BORDER, palette::TEXT_SECOND),
        (false, _) => (palette::RAISED, palette::TEXT_FAINT),
    };
    let p = ui.painter();
    let round = rect.height() / 2.0;
    p.rect_filled(rect, round, track);
    if resp.has_focus() {
        let ring = egui::Stroke::new(1.5, palette::ACCENT_LIGHT);
        p.rect_stroke(rect, round, ring, egui::StrokeKind::Outside);
    }
    let x = if c.on {
        rect.right() - round
    } else {
        rect.left() + round
    };
    p.circle_filled(egui::pos2(x, rect.center().y), round - 3.0, knob);
    if !enabled {
        resp.on_hover_text(crate::tr!(
            "Une IA le lit dans son propre dossier : Orchestra le montre sans pouvoir l'éteindre. Pour l'enlever, choisis « Supprimer » dans son menu.",
            "An AI reads it from its own folder: Orchestra shows it but can't switch it off. To remove it, choose « Delete » in its menu."
        ));
        return false;
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// What the switch of `c` asks for.
fn switched(c: &Card, project: bool) -> Asked {
    let dir = c.dir.clone();
    match (project, c.on) {
        (true, true) => Asked::Clean(clean::Asked::Off(vec![dir])),
        (true, false) => Asked::Here(dir),
        (false, on) => Asked::Everywhere(dir, !on),
    }
}

/// The `state_line` of `c`, on as many lines as `width` asks for.
fn state_galley(
    ui: &egui::Ui,
    c: &Card,
    project: bool,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let (said, ink) = state_line(c, project);
    ui.painter().layout(said, typo::text(STATE), ink, width)
}

/// The width of the words of a card as wide as `w`, under its name.
fn words_width(w: f32) -> f32 {
    w - 2.0 * (f32::from(kit::CARD_PAD) + 1.0) - INDENT
}

/// A skill's card: its switch, its name, its teams and « ⋯ », what it does, then its state, as
/// high as `state_h`. A click elsewhere opens its window.
fn card_ui(ui: &mut egui::Ui, c: &Card, project: bool, state_h: f32) -> Option<Asked> {
    let mut asked = None;
    let state = state_galley(ui, c, project, words_width(ui.available_width()));
    let label = |text: RichText| egui::Label::new(text).selectable(false);
    let r = kit::card_button(ui, &c.name, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let more = icons::button(
                    ui,
                    icons::Icon::More,
                    24.0,
                    palette::TEXT_SECOND,
                    palette::RAISED,
                    &crate::trf!("Actions sur « {} »", "Actions on « {} »", c.name),
                );
                asked = menu(&more, c);
                for (team, color) in c.teams.iter().rev() {
                    pill(ui, team, *color);
                }
                if c.ours.is_some_and(|o| o.new_version) {
                    let said = crate::tr!("nouvelle version", "new version");
                    pill(ui, said, palette::ACCENT_LIGHT);
                }
                if c.ours.is_some_and(|o| o.danger) {
                    let said = crate::tr!("À confirmer", "To confirm");
                    pill(ui, said, palette::SENT_BACK).on_hover_text(crate::tr!(
                        "La vérification de sécurité a trouvé un danger dans ce skill : il te sera expliqué avant de l'activer.",
                        "The security check found a danger in this skill: it is explained to you before switching it on."
                    ));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = INDENT - SWITCH.x;
                    if switch(ui, c, project) {
                        asked = Some(switched(c, project));
                    }
                    let ink = if c.on {
                        palette::TEXT
                    } else {
                        palette::TEXT_SECOND
                    };
                    let name = RichText::new(&c.name).font(typo::semibold(15.0));
                    ui.add(label(name.color(ink)).truncate());
                });
            });
        });
        let under = egui::Frame::new().inner_margin(egui::Margin {
            left: INDENT as i8,
            ..Default::default()
        });
        under.show(ui, |ui| {
            // Two lines whatever it says, so that the cards of a row are as high.
            let font = typo::text(13.0);
            let mut job = egui::text::LayoutJob::simple(
                c.says.clone(),
                font.clone(),
                palette::TEXT_SECOND,
                ui.available_width(),
            );
            job.wrap.max_rows = 2;
            let g = ui.painter().layout_job(job);
            let two = ui.fonts_mut(|f| f.row_height(&font)) * 2.0;
            let size = egui::vec2(ui.available_width(), two.max(g.size().y));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            ui.painter().galley(rect.min, g, palette::TEXT_SECOND);
            ui.vertical(|ui| {
                ui.set_min_height(state_h);
                let state = ui.add(egui::Label::new(state).selectable(false));
                if c.uses.is_some() {
                    state.on_hover_text(crate::trf!(
                        "Compté dans les sessions de Claude Code et de Codex de ce projet, sur cet ordinateur, des {} derniers jours.",
                        "Counted in this project's sessions of Claude Code and Codex, on this computer, over the last {} days.",
                        crate::sessions::MAX_AGE_DAYS
                    ));
                }
            });
        });
    });
    if asked.is_none() && r.response.clicked() {
        asked = Some(Asked::Detail(c.dir.clone()));
    }
    asked
}

/// `cards` in one or two columns.
fn card_grid(ui: &mut egui::Ui, cards: &[Card], project: bool) -> Option<Asked> {
    let (cols, w) = grid(ui.available_width());
    let mut asked = None;
    for row in cards.chunks(cols) {
        // The cards of a row are as high as the one whose state takes the most lines.
        let state = |c: &Card| state_galley(ui, c, project, words_width(w)).size().y;
        let state_h = row.iter().map(state).fold(0.0, f32::max);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for c in row {
                ui.push_id(&c.dir, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        asked = card_ui(ui, c, project, state_h).or(asked.take());
                    });
                });
            }
        });
        ui.add_space(GAP - ui.spacing().item_spacing.y);
    }
    asked
}

/// The title of the list, with « Éteindre les 2 inutiles » on the right (under it when the page
/// is narrow).
fn list_head(ui: &mut egui::Ui, page: &Page) -> Option<Asked> {
    let title = match page.chosen {
        Some(_) => crate::tr!("Skills de ce projet", "This project's skills"),
        None => crate::tr!("Skills de tous les projets", "Skills of all projects"),
    };
    let one_row = ui.available_width() >= HEAD_ONE_ROW_W;
    let off = |ui: &mut egui::Ui| page.tidy.as_ref().and_then(|t| clean::button(ui, t));
    let mut asked = None;
    ui.horizontal(|ui| {
        if one_row {
            // The title in the middle of the button's height.
            ui.set_min_height(kit::BUTTON_H);
        }
        section(ui, title);
        if one_row {
            let right = egui::Layout::right_to_left(egui::Align::Center);
            asked = ui.with_layout(right, off).inner;
        }
    });
    if !one_row {
        asked = off(ui);
    }
    asked.map(Asked::Clean)
}

/// « Qui choisit les skills dans … », for the project shown.
fn who_picks(ui: &mut egui::Ui, page: &Page) -> Option<Asked> {
    let id = page.chosen.as_ref()?;
    let project = page.projects.iter().find(|p| p.id == *id)?;
    let asked = auto::choice(ui, &project.title, page.who?);
    ui.add_space(8.0);
    asked.map(Asked::Picker)
}

/// « Réglages »: the monthly sort, the lessons and the comparison of the skills by an AI.
fn settings(ui: &mut egui::Ui, page: &Page) -> Option<Asked> {
    let mut asked = None;
    section(ui, crate::tr!("Réglages", "Settings"));
    if page.tidy.is_some() {
        asked = monthly::choice(ui, page.next_sort).map(Asked::Monthly);
        ui.add_space(4.0);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        let lessons = match page.lessons {
            0 => crate::tr!("Voir les leçons", "See the lessons").to_string(),
            n => crate::trf!("Voir les leçons ({n})", "See the lessons ({n})"),
        };
        if kit::button(ui, &lessons, false).clicked() {
            asked = Some(Asked::Lessons);
        }
        let compare = page.tidy.as_ref().map(|t| &t.compare);
        if compare.is_some_and(|c| clean::compare_button(ui, c)) {
            asked = Some(Asked::Clean(clean::Asked::Compare));
        }
    });
    asked
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(typo::title(typo::CARD_TITLE))
            .color(palette::TEXT),
    );
}

/// The skills `names` that come with the AIs or the Claude account (`by`), and where they are
/// taken away: not here, they would come back.
fn provided_line(ui: &mut egui::Ui, names: &[String], by: &[Origin]) {
    if names.is_empty() {
        return;
    }
    let some = joined(names, 6);
    let mut said = crate::trf!(
        "Fournis avec tes IA et toujours actifs : {some}.",
        "Shipped with your AIs and always active: {some}."
    );
    if by.contains(&Origin::Synced) {
        said += crate::tr!(
            " Ceux de ton compte Claude se retirent sur claude.ai, dans les réglages des skills.",
            " Those of your Claude account are taken away on claude.ai, in the skill settings."
        );
    }
    if by.contains(&Origin::BuiltIn) {
        said += crate::tr!(
            " Ceux de Codex se désactivent dans son fichier de réglages, ~/.codex/config.toml.",
            " Codex's are switched off in its settings file, ~/.codex/config.toml."
        );
    }
    ui.add(egui::Label::new(faint(said)).wrap())
        .on_hover_text(names.join(", "));
}

/// What the search for `query` gives: the skills the person has, then those of GitHub.
fn found(ui: &mut egui::Ui, page: &Page, query: &str) -> Option<Asked> {
    let mut asked = None;
    let project = page.chosen.is_some();
    let skills = page.skills.iter();
    let skills: Vec<Card> = skills
        .filter(|c| search::matches(query, &[&c.name, &c.says]))
        .cloned()
        .collect();
    let provided = page.provided.iter();
    let provided: Vec<String> = provided
        .filter(|n| search::matches(query, &[n]))
        .cloned()
        .collect();
    // A pack lists its own skills, those already there said so on their row.
    let mine = page.search.pack.is_none() && !page.search.address;
    if mine && !(skills.is_empty() && provided.is_empty()) {
        section(ui, crate::tr!("Tu l'as déjà", "You already have it"));
        asked = card_grid(ui, &skills, project).or(asked);
        provided_line(ui, &provided, &page.provided_by);
        ui.add_space(8.0);
    }
    match page.search.pack {
        Some(pack) => section(ui, &crate::trf!("Pack « {pack} »", "Pack « {pack} »")),
        None => section(ui, crate::tr!("Sur GitHub", "On GitHub")),
    }
    let title = |id: &String| page.projects.iter().find(|p| p.id == *id);
    let title = page.chosen.as_ref().and_then(title);
    let title = title.map(|p| p.title.as_str());
    let more = search::results(ui, &page.search, query, title);
    more.map(Asked::Search).or(asked)
}

/// Scrolls to what the screen just started to say (`said`, drawn at `shown`): the button that
/// was clicked may be far down the list. Once only, so that the person can scroll away.
fn reveal(shown: &egui::Response, said: &str, align: egui::Align) {
    let id = egui::Id::unique(("skills-said", said));
    let now = shown.ctx.cumulative_pass_nr();
    let last = shown.ctx.data_mut(|d| {
        let last = d.get_temp::<u64>(id);
        d.insert_temp(id, now);
        last
    });
    let new = last.is_none_or(|n| n + 1 < now);
    if new && !shown.ctx.content_rect().contains_rect(shown.rect) {
        shown.scroll_to_me(Some(align));
    }
}

/// The whole screen, centred; `part` draws what isn't its own. `query`: the text searched.
fn screen(
    ui: &mut egui::Ui,
    page: &Page,
    query: &mut String,
    mut part: impl FnMut(&mut egui::Ui, Part),
) -> Option<Asked> {
    let avail = ui.available_width();
    let margin = if avail < 600.0 { 16.0 } else { PAD };
    let width = (avail - 2.0 * margin).clamp(240.0, MAX_W);
    let mut asked = None;
    ui.add_space(TOP);
    ui.horizontal(|ui| {
        ui.add_space(((avail - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 8.0;
            if head(ui) {
                asked = Some(Asked::Folder);
            }
            ui.add_space(8.0);
            if search::field(ui, query) {
                asked = Some(Asked::Search(search::Asked::Again));
            }
            ui.add_space(8.0);
            if page.projects.is_empty() {
                let said = crate::tr!(
                    "Aucun projet n'a son dossier sur cet ordinateur : voici les skills actifs partout.",
                    "No project has its folder on this computer: here are the skills active everywhere."
                );
                ui.add(egui::Label::new(faint(said)).wrap());
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for c in &page.projects {
                        let on = page.chosen.as_ref() == Some(&c.id);
                        if project_button(ui, c, on).clicked() {
                            asked = Some(Asked::Project(c.id.clone()));
                        }
                    }
                });
            }
            ui.add_space(8.0);
            if let Some((name, asking)) = &page.search.explain {
                let shown = ui.scope(|ui| explain::panel(ui, name, asking, &tone(true)));
                reveal(&shown.response, name, egui::Align::TOP);
                if let Some(answer) = shown.inner {
                    asked = Some(Asked::Search(search::Asked::Answer(answer)));
                }
                ui.add_space(8.0);
            }
            part(ui, Part::Folder);
            if let Some(said) = &page.gained {
                let shown = ui.scope(|ui| kit::done_message(ui, said));
                reveal(&shown.response, said, egui::Align::Center);
                if shown.inner {
                    asked = Some(Asked::Suggestion(suggestions::Asked::Undo));
                }
                ui.add_space(8.0);
            }
            if let Some((said, fresh)) = &page.switched_off {
                let shown = ui.scope(|ui| kit::done_message(ui, said));
                // The switch may be far down the list, and its card just left for the end.
                if *fresh && !ui.clip_rect().contains_rect(shown.response.rect) {
                    shown.response.scroll_to_me(Some(egui::Align::Center));
                }
                if shown.inner {
                    asked = Some(Asked::Clean(clean::Asked::Undo));
                }
                ui.add_space(8.0);
            }
            if let Some(said) = &page.deleted {
                let shown = ui.scope(|ui| kit::done_message(ui, said));
                reveal(&shown.response, said, egui::Align::Center);
                if shown.inner {
                    asked = Some(Asked::Undelete);
                }
                ui.add_space(8.0);
            }
            if search::on(query) {
                asked = found(ui, page, query.trim()).or(asked.take());
                // Clear of the AI's bubble.
                ui.add_space(72.0);
                return;
            }
            asked = who_picks(ui, page).or(asked.take());
            let answered = consent::cards(ui, &page.consents);
            asked = answered.map(|(i, yes)| Asked::Consent(i, yes)).or(asked.take());
            if let Some(c) = &page.suggestions {
                let on_card = suggestions::card(ui, c).map(Asked::Suggestion);
                asked = on_card.or(asked.take());
                ui.add_space(8.0);
            }
            part(ui, Part::Versions);
            let project = page.chosen.is_some();
            asked = list_head(ui, page).or(asked.take());
            if let Some(t) = &page.tidy {
                clean::compared(ui, &t.compare);
            }
            if !page.skills.iter().any(|c| c.on) {
                kit::card(ui, |ui| {
                    let said = if project {
                        crate::tr!(
                            "Aucun skill n'est actif dans ce projet.",
                            "No skill is active in this project."
                        )
                    } else {
                        crate::tr!("Aucun skill n'est actif.", "No skill is active.")
                    };
                    ui.label(faint(said).font(typo::text(typo::TEXT)));
                });
            }
            asked = card_grid(ui, &page.skills, project).or(asked.take());
            provided_line(ui, &page.provided, &page.provided_by);
            ui.add_space(8.0);
            asked = settings(ui, page).or(asked.take());
            // Clear of the AI's bubble.
            ui.add_space(72.0);
        });
    });
    asked
}

impl NotesApp {
    /// Each frame the skills aren't shown (`settings_upkeep`): the lessons' window won't come
    /// back with them, and they will open on the project now on the screen, if one is.
    pub(in crate::app) fn skills_left(&mut self) {
        self.skill_add.lessons_open = false;
        if self.settings_shown() {
            return;
        }
        let on_screen = match self.view {
            View::Page => self.current.as_deref().and_then(|id| self.ws.project_of(id)),
            View::Browser => self.ws.page(self.browser_project()),
            View::Mockups => self.ws.page(self.mockups.project()),
            _ => None,
        };
        if let Some(p) = on_screen
            && self.skill_add.project.as_ref() != Some(&p.id)
        {
            self.skill_add.project = Some(p.id.clone());
        }
    }

    /// Opens the window of the skill in `dir`, its details shown.
    pub(super) fn skill_detail(&mut self, dir: PathBuf) {
        self.skill_add.open.insert(dir.clone());
        self.skill_add.detail = Some(dir);
    }

    /// Closes the window of a skill: what it asked and wasn't answered is let go.
    fn close_skill_detail(&mut self) {
        let s = &mut self.skill_add;
        let Some(dir) = s.detail.take() else { return };
        s.open.remove(&dir);
        s.confirm = None;
        s.switch_note = None;
        if s.from == AddFrom::Update(dir) && !s.busy {
            s.pending = None;
            s.note = None;
        }
    }

    /// Opens the window of the skill `name` on the screen Skills, for the project `id`: what it
    /// can run, and « Autoriser » when it waits for that there.
    pub(in crate::app) fn show_skill(&mut self, id: &str, name: &str) {
        self.show_skills_of(id);
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let mut added = self.skill_add.added.iter();
        let found = added.find(|a| a.fetched.name.eq_ignore_ascii_case(name));
        match found.map(|a| a.dir.clone()) {
            Some(dir) => self.skill_detail(dir),
            None => self.fail(crate::tr!(
                "Ce skill n'est plus dans Orchestra.",
                "This skill is no longer in Orchestra."
            )),
        }
    }

    /// The project shown: the one chosen or opened from (`skills_left`), else the last page's,
    /// else the last active.
    pub(super) fn skills_project(&self) -> Option<String> {
        let projects = &self.skill_add.projects;
        let there = |id: &String| projects.iter().any(|p| p.id == *id);
        let open = self.current.as_deref();
        let open = open.and_then(|id| Some(self.ws.project_of(id)?.id.clone()));
        let chosen = self.skill_add.project.clone().filter(there);
        chosen
            .or(open.filter(there))
            .or_else(|| Some(projects.first()?.id.clone()))
    }

    fn skills_page(&self, ctx: &egui::Context) -> Page {
        let s = &self.skill_add;
        let installed = self.skills_seen.as_ref().map_or(&[][..], |(_, k)| k);
        let chosen = self.skills_project();
        let id = chosen.as_deref().unwrap_or_default();
        let own = s.projects.iter().find(|p| p.id == id);
        let folders = own.map(|p| work_folders(&p.folder, &self.ws.runs, id));
        let folders = folders.unwrap_or_default();
        let today = crate::dates::local_day(crate::model::now_ms());
        let sessions = self.watcher.as_ref().map(|w| w.sessions());
        let loads = crate::skills::loads::all();
        let uses = sessions.as_ref().and_then(|all| uses_in(all, &loads, &folders));
        let tally = sessions.map(|all| tally(&all, &loads, &folders, &today[..7]));
        let (mut skills, provided) = cards(s, installed, id, &self.ws.teams, tally.as_ref());
        let uses = uses.as_ref().map(|f| f as &dyn Fn(&[String]) -> u32);
        let tidy = self.tidy(id, uses);
        for l in tidy.iter().flat_map(|t| &t.useless) {
            if let Some(c) = skills.iter_mut().find(|c| c.dir == l.dir) {
                c.useless = Some(l.why.clone());
            }
        }
        let who = self.who_picks(id);
        let auto = who.is_some_and(|w| w.now == crate::skills::picker::Picker::Auto);
        let (consents, open) = self.consents_shown(id);
        mark_alone(&mut skills, &s.added, &open);
        // On « Automatique », Orchestra adds what suits the project itself.
        let suggestions = self.suggestions_card(id).filter(|_| !auto);
        let projects = s
            .projects
            .iter()
            .map(|p| Choice {
                id: p.id.clone(),
                title: p.title.clone(),
                active: active_skills(s, installed, &p.id)
                    .iter()
                    .filter(|k| k.chosen)
                    .count(),
            })
            .collect();
        let lessons = self.lessons_to_keep(ctx);
        let gained = s.gained.as_ref().and_then(|g| g.said_for(id));
        let switched_off = s.cleaned.as_ref().and_then(|c| c.said_for(id));
        let brings = |o: &Origin| {
            let mut all = installed.iter();
            all.any(|k| k.origin == *o && provided.contains(&k.name))
        };
        let provided_by = [Origin::BuiltIn, Origin::Synced];
        let provided_by = provided_by.into_iter().filter(brings).collect();
        Page {
            projects,
            chosen,
            skills,
            provided,
            lessons: lessons.iter().filter(|k| k.answer.is_none()).count(),
            tidy,
            suggestions,
            consents,
            next_sort: monthly::next_shown(&self.ws.settings.skill_sort_since),
            who,
            search: s.search.shown(&s.added, s.busy || s.bringing.is_some()),
            gained,
            switched_off,
            deleted: self.deleted_said(),
            provided_by,
        }
    }

    /// The screen Skills, in all the room the settings' sections leave (`settings_content`).
    pub(in crate::app) fn skills_screen(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // Switching a skill on asked for a confirmation, here or elsewhere: in its window.
        let s = &self.skill_add;
        if s.reveal_confirm
            && let Some(dir) = s.confirm.as_ref().map(|c| c.dir.clone())
        {
            self.skill_detail(dir);
        }
        self.read_skills(&ctx);
        if self.skill_versions_due() {
            self.check_skill_versions(&ctx);
        }
        // The screen is dark whatever the theme; its windows follow it.
        let dark = ctx.theme() == egui::Theme::Dark;
        let (t, l) = (tone(dark), crate::app::settings::look(dark));
        let mut query = self.skill_add.search.text.clone();
        let shown = self.skills_project();
        self.read_for_clean(&ctx, shown.as_deref());
        self.look_for_suggestions(&ctx, shown.as_deref());
        self.look_at_consents(&ctx, shown.as_deref());
        let page = self.skills_page(&ctx);
        let asked = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("skills")
            .show(ui, |ui| {
                screen(ui, &page, &mut query, |ui, part| {
                    if part == Part::Folder {
                        self.skill_add_status(ui, &tone(true), &l, &AddFrom::Folder);
                        return;
                    }
                    // One new version is on its card; several are fetched together.
                    let s = &self.skill_add;
                    let new = s.added.iter().filter(|a| has_new_version(s, &a.dir));
                    if new.count() > 1 || s.from == AddFrom::UpdateAll {
                        self.skill_versions(ui, &tone(true), &l);
                    }
                })
            })
            .inner;
        self.skill_add.search.text = query;
        if let Some(c) = &mut self.skill_add.cleaned {
            c.fresh = false;
        }
        if let Some(asked) = asked {
            self.skills_asked(&ctx, asked, page.chosen);
        }
        self.skill_detail_window(&ctx, &t, &l);
        self.delete_window(&ctx, &t, &l);
        self.lessons_window(&ctx, &t, &l);
        self.skill_added_said();
    }

    /// Does what was `asked` on the screen, showing `project`.
    fn skills_asked(&mut self, ctx: &egui::Context, asked: Asked, project: Option<String>) {
        match asked {
            Asked::Project(id) => self.skill_add.project = Some(id),
            Asked::Folder => self.choose_skill_folder(ctx),
            Asked::Lessons => self.skill_add.lessons_open = true,
            Asked::Detail(dir) => self.skill_detail(dir),
            Asked::Here(dir) => {
                if let Some(id) = project {
                    self.switch_project_skill(&id, &dir, true);
                }
            }
            Asked::Everywhere(dir, on) => {
                let at = self.skill_add.added.iter().position(|a| a.dir == dir);
                if let Some(i) = at {
                    self.switch_skill(i, None, on, None);
                }
                if self.skill_add.confirm.is_some() {
                    self.skill_detail(dir);
                } else {
                    self.say_skill_switched();
                }
            }
            Asked::Forget(dir) => self.forget_former_answer(&dir),
            Asked::Update(dir) => {
                let at = self.skill_add.added.iter().position(|a| a.dir == dir);
                if let Some(i) = at.filter(|_| !self.skill_add.busy) {
                    self.update_skill(ctx, i);
                }
                self.skill_detail(dir);
            }
            Asked::Delete(dir) => self.delete_skill(&dir, project.as_deref().unwrap_or_default()),
            Asked::Undelete => self.undo_deleted(),
            Asked::Clean(asked) => {
                if let Some(id) = project {
                    self.clean_asked(ctx, &id, asked);
                }
            }
            // Without a project shown too: added for all of them.
            Asked::Suggestion(suggestions::Asked::Undo) => self.undo_gained(),
            Asked::Suggestion(asked) => {
                if let Some(id) = project {
                    self.suggestion_asked(ctx, &id, asked);
                }
            }
            Asked::Consent(i, yes) => {
                let id = project.unwrap_or_default();
                if let Some(c) = self.consents_shown(&id).0.get(i) {
                    self.consent_said(&id, c, yes);
                }
            }
            Asked::Monthly(on) => self.sort_monthly(on),
            Asked::Picker(choice) => {
                if let Some(id) = project {
                    self.choose_picker(&id, choice);
                }
            }
            Asked::Search(asked) => self.search_asked(ctx, asked, project),
        }
    }

    /// What switching a skill gave, said at the bottom of the window.
    pub(super) fn say_skill_switched(&mut self) {
        match self.skill_add.switch_note.take() {
            Some((_, true, said)) => self.ack(said),
            Some((_, false, said)) => self.fail(said),
            None => {}
        }
    }

    /// What adding the skills of a folder gave: they are switched off, at the end of the list.
    fn skill_added_said(&mut self) {
        let s = &mut self.skill_add;
        if s.busy || s.pending.is_some() || s.from != AddFrom::Folder {
            return;
        }
        match s.note.take() {
            Some((true, said)) => self.ack(said),
            Some((false, said)) => self.fail(said),
            None => {}
        }
    }

    /// The window of one skill (`SkillAdd::detail`): its line of the screen Skills, open, with
    /// all it asks and says.
    fn skill_detail_window(&mut self, ctx: &egui::Context, t: &Tone, l: &Look) {
        let Some(dir) = self.skill_add.detail.clone() else {
            return;
        };
        let theirs = self
            .skills_seen
            .as_ref()
            .map(|(_, s)| s.clone())
            .unwrap_or_default();
        let ours = self.skill_add.added.iter().position(|a| a.dir == dir);
        let other = theirs.iter().position(|k| k.paths.first() == Some(&dir));
        let names = match (ours, other) {
            (Some(i), _) => {
                let name = &self.skill_add.added[i].fetched.name;
                names_of(name, std::slice::from_ref(&dir))
            }
            (None, Some(i)) => names_of(&theirs[i].name, &theirs[i].paths),
            (None, None) => {
                // Removed, or renamed by its new version: followed in its new folder.
                let renamed = match &self.skill_add.from {
                    AddFrom::Update(new) if *new != dir => Some(new.clone()),
                    _ => None,
                };
                let there = |d: &PathBuf| self.skill_add.added.iter().any(|a| a.dir == *d);
                let renamed = renamed.filter(there);
                self.close_skill_detail();
                if let Some(new) = renamed {
                    self.skill_detail(new);
                }
                return;
            }
        };
        let sessions = self.watcher.as_ref().map(|w| w.sessions());
        let used = sessions.map(|all| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let loads = crate::skills::loads::all();
            let read = |l: &&Load| names.iter().any(|n| n.eq_ignore_ascii_case(&l.skill));
            let read = loads.iter().filter(read).count() as u32;
            crate::sessions::skill_uses(&all, &names, None) + read
        });
        let mut close = false;
        let resp = crate::app::style::modal("skill-detail-window", l).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).clamp(280.0, 640.0));
            // Its name is on its line, just under.
            let title = crate::tr!("Ce que fait ce skill", "What this skill does");
            crate::app::style::modal_title(ui, title, t);
            ui.add_space(8.0);
            let high = (ctx.content_rect().height() - 200.0).max(200.0);
            egui::ScrollArea::vertical()
                .max_height(high)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if let Some(i) = ours {
                        let n = self.skill_add.added.len();
                        let kept: Vec<bool> = (0..n).map(|k| k == i).collect();
                        self.skills_of_orchestra(ui, t, l, &vec![used; n], &kept);
                    } else if let Some(i) = other {
                        let uses = vec![used; theirs.len()];
                        self.skills_of_the_ais(ui, t, &theirs, &uses, &[i], true);
                    }
                });
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                close = button(ui, crate::tr!("Fermer", "Close"), t, l).clicked();
            });
        });
        if close || resp.should_close() {
            self.close_skill_detail();
        }
    }

    /// The window « Leçons à garder »: the recurring lessons, to make skills of.
    fn lessons_window(&mut self, ctx: &egui::Context, t: &Tone, l: &Look) {
        if !self.skill_add.lessons_open {
            return;
        }
        let lessons = self.lessons_to_keep(ctx);
        let mut close = false;
        let resp = crate::app::style::modal("skill-lessons-window", l).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).clamp(280.0, 640.0));
            let title = crate::tr!("Leçons à garder", "Lessons to keep");
            crate::app::style::modal_title(ui, title, t);
            ui.add_space(8.0);
            let high = (ctx.content_rect().height() - 200.0).max(200.0);
            egui::ScrollArea::vertical()
                .max_height(high)
                .auto_shrink([false, true])
                .show(ui, |ui| self.lessons_list(ui, &lessons, t, l));
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                close = button(ui, crate::tr!("Fermer", "Close"), t, l).clicked();
            });
        });
        if close || resp.should_close() {
            self.skill_add.lessons_open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    fn session(cwd: &str, at: u64, skills: &[(&str, u32)]) -> crate::sessions::SessionInfo {
        crate::sessions::SessionInfo {
            tool: crate::sessions::Tool::ClaudeCode,
            id: String::new(),
            cwd: cwd.into(),
            title: String::new(),
            last_reply: String::new(),
            model: String::new(),
            git_branch: String::new(),
            started: at,
            last_activity: at,
            user_messages: 1,
            agent_messages: 1,
            tokens: Default::default(),
            path: PathBuf::new(),
            internal: false,
            skills: skills.iter().map(|(n, k)| (n.to_string(), *k)).collect(),
        }
    }

    #[test]
    fn uses_are_counted_in_the_project_and_its_copies() {
        const DAY: u64 = 86_400_000;
        let now = 1_800_000_000_000;
        let month = &crate::dates::local_day(now)[..7];
        let all = [
            session("/w/site/src", now, &[("tdd", 2)]),
            session("/copies/site-1", now, &[("tdd", 1), ("pdf", 1)]),
            session("/w/site", now - 40 * DAY, &[("tdd", 5)]),
            session("/w/other", now, &[("tdd", 9)]),
        ];
        let folders = [PathBuf::from("/w/site"), PathBuf::from("/copies/site-1")];
        let got = tally(&all, &[], &folders, month);
        assert_eq!(uses_of(&got, &["TDD".into(), "tdd".into()]), (3, 8));
        assert_eq!(uses_of(&got, &["pdf".into()]), (1, 1));
        assert_eq!(uses_of(&got, &["review".into()]), (0, 0));
        // No project: every session.
        assert_eq!(uses_of(&tally(&all, &[], &[], month), &["tdd".into()]).1, 17);
        // Those autonomous sessions read through Orchestra count too, each in its own month.
        let load = |copy: &str, at_ms: u64, skill: &str| Load {
            copy: copy.into(),
            at_ms,
            skill: skill.into(),
            ..Default::default()
        };
        let loads = [
            load("/copies/site-1", now, "TDD"),
            load("/copies/site-1", now - 40 * DAY, "tdd"),
            load("/copies/other", now, "tdd"),
            load("/copies/site-1", now, "review"),
        ];
        let got = tally(&all, &loads, &folders, month);
        assert_eq!(uses_of(&got, &["tdd".into()]), (4, 10));
        let uses = uses_in(&all, &loads, &folders).unwrap();
        assert_eq!(uses(&["review".into()]), 1, "not proposed as unused");
    }

    #[test]
    fn the_uses_are_said() {
        assert_eq!(uses_label((14, 20)), "14 fois ce mois-ci");
        assert_eq!(uses_label((1, 1)), "1 fois ce mois-ci");
        assert_eq!(uses_label((0, 3)), "pas utilisé ce mois-ci");
        assert_eq!(uses_label((0, 0)), "jamais utilisé");
    }

    #[test]
    fn a_card_says_its_uses_where_it_is_active_and_when_it_is_read() {
        let mut c = card("review", Some(Ours::default()));
        let said = |c: &Card, project| state_line(c, project).0;
        assert_eq!(
            said(&c, true),
            "14 fois ce mois-ci · actif ici · attend ton accord quand l'IA est seule"
        );
        for (danger, end) in [
            (false, "refusé quand l'IA est seule"),
            (true, "jamais quand l'IA est seule"),
        ] {
            c.ours = Some(Ours { refused: true, danger, ..Default::default() });
            assert!(said(&c, true).ends_with(end), "{}", said(&c, true));
        }
        // An AI's own skill.
        let theirs = card("maison", None);
        assert!(said(&theirs, true).ends_with("actif ici · seulement avec toi"));
        // On, it serves when the AI is alone too: nothing to add.
        c.everywhere = true;
        c.ours = Some(Ours {
            autonomous: true,
            ..Default::default()
        });
        assert_eq!(
            state_line(&c, true),
            ("14 fois ce mois-ci · actif partout".into(), palette::TEXT_FAINT)
        );
        // Of no use: why, in orange, in place of its uses.
        c.useless = Some("Fait pour Python, que ce projet n'utilise pas.".into());
        assert_eq!(
            state_line(&c, true),
            (
                "Fait pour Python, que ce projet n'utilise pas · actif partout".into(),
                palette::BLOCKED
            )
        );
        let mut off = Card {
            on: false,
            everywhere: false,
            useless: None,
            uses: Some((0, 0)),
            ..c
        };
        // Switched off here, an AI working alone still reads what was validated for it.
        assert_eq!(
            said(&off, true),
            "éteint ici · encore lu quand l'IA est seule"
        );
        off.ours = Some(Ours::default());
        assert_eq!(said(&off, true), "éteint ici");
        assert_eq!(said(&off, false), "éteint");
    }

    #[test]
    fn a_card_says_one_sentence() {
        assert_eq!(first_sentence("Lit les PDF. Puis\nautre."), "Lit les PDF.");
        assert_eq!(first_sentence("Sans point"), "Sans point");
    }

    #[test]
    fn a_skill_shows_the_teams_that_use_it() {
        let mut teams = crate::teams::defaults();
        teams[2].toggle_skill("TDD");
        let got = teams_of(&teams, &["tdd".into()]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, teams[2].name);
        assert!(teams_of(&teams, &["pdf".into()]).is_empty());
    }

    /// Orchestra's skills go by where they are switched on; an AI's own ones are active, and
    /// those that come with it only named.
    #[test]
    fn a_projects_skills_are_active_or_switched_off() {
        use crate::skills::link::{Root, Spot};
        use crate::skills::{Agent, Origin, Scope, Skill};
        let added = |name: &str| crate::skills::github::Added {
            fetched: crate::skills::github::Fetched {
                name: name.into(),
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
            description: "Fait une chose. Et une autre.".into(),
            dir: PathBuf::from("/store").join(name),
        };
        let at = |spot: Spot| -> Spots {
            let root = Root {
                dir: "/ai/skills".into(),
                agents: vec![Agent::ClaudeCode],
            };
            vec![(root, spot)]
        };
        let mut s = SkillAdd {
            added: vec![added("partout"), added("ici"), added("eteint")],
            ..Default::default()
        };
        for (name, all, here) in [
            ("partout", Spot::On, Spot::Off),
            ("ici", Spot::Off, Spot::On),
            ("eteint", Spot::Off, Spot::Off),
        ] {
            let dir = PathBuf::from("/store").join(name);
            s.spots.insert(dir.clone(), at(all));
            s.project_spots.insert(dir, vec![("p".into(), at(here))]);
        }
        let theirs = |name: &str, origin: Origin| Skill {
            name: name.into(),
            description: "Le mien".into(),
            scope: Scope::Global,
            agents: vec![Agent::ClaudeCode],
            paths: vec![PathBuf::from("/ai/skills").join(name)],
            origin,
        };
        let installed = [
            theirs("maison", Origin::Installed),
            theirs("fourni", Origin::BuiltIn),
        ];
        // Its name, whether it is on, and everywhere.
        let states = |all: &[Card]| -> Vec<(String, bool, bool)> {
            let of = |c: &Card| (c.name.clone(), c.on, c.everywhere);
            all.iter().map(of).collect()
        };
        let (all, provided) = cards(&s, &installed, "p", &[], None);
        let wanted = [
            ("ici", true, false),
            ("maison", true, true),
            ("partout", true, true),
            ("eteint", false, false),
        ];
        assert_eq!(states(&all), wanted.map(|(n, on, e)| (n.into(), on, e)));
        assert_eq!(provided, ["fourni"]);
        assert_eq!(all[0].says, "Fait une chose.");
        assert!(all[0].ours.is_some() && all[1].ours.is_none());
        // Another project doesn't read what is on for « p » only.
        let (all, _) = cards(&s, &installed, "q", &[], None);
        let wanted = [
            ("maison", true, true),
            ("partout", true, true),
            ("eteint", false, false),
            ("ici", false, false),
        ];
        assert_eq!(states(&all), wanted.map(|(n, on, e)| (n.into(), on, e)));
    }

    /// In a project on « Automatique », a safe skill on there needs no consent; one switched off,
    /// of another author, or refused does.
    #[test]
    fn a_safe_skill_waits_for_nothing_when_the_ai_is_alone() {
        use crate::skills::{github, scan};
        let report = scan::Report {
            rules: scan::RULES,
            at: 0,
            fingerprint: "f".into(),
            findings: vec![],
            more: 0,
        };
        let added = |name: &str, repo: &str, autonomous: Option<String>| github::Added {
            fetched: github::Fetched {
                name: name.into(),
                repo: repo.into(),
                path: String::new(),
                commit: "0123456789".into(),
                reference: String::new(),
                added_at: 0,
                folder: String::new(),
                scan: Some(report.clone()),
                autonomous,
                facts: crate::skills::trust::Facts {
                    files: Some("f".into()),
                    ..Default::default()
                },
            },
            description: String::new(),
            dir: PathBuf::from("/s").join(name),
        };
        let known = "anthropics/skills";
        let all = [
            added("pdf", known, None),
            added("off", known, None),
            added("other", "someone/skills", None),
            added("no", known, Some(String::new())),
        ];
        let mut cards = ["pdf", "off", "other", "no"].map(|n| card(n, Some(Ours::default())));
        cards[1].on = false;
        let open = |auto| crate::skills::autonomous::Open::new(vec![], auto, Default::default());
        mark_alone(&mut cards, &all, &open(false));
        assert!(cards.iter().all(|c| c.ours.is_some_and(|o| !o.autonomous)), "« Manuel »");
        mark_alone(&mut cards, &all, &open(true));
        let read = cards.each_ref().map(|c| c.ours.is_some_and(|o| o.autonomous));
        assert_eq!(read, [true, false, false, false]);
        assert!(state_line(&cards[0], true).0.ends_with("actif ici"));
        assert!(state_line(&cards[2], true).0.ends_with("attend ton accord quand l'IA est seule"));
    }

    /// What was answered with the former box can be taken back; without it, nothing is proposed.
    #[test]
    fn a_former_answer_is_taken_back_from_the_menu() {
        const LABELS: [(bool, &str); 2] =
            [(true, "Retirer l'accord d'avant"), (false, "Lever le refus d'avant")];
        for (former, label) in LABELS {
            let mut with = page();
            with.skills[0].ours = Some(Ours { former: Some(former), ..Default::default() });
            let mut h = harness(with, 1100.0);
            h.get_by_label("Actions sur « review »").click();
            h.run();
            h.get_by_label(label).click();
            h.run();
            assert_eq!(h.state().2, Some(Asked::Forget("/s/review".into())));
        }
        let mut h = harness(page(), 1100.0);
        h.get_by_label("Actions sur « review »").click();
        h.run();
        assert!(LABELS.iter().all(|(_, l)| h.query_by_label(l).is_none()));
    }

    fn card(name: &str, ours: Option<Ours>) -> Card {
        Card {
            dir: PathBuf::from("/s").join(name),
            name: name.into(),
            says: "Relit le code avant de l'envoyer.".into(),
            teams: vec![("Tests".into(), palette::TEAM_TESTS)],
            uses: Some((14, 14)),
            on: true,
            everywhere: false,
            useless: None,
            ours,
        }
    }

    fn page() -> Page {
        let off = Card {
            on: false,
            ..card("pdf", Some(Ours::default()))
        };
        let choice = |id: &str, title: &str, active| Choice {
            id: id.into(),
            title: title.into(),
            active,
        };
        Page {
            projects: vec![choice("p", "Site", 2), choice("q", "Appli", 1)],
            chosen: Some("p".into()),
            skills: vec![
                card("review", Some(Ours::default())),
                card("maison", None),
                off,
            ],
            provided: vec!["fourni".into()],
            lessons: 0,
            tidy: None,
            suggestions: None,
            next_sort: None,
            ..Default::default()
        }
    }

    #[test]
    fn the_monthly_sort_is_asked_for_in_the_settings_under_the_skills() {
        const LABEL: &str = "Refaire ce tri chaque mois";
        let with = Page {
            tidy: Some(Default::default()),
            suggestions: Some(Default::default()),
            ..page()
        };
        let mut h = harness(with, 1100.0);
        let check = |h: &Harness<'static, State>| {
            let b = h.get_by_role_and_label(egui::accesskit::Role::CheckBox, LABEL);
            b.click();
            b.rect()
        };
        let last = h.get_by_label("pdf").rect();
        let title = h.get_by_label("Réglages").rect();
        assert!(title.top() > last.bottom());
        assert!(check(&h).top() > title.bottom());
        h.run();
        assert_eq!(h.state().2, Some(Asked::Monthly(true)));
        // Without a project there is nothing to sort.
        assert!(harness(page(), 1100.0).query_by_label(LABEL).is_none());
    }

    #[test]
    fn the_suggestions_come_before_the_skills() {
        const TITLE: &str = "Suggestions pour ce projet";
        let with = |suggestions| Page {
            suggestions,
            ..page()
        };
        let h = harness(with(Some(Default::default())), 1100.0);
        let top = |label: &str| h.get_by_label(label).rect().top();
        assert!(top(TITLE) < top("Skills de ce projet"));
        // Nothing to suggest without a project.
        let h = harness(with(None), 1100.0);
        assert!(h.query_by_label(TITLE).is_none());
        h.get_by_label("Skills de ce projet");
    }

    /// Beside the title of the list, or under it when the page is narrow.
    #[test]
    fn the_useless_skills_are_switched_off_from_the_title_of_the_list() {
        const WHY: &str = "Fait pour Python, que ce projet n'utilise pas.";
        for (width, beside) in [(1100.0, true), (500.0, false)] {
            let mut with = page();
            with.skills[0].useless = Some(WHY.into());
            with.tidy = Some(clean::Tidy {
                useless: vec![clean::Line {
                    dir: "/s/review".into(),
                    name: "review".into(),
                    why: WHY.into(),
                }],
                ..Default::default()
            });
            let mut h = harness(with, width);
            h.get_by_label(
                "Fait pour Python, que ce projet n'utilise pas · actif ici · attend ton accord quand l'IA est seule",
            );
            let title = h.get_by_label("Skills de ce projet").rect();
            let off = h.get_by_label("Éteindre le skill inutile");
            assert_eq!(off.rect().top() < title.bottom(), beside);
            off.click();
            h.run();
            let off = clean::Asked::Off(vec!["/s/review".into()]);
            assert_eq!(h.state().2, Some(Asked::Clean(off)));
        }
    }

    const SWITCH_ROLE: egui::accesskit::Role = egui::accesskit::Role::Switch;

    fn click_switch(h: &mut Harness<'static, State>, label: &str) -> Option<Asked> {
        h.state_mut().2 = None;
        h.run_steps(24);
        h.get_by_role_and_label(SWITCH_ROLE, label).click();
        h.run();
        h.state().2.clone()
    }

    #[test]
    fn a_switch_acts_on_the_project_shown() {
        let mut h = harness(page(), 1100.0);
        // The card doesn't open.
        let off = clean::Asked::Off(vec!["/s/review".into()]);
        assert_eq!(
            click_switch(&mut h, "Activer « review » ici"),
            Some(Asked::Clean(off))
        );
        assert_eq!(
            click_switch(&mut h, "Activer « pdf » ici"),
            Some(Asked::Here("/s/pdf".into()))
        );
        // One of an AI's folder can't be switched.
        let theirs = h.get_by_role_and_label(SWITCH_ROLE, "Activer « maison » ici");
        assert!(theirs.accesskit_node().is_disabled());
        theirs.hover();
        h.run_steps(60);
        h.get_by_label_contains("Une IA le lit dans son propre dossier");
        // Without a project, for all of them.
        let mut without = page();
        (without.chosen, without.projects) = (None, vec![]);
        let mut h = harness(without, 1100.0);
        assert_eq!(
            click_switch(&mut h, "Activer « review » partout"),
            Some(Asked::Everywhere("/s/review".into(), false))
        );
        assert_eq!(
            click_switch(&mut h, "Activer « pdf » partout"),
            Some(Asked::Everywhere("/s/pdf".into(), true))
        );
    }

    #[test]
    fn a_skill_switched_off_can_be_put_back() {
        const SAID: &str = "« review » est éteint dans ce projet.";
        let with = Page {
            switched_off: Some((SAID.into(), true)),
            ..page()
        };
        let mut h = harness(with, 1100.0);
        h.get_by_label(SAID);
        h.get_by_label("Annuler").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Clean(clean::Asked::Undo)));
    }

    /// Ready, the page, what was asked, the text searched.
    type State = (bool, Page, Option<Asked>, String);

    fn harness(page: Page, w: f32) -> Harness<'static, State> {
        let mut h = Harness::builder().with_size([w, 900.0]).build_ui_state(
            |ui, (ready, page, asked, query): &mut State| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                if let Some(a) = screen(ui, page, query, |_, _| {}) {
                    *asked = Some(a);
                }
            },
            (false, page, None, String::new()),
        );
        h.run();
        h
    }

    /// In the settings, beside their sections: wide, narrow, and with the sections as icons.
    #[test]
    fn in_the_settings_the_cross_covers_nothing_and_all_fits() {
        use crate::app::settings::close_rect;
        for width in [1100.0, 890.0, 520.0, 400.0] {
            let mut h = Harness::builder().with_size([width, 900.0]).build_ui_state(
                |ui, (ready, page): &mut (bool, Page)| {
                    if !*ready {
                        crate::app::setup_fonts(ui.ctx());
                        *ready = true;
                        return;
                    }
                    let full = ui.ctx().content_rect();
                    ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
                        screen(ui, page, &mut String::new(), |_, _| {});
                    });
                },
                (false, page()),
            );
            h.run();
            let cross = close_rect(h.ctx.content_rect());
            // Said once: the section has no other title.
            let title = h.get_by_label("Skills").rect();
            let add = h.get_by_label("Ajouter depuis un dossier").rect();
            let card = h.get_by_label("review").rect();
            for r in [title, add, card] {
                assert!(!r.intersects(cross), "{width}: {r:?}");
                assert!(r.left() >= 0.0 && r.right() <= width, "{width}: {r:?}");
            }
            // Scrolled, the cards don't pass under it either where there is room.
            if width > 600.0 {
                let last = h.get_by_label("maison").rect();
                assert!(add.right().max(last.right()) <= cross.left(), "{width}");
            }
        }
    }

    /// Under the projects, for the one shown.
    #[test]
    fn who_chooses_the_skills_is_said_under_the_projects() {
        const TITLE: &str = "Qui choisit les skills dans « Site »";
        let with = Page {
            who: Some(Default::default()),
            suggestions: Some(Default::default()),
            ..page()
        };
        for width in [1100.0, 420.0] {
            let mut h = harness(with.clone(), width);
            let title = h.get_by_label(TITLE).rect();
            assert!(title.top() > h.get_by_label("Appli, 1 skill actif").rect().bottom());
            let next = h.get_by_label("Suggestions pour ce projet").rect();
            assert!(title.bottom() < next.top());
            h.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Manuel")
                .click();
            h.run();
            assert_eq!(h.state().2, Some(Asked::Picker(Picker::Manual)));
        }
        // Without a project there is nothing to choose for.
        let without = Page {
            projects: Vec::new(),
            chosen: None,
            who: None,
            ..page()
        };
        assert!(harness(without, 1100.0).query_by_label("Manuel").is_none());
    }

    #[test]
    fn one_project_is_shown_and_another_can_be_chosen() {
        let mut h = harness(page(), 1100.0);
        h.get_by_label("Site, 2 skills actifs");
        h.get_by_label("Appli, 1 skill actif").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Project("q".into())));
        h.get_by_label("Ajouter depuis un dossier").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Folder));
        h.get_by_label("Voir les leçons").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Lessons));
    }

    #[test]
    fn the_cards_take_two_columns_when_there_is_room() {
        let rects = |w: f32| {
            let mut page = page();
            // Its state takes more lines than the one beside it.
            page.skills[0].useless = Some("Une longue raison. ".repeat(8));
            let h = harness(page, w);
            let (a, b) = (h.get_by_label("review"), h.get_by_label("maison"));
            (a.rect(), b.rect())
        };
        let (a, b) = rects(1100.0);
        assert!(a.width() >= CARD_MIN_W && b.left() > a.right());
        assert_eq!((a.top(), a.height()), (b.top(), b.height()));
        let (a, b) = rects(700.0);
        assert!(b.top() > a.bottom() && b.left() == a.left());
        assert!(a.right() <= 700.0);
    }

    #[test]
    fn a_card_opens_its_window_and_its_menu_acts() {
        let mut h = harness(page(), 1100.0);
        h.get_by_label("review").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Detail("/s/review".into())));
        h.state_mut().2 = None;
        h.run_steps(24);
        h.get_by_label("Actions sur « review »").click();
        h.run();
        assert_eq!(h.state().2, None, "the menu isn't the card");
        h.get_by_label("Actif dans tous les projets").click();
        h.run();
        let everywhere = Asked::Everywhere("/s/review".into(), true);
        assert_eq!(h.state().2, Some(everywhere));
        h.run_steps(24);
        h.get_by_label("Actions sur « review »").click();
        h.run();
        h.get_by_label("Supprimer").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Delete("/s/review".into())));
        // One of an AI's folder can only be looked at, or deleted.
        h.run_steps(24);
        h.get_by_label("Actions sur « maison »").click();
        h.run();
        h.get_by_label("Voir ce qu'il fait");
        assert!(h.query_by_label("Actif dans tous les projets").is_none());
        h.get_by_label("Supprimer").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Delete("/s/maison".into())));
    }

    #[test]
    fn a_skill_deleted_can_be_put_back() {
        const SAID: &str = "« pdf » est dans la corbeille, pour 30 jours.";
        let with = Page {
            deleted: Some(SAID.into()),
            ..page()
        };
        let mut h = harness(with, 1100.0);
        h.get_by_label(SAID);
        h.get_by_label("Annuler").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Undelete));
    }

    /// « Supprimer » is clicked down the list, « Annuler » shows at the top.
    #[test]
    fn what_was_just_done_is_scrolled_into_view_once() {
        const SAID: &str = "« pdf » est dans la corbeille, pour 30 jours.";
        let state = (false, page(), 0.0f32);
        let mut h = Harness::builder().with_size([700.0, 400.0]).build_ui_state(
            |ui, (ready, page, offset): &mut (bool, Page, f32)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                let mut area = egui::ScrollArea::vertical().id_salt("skills");
                if *offset > 0.0 {
                    area = area.vertical_scroll_offset(*offset);
                    *offset = 0.0;
                }
                area.show(ui, |ui| screen(ui, page, &mut String::new(), |_, _| {}));
            },
            state,
        );
        h.run_steps(4);
        h.state_mut().2 = 500.0;
        h.run_steps(4);
        h.state_mut().1.deleted = Some(SAID.into());
        h.run_steps(60);
        let y = h.get_by_label(SAID).rect().center().y;
        assert!((0.0..400.0).contains(&y), "{y}");

        // The person scrolls away: the message lets them.
        h.state_mut().2 = 500.0;
        h.run_steps(60);
        let y = h.get_by_label(SAID).rect().center().y;
        assert!(y < 0.0, "{y}");
    }

    /// Those that come with an AI or the account aren't deleted here: it is said where.
    #[test]
    fn the_skills_provided_say_where_they_are_taken_away() {
        let with = |provided_by| Page {
            provided_by,
            ..page()
        };
        let h = harness(with(vec![Origin::Synced]), 1100.0);
        h.get_by_label_contains("sur claude.ai");
        assert!(h.query_by_label_contains("config.toml").is_none());
        let h = harness(with(vec![Origin::BuiltIn]), 1100.0);
        h.get_by_label_contains("config.toml");
        assert!(h.query_by_label("Actions sur « fourni »").is_none());
    }

    #[test]
    fn the_skills_switched_off_are_in_the_same_list() {
        let h = harness(page(), 700.0);
        let top = |label: &str| h.get_by_label(label).rect().top();
        assert!(top("maison") < top("pdf"));
        h.get_by_label("14 fois ce mois-ci · éteint ici");
        assert!(
            h.query_by_label_contains("Voir les skills éteints")
                .is_none()
        );
    }

    #[test]
    fn without_a_project_the_screen_says_so() {
        let empty = Page {
            projects: vec![],
            chosen: None,
            skills: vec![],
            ..page()
        };
        let h = harness(empty, 500.0);
        h.get_by_label("Aucun skill n'est actif.");
        assert!(h.query_by_label("Parcourir le catalogue").is_none());
    }

    fn found_row(name: &str, state: search::RowState) -> search::Row {
        search::Row {
            key: ("acme/skills".into(), name.into()),
            name: name.into(),
            says: Some(format!("Ce que fait {name}")),
            installs: 245_085,
            state,
        }
    }

    /// Something typed: the skills the person has, then those of GitHub, in place of the rest.
    #[test]
    fn a_search_shows_mine_then_those_of_github() {
        use search::RowState;
        let with = Page {
            search: search::Shown {
                state: search::State::Found,
                rows: vec![
                    found_row("pdf-tools", RowState::Add),
                    found_row("pdf-forms", RowState::Have),
                ],
                more: 3,
                free: true,
                ..Default::default()
            },
            ..page()
        };
        let mut h = harness(with, 1100.0);
        assert!(h.query_by_label("Sur GitHub").is_none());
        h.state_mut().3 = "PDF".into();
        h.run();
        let top = |h: &Harness<'static, State>, l: &str| h.get_by_label(l).rect().top();
        // « pdf » is switched off, and found all the same; « review » isn't.
        assert!(h.query_by_label("review").is_none());
        assert!(h.query_by_label("Voir les leçons").is_none());
        assert!(top(&h, "Tu l'as déjà") < top(&h, "pdf"));
        assert!(top(&h, "pdf") < top(&h, "Sur GitHub"));
        assert!(top(&h, "Sur GitHub") < top(&h, "pdf-tools"));
        assert_eq!(h.get_all_by_label("acme/skills").count(), 2);
        assert_eq!(h.get_all_by_label("245 k installations").count(), 2);
        h.get_by_label("Ce que fait pdf-tools");
        h.get_by_label("Déjà ajouté");
        assert!(h.query_by_label("Ajouter « pdf-forms »").is_none());
        h.get_by_label("Ajouter « pdf-tools »").click();
        h.run();
        let key = ("acme/skills".into(), "pdf-tools".into());
        assert_eq!(h.state().2, Some(Asked::Search(search::Asked::Add(key))));
        h.get_by_label("Voir les 3 autres").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Search(search::Asked::All)));
        h.get_by_label("Effacer la recherche").click();
        h.run();
        assert_eq!(h.state().3, "");
        h.get_by_label("review");
    }

    /// The catalog doesn't answer: it is said, and the person's own skills are still found.
    #[test]
    fn offline_the_search_still_finds_mine() {
        let with = Page {
            search: search::Shown {
                state: search::State::Failed("hors ligne".into()),
                ..Default::default()
            },
            ..page()
        };
        let mut h = harness(with, 700.0);
        h.state_mut().3 = "review code".into();
        h.run();
        h.get_by_label("review");
        h.get_by_label_contains("La recherche sur GitHub ne répond pas");
        h.get_by_label("hors ligne");
        h.get_by_label("Réessayer").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Search(search::Asked::Again)));
    }

    /// What the check found in the skill just added is explained above the results, and
    /// nothing else can be added meanwhile.
    #[test]
    fn a_skill_with_something_found_is_explained() {
        use crate::skills::scan::{Finding, Level, Report, Rule};
        let report = Report {
            rules: crate::skills::scan::RULES,
            at: 0,
            fingerprint: String::new(),
            findings: vec![Finding {
                rule: Rule::Network,
                level: Level::Review,
                file: "a.sh".into(),
                line: 1,
                excerpt: "wget x".into(),
            }],
            more: 0,
        };
        let dir = std::path::Path::new("/s/louche");
        let asking = explain::Asking::new(dir, Some("p".into()), &report, vec![]).unwrap();
        let with = Page {
            search: search::Shown {
                state: search::State::Found,
                rows: vec![found_row("autre", search::RowState::Add)],
                explain: Some(("louche".into(), asking)),
                ..Default::default()
            },
            ..page()
        };
        let mut h = harness(with, 1100.0);
        h.state_mut().3 = "lou".into();
        h.run();
        h.get_by_label("À vérifier avant d'activer « louche »");
        h.get_by_label("Ajouter « autre »").click();
        h.run();
        assert_eq!(h.state().2, None);
        h.get_by_label("Annuler").click();
        h.run();
        let no = search::Asked::Answer(explain::Answer::No);
        assert_eq!(h.state().2, Some(Asked::Search(no)));
    }

    /// Added from the search: it is said, and can be undone there.
    #[test]
    fn a_skill_added_can_be_undone() {
        let with = Page {
            gained: Some("« pdf » est ajouté et actif dans ce projet.".into()),
            ..page()
        };
        let mut h = harness(with, 1100.0);
        h.state_mut().3 = "pdf".into();
        // The search never ends here: its spinner asks for frames without end.
        h.run_steps(3);
        h.get_by_label("« pdf » est ajouté et actif dans ce projet.");
        h.get_by_label("Annuler").click();
        h.run_steps(3);
        let undo = Some(Asked::Suggestion(suggestions::Asked::Undo));
        assert_eq!(h.state().2, undo);
        // Added from the suggestions, it is said without a search too.
        h.state_mut().2 = None;
        h.state_mut().3.clear();
        h.run_steps(24);
        h.get_by_label("Annuler").click();
        h.run_steps(3);
        assert_eq!(h.state().2, undo);
    }
}
