//! A message about what a session's start asks (`start_asks`): « Activer Apps Craft » or « Non
//! merci » for a project, and for each skill a team's sessions work without, « Voir ce skill »,
//! its window, where it is switched on or allowed, or « Garder ainsi ». And the drawing
//! apps of the Design team: « Préparer l'équipe Design », its screen, or « Sans ces apps ». And
//! « Passer en Manuel », when each project got its own setting of the skills. And « Autoriser »
//! or « Non » for a skill that needs a consent in a project (`skills::consent`).

use super::security::line;
use super::*;
use crate::app::parts::kit;
use crate::app::skills_ui::consent_row;
use crate::app::style::{palette, typo};
use crate::skills::autonomous::{self, Open};
use crate::skills::consent::Card;
use crate::skills::github::{self, Added};
use crate::skills::picker;
use crate::skills::scan::Verdict;
use crate::start_asks::{self, Ask, Craft, Design, Picker, Skills};

/// The skills are read again this often while the message is shown.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// Where a skill of the message stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SkillNow {
    /// Switched off in the project, or waiting for the person's consent there.
    Waiting,
    /// The project's sessions can read it.
    Allowed,
    /// « Garder ainsi ».
    Kept,
    /// Its check found a danger: an AI working alone never reads it.
    Danger,
    /// It isn't in Orchestra on this computer.
    Missing,
}

impl SkillNow {
    /// Nothing is left for the person to do about it.
    pub(super) fn settled(self) -> bool {
        matches!(self, SkillNow::Allowed | SkillNow::Kept)
    }
}

/// The skills of the message shown, as they were at the last look.
pub(in crate::app) struct AsksLook {
    msg: String,
    at: Instant,
    now: Vec<SkillNow>,
    /// Those of « Autoriser le skill … ? ».
    consents: Vec<Card>,
}

/// Where the project of a message about « Apps Craft » stands.
#[derive(Clone, Copy, Debug)]
pub(super) struct CraftNow {
    /// Its module is on.
    pub on: bool,
    /// The person can change its settings.
    pub may: bool,
    /// No app is switched on in the settings: the module alone gives nothing.
    pub no_app: bool,
}

/// What a click asks for; a skill by its place in the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Asked {
    CraftOn,
    /// « Non merci » (true), or « Annuler » after it.
    CraftNo(bool),
    /// The settings of the apps.
    CraftApps,
    /// « Voir ce skill ».
    See(usize),
    /// « Garder ainsi » (true), or « Annuler » after it.
    Keep(usize, bool),
    /// The screen of the Design team.
    DesignOpen,
    /// « Sans ces apps » (true), or « Annuler » after it.
    DesignNo(bool),
    /// « Passer en Manuel » (true), or « Annuler » after it.
    Manual(bool),
    /// « Autoriser » (true) or « Non » on a skill that needs a consent.
    Consent(usize, bool),
}

/// Where the skill `name` stands in the project of `open`, from those of Orchestra and those
/// `kept` as they are.
pub(super) fn skill_now(name: &str, added: &[Added], open: &Open, kept: &[String]) -> SkillNow {
    let found = added.iter().find(|a| a.fetched.name.eq_ignore_ascii_case(name));
    let read = |a: &Added| {
        autonomous::validated_as_listed(&a.fetched) || open.lets_as_listed(&a.fetched, &a.dir)
    };
    if found.is_some_and(read) {
        return SkillNow::Allowed;
    }
    if start_asks::is_kept(kept, name) {
        return SkillNow::Kept;
    }
    let Some(a) = found else {
        return SkillNow::Missing;
    };
    match a.fetched.scan.as_ref().map(|r| r.verdict()) {
        Some(Verdict::Danger) => SkillNow::Danger,
        _ => SkillNow::Waiting,
    }
}

/// The buttons of the proposal, or what became of it.
pub(super) fn craft_card(ui: &mut egui::Ui, c: &Craft, now: CraftNow) -> Option<Asked> {
    let mut asked = None;
    if now.on {
        let said = crate::tr!(
            "Le module « Apps Craft » est activé : les prochaines sessions de ce projet s'en serviront. Il se coupe dans « Réglages du projet ».",
            "The module « Crafting Apps » is on: this project's next sessions will use it. It is switched off in « Project settings »."
        );
        line(ui, said, typo::text(13.0), palette::DONE);
        if now.no_app {
            let said = crate::tr!(
                "Aucune app Craft n'est encore activée sur cet ordinateur : choisis lesquelles dans les réglages.",
                "No Crafting App is switched on yet on this computer: pick them in the settings."
            );
            line(ui, said, typo::text(13.0), palette::BLOCKED);
            let open = crate::tr!("Choisir les apps Craft", "Pick the Crafting Apps");
            if kit::button(ui, open, true).clicked() {
                asked = Some(Asked::CraftApps);
            }
        }
        return asked;
    }
    if c.declined {
        let said = crate::tr!(
            "C'est noté : ce sera proposé de nouveau seulement si une nouvelle tâche demande un de ces fichiers.",
            "Noted: this will only be proposed again if a new task asks for one of these files."
        );
        return kit::done_message(ui, said).then_some(Asked::CraftNo(false));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        let on = crate::tr!("Activer Apps Craft", "Switch Crafting Apps on");
        let on = ui.add_enabled_ui(now.may, |ui| kit::button(ui, on, true)).inner;
        let on = on.on_disabled_hover_text(crate::tr!(
            "Ce projet est en lecture seule, ou n'est plus là.",
            "This project is read-only, or no longer there."
        ));
        if on.clicked() {
            asked = Some(Asked::CraftOn);
        }
        if kit::button(ui, crate::tr!("Non merci", "No thanks"), false).clicked() {
            asked = Some(Asked::CraftNo(true));
        }
    });
    asked
}

/// The buttons of the proposal of the Design team's apps, or what became of it. `ready`: those
/// advised are installed and on.
pub(super) fn design_card(ui: &mut egui::Ui, d: &Design, ready: bool) -> Option<Asked> {
    if ready {
        let said = crate::tr!(
            "FigCraft et VectorCraft sont installées et actives : tu n'as plus rien à faire ici.",
            "FigCraft and VectorCraft are installed and on: nothing left for you to do here."
        );
        line(ui, said, typo::text(13.0), palette::DONE);
        return None;
    }
    if d.declined {
        let said = crate::tr!(
            "C'est noté : l'équipe travaille sans ces apps, et ce ne sera plus proposé. Elles restent dans l'écran de l'équipe Design.",
            "Noted: the team works without these apps, and this won't be proposed again. They stay on the Design team's screen."
        );
        return kit::done_message(ui, said).then_some(Asked::DesignNo(false));
    }
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        let open = crate::tr!("Préparer l'équipe Design", "Prepare the Design team");
        if kit::button(ui, open, true).clicked() {
            asked = Some(Asked::DesignOpen);
        }
        if kit::button(ui, crate::tr!("Sans ces apps", "Without these apps"), false).clicked() {
            asked = Some(Asked::DesignNo(true));
        }
    });
    asked
}

/// « Passer en Manuel », `left` being how many projects it would change, or what it did.
fn picker_card(ui: &mut egui::Ui, k: &Picker, left: usize) -> Option<Asked> {
    if !k.changed.is_empty() {
        let said = match k.changed.len() {
            1 => crate::tr!("Un projet est passé en Manuel.", "One project is now on Manual.").into(),
            n => crate::trf!("{n} projets sont passés en Manuel.", "{n} projects are now on Manual."),
        };
        return kit::done_message(ui, &said).then_some(Asked::Manual(false));
    }
    if left == 0 {
        let said = crate::tr!(
            "Aucun projet modifiable de cet espace n'est en Automatique.",
            "No project you can change in this space is on Automatic."
        );
        line(ui, said, typo::text(13.0), palette::TEXT_SECOND);
        return None;
    }
    let all = crate::tr!("Passer en Manuel", "Switch to Manual");
    let b = kit::button(ui, all, true).on_hover_text(crate::tr!(
        "Pour tous les projets de cet espace.",
        "For all the projects of this space."
    ));
    b.clicked().then_some(Asked::Manual(true))
}

/// A card per skill.
pub(super) fn skills_list(ui: &mut egui::Ui, k: &Skills, now: &[SkillNow]) -> Option<Asked> {
    let mut asked = None;
    if !now.is_empty() && now.iter().all(|s| s.settled()) {
        let said = crate::tr!(
            "Tout est réglé : tu n'as plus rien à faire ici.",
            "All settled: nothing left for you to do here."
        );
        line(ui, said, typo::text(14.0), palette::DONE);
    }
    for (i, (name, now)) in k.skills.iter().zip(now).enumerate() {
        let card = |ui: &mut egui::Ui| skill_card(ui, i, name, *now);
        asked = ui.push_id(("ask-skill", i), card).inner.or(asked);
    }
    asked
}

fn skill_card(ui: &mut egui::Ui, i: usize, name: &str, now: SkillNow) -> Option<Asked> {
    let mut asked = None;
    egui::Frame::new()
        .fill(palette::BG)
        .stroke(egui::Stroke::new(1.0, palette::BORDER))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            line(ui, name, typo::semibold(13.5), palette::TEXT);
            let why = match now {
                SkillNow::Allowed => {
                    let said = crate::tr!(
                        "Autorisé : les prochaines sessions de l'équipe s'en serviront.",
                        "Allowed: the team's next sessions will use it."
                    );
                    line(ui, said, typo::text(13.0), palette::DONE);
                    return;
                }
                SkillNow::Kept => {
                    let said = crate::tr!(
                        "Gardé ainsi : l'équipe travaille sans lui, et ce n'est plus signalé.",
                        "Left as it is: the team works without it, and this is no longer told."
                    );
                    if kit::done_message(ui, said) {
                        asked = Some(Asked::Keep(i, false));
                    }
                    return;
                }
                SkillNow::Waiting => None,
                SkillNow::Danger => Some(crate::tr!(
                    "La vérification de sécurité a trouvé un danger dans ce skill : il ne peut pas servir quand une IA travaille seule.",
                    "The security check found a danger in this skill: it can't be used when an AI works alone."
                )),
                SkillNow::Missing => Some(crate::tr!(
                    "Ce skill n'est pas dans Orchestra sur cet ordinateur : ajoute-le d'abord depuis Réglages › Skills.",
                    "This skill isn't in Orchestra on this computer: add it first from Settings › Skills."
                )),
            };
            let off = crate::tr!(
                "Éteint dans ce projet, ou en attente de ton accord.",
                "Switched off in this project, or waiting for your consent."
            );
            line(ui, why.unwrap_or(off), typo::text(13.0), palette::BLOCKED);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                if why.is_none()
                    && kit::accent_button(ui, crate::tr!("Voir ce skill", "See this skill"))
                        .on_hover_text(crate::tr!(
                            "Montre ce qu'il peut exécuter, et de quoi l'activer dans ce projet ou l'autoriser.",
                            "Shows what it can run, and how to switch it on in this project or allow it."
                        ))
                        .clicked()
                {
                    asked = Some(Asked::See(i));
                }
                if kit::button(ui, crate::tr!("Garder ainsi", "Leave as it is"), false)
                    .on_hover_text(crate::tr!(
                        "L'équipe continue sans ce skill, et ce n'est plus signalé.",
                        "The team goes on without this skill, and this is no longer told."
                    ))
                    .clicked()
                {
                    asked = Some(Asked::Keep(i, true));
                }
            });
        });
    asked
}

/// The skills that needed the person's consent when the message was written, as they stand now.
fn consent_list(ui: &mut egui::Ui, all: &[Card]) -> Option<Asked> {
    let mut asked = None;
    for (i, c) in all.iter().enumerate() {
        let said = ui.push_id(("ask-consent", i), |ui| consent_row(ui, c, false)).inner;
        asked = said.map(|yes| Asked::Consent(i, yes)).or(asked);
    }
    asked
}

impl NotesApp {
    /// Looks at the skills of message `i`, shown, when it is due.
    pub(super) fn look_at_asks(&mut self, ctx: &egui::Context, i: usize) {
        if matches!(self.ws.inbox[i].asks, Some(Ask::Design(_))) {
            // Which of its apps are here: `asks_shown` reads it.
            self.craft_seen(ctx);
        }
        let m = &self.ws.inbox[i];
        if !matches!(m.asks, Some(Ask::Skills(_) | Ask::Consent(_))) {
            self.asks_look = None;
            return;
        }
        ctx.request_repaint_after(LOOK_EVERY);
        let former = self.asks_look.as_ref().filter(|l| l.msg == m.id);
        if former.is_some_and(|l| l.at.elapsed() < LOOK_EVERY) {
            return;
        }
        let (mut now, mut consents) = (Vec::new(), Vec::new());
        match &m.asks {
            Some(Ask::Skills(k)) => {
                let added = github::added(&github::store_dir());
                let kept = start_asks::kept(&k.team);
                let open = self.open_of(&m.project).unwrap_or_default();
                now = k.skills.iter().map(|n| skill_now(n, &added, &open, &kept)).collect();
            }
            Some(Ask::Consent(c)) => consents = self.consent_cards(&m.project, &c.skills, &c.team),
            _ => {}
        }
        self.asks_look = Some(AsksLook { msg: m.id.clone(), at: Instant::now(), now, consents });
    }

    /// The buttons of what the message `m` asks.
    pub(super) fn asks_shown(&self, ui: &mut egui::Ui, m: &InboxMsg) -> Option<Asked> {
        let ask = m.asks.as_ref()?;
        // The text above draws its lines closer.
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.add_space(4.0);
        match ask {
            Ask::Craft(c) => {
                let pr = self.ws.page(&m.project).filter(|p| !p.trashed);
                let pr = pr.and_then(|p| p.project.as_ref());
                let now = CraftNow {
                    on: pr.is_some_and(|pr| pr.has_module(crate::project::Module::Craft)),
                    may: pr.is_some_and(|pr| !pr.read_only),
                    no_app: self.ws.settings.craft_on.is_empty(),
                };
                craft_card(ui, c, now)
            }
            Ask::Skills(k) => {
                let look = self.asks_look.as_ref().filter(|l| l.msg == m.id)?;
                skills_list(ui, k, &look.now)
            }
            Ask::Design(d) => design_card(ui, d, self.design_apps_ready()),
            // Its own buttons (`mockups_in_inbox`).
            Ask::Mockups(_) => None,
            Ask::Picker(k) => picker_card(ui, k, picker::automatic(&self.ws).len()),
            Ask::Consent(_) => {
                let look = self.asks_look.as_ref().filter(|l| l.msg == m.id)?;
                consent_list(ui, &look.consents)
            }
        }
    }

    /// Does what was `asked` on message `i`.
    pub(super) fn ask_answered(&mut self, i: usize, asked: Asked) {
        let m = &mut self.ws.inbox[i];
        m.read = true;
        let project = m.project.clone();
        self.dirty_since.get_or_insert_with(Instant::now);
        let saved = match (asked, &mut m.asks) {
            (Asked::CraftOn, Some(Ask::Craft(_))) => {
                let pr = self.ws.page_mut(&project).and_then(|p| p.project.as_mut());
                if let Some(pr) = pr.filter(|pr| !pr.read_only) {
                    pr.set_module(crate::project::Module::Craft, Some(true));
                }
                Ok(())
            }
            (Asked::CraftNo(no), Some(Ask::Craft(c))) => {
                let saved = start_asks::decline(&project, &c.tasks, no);
                if saved.is_ok() {
                    c.declined = no;
                }
                saved
            }
            (Asked::CraftApps, _) => {
                self.open_settings(crate::app::settings::SettingsTab::Craft);
                Ok(())
            }
            (Asked::See(k), Some(Ask::Skills(s))) => {
                if let Some(name) = s.skills.get(k).cloned() {
                    self.show_skill(&project, &name);
                }
                Ok(())
            }
            (Asked::Keep(k, yes), Some(Ask::Skills(s))) => {
                if !yes {
                    m.settled_at = 0;
                }
                match s.skills.get(k) {
                    Some(name) => start_asks::keep(&s.team, name, yes),
                    None => Ok(()),
                }
            }
            (Asked::DesignOpen, _) => {
                self.show_design_team();
                Ok(())
            }
            (Asked::DesignNo(no), Some(Ask::Design(d))) => {
                d.declined = no;
                Ok(())
            }
            (Asked::Manual(on), Some(Ask::Picker(k))) => {
                let changed = std::mem::take(&mut k.changed);
                let (to, projects) = match on {
                    true => (picker::Picker::Manual, picker::automatic(&self.ws)),
                    false => (picker::Picker::Auto, changed),
                };
                for id in &projects {
                    picker::choose(&mut self.ws, id, to);
                }
                if on {
                    self.ws.inbox[i].asks = Some(Ask::Picker(Picker { changed: projects }));
                }
                Ok(())
            }
            (Asked::Consent(k, yes), Some(Ask::Consent(_))) => {
                // As it was shown: other files are to be read first.
                let look = self.asks_look.take().filter(|l| l.msg == self.ws.inbox[i].id);
                if let Some(c) = look.and_then(|l| l.consents.into_iter().nth(k)) {
                    self.consent_said(&project, &c, yes);
                }
                Ok(())
            }
            _ => Ok(()),
        };
        // Read again at once, and on coming back from the skill's request.
        self.asks_look = None;
        self.inbox_look_again();
        if let Err(e) = saved {
            self.fail(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::github::Fetched;
    use crate::skills::scan::{Finding, Level, RULES, Report, Rule};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    type Drawn = Harness<'static, Option<Asked>>;

    fn drawn(width: f32, draw: impl Fn(&mut egui::Ui) -> Option<Asked> + 'static) -> Drawn {
        let mut h = Harness::builder().with_size([width, 700.0]).build_ui_state(
            move |ui, out: &mut Option<Asked>| {
                if crate::app::fonts_ready(ui)
                    && let Some(a) = draw(ui)
                {
                    *out = Some(a);
                }
            },
            None,
        );
        h.run_steps(4);
        h
    }

    fn click(h: &mut Drawn, label: &str) -> Option<Asked> {
        *h.state_mut() = None;
        h.get_by_label(label).click();
        h.run_steps(24);
        *h.state()
    }

    #[test]
    fn every_project_goes_to_manual_and_back() {
        let picker = |changed: &[&str], left| {
            let k = Picker { changed: changed.iter().map(|c| c.to_string()).collect() };
            drawn(640.0, move |ui| picker_card(ui, &k, left))
        };
        assert_eq!(click(&mut picker(&[], 2), "Passer en Manuel"), Some(Asked::Manual(true)));
        let mut h = picker(&["a", "b"], 0);
        h.get_by_label("2 projets sont passés en Manuel.");
        assert_eq!(click(&mut h, "Annuler"), Some(Asked::Manual(false)));
        // Changed on the screen Skills meanwhile.
        assert!(picker(&[], 0).query_by_label("Passer en Manuel").is_none());
    }

    /// Each skill has its answers; one answered says what became of it, and is changed on the
    /// screen Skills.
    #[test]
    fn a_consent_is_given_or_refused_for_each_skill() {
        use crate::skills::consent::{Key, Now};
        let card = |name: &str, now| Card {
            skill: Key { name: name.into(), repo: "o/r".into(), ..Default::default() },
            team: "Tests".into(),
            now,
            says: "Écrit des tests.".into(),
            found: vec![Rule::Network],
            stranger: true,
            altered: false,
            fingerprint: "f".into(),
        };
        for width in [640.0, 260.0] {
            let all = vec![card("a", Now::Refused), card("b", Now::Allowed), card("c", Now::Waiting)];
            let mut h = drawn(width, move |ui| consent_list(ui, &all));
            h.get_by_label_contains("Refusé pour ce projet");
            h.get_by_label_contains("Autorisé pour ce projet");
            assert!(h.get_by_label("Non").rect().right() <= width);
            assert_eq!(click(&mut h, "Autoriser"), Some(Asked::Consent(2, true)));
            assert_eq!(click(&mut h, "Non"), Some(Asked::Consent(2, false)));
        }
        for now in [Now::Danger, Now::Off, Now::Gone, Now::RefusedEverywhere] {
            let all = vec![card("a", now)];
            let h = drawn(640.0, move |ui| consent_list(ui, &all));
            assert!(h.query_by_label("Autoriser").is_none(), "{now:?}");
        }
    }

    fn craft(declined: bool, now: CraftNow) -> Drawn {
        let c = Craft { declined, ..Default::default() };
        drawn(640.0, move |ui| craft_card(ui, &c, now))
    }

    const OFF: CraftNow = CraftNow { on: false, may: true, no_app: true };

    #[test]
    fn craft_is_switched_on_or_refused() {
        let mut h = craft(false, OFF);
        assert_eq!(click(&mut h, "Activer Apps Craft"), Some(Asked::CraftOn));
        assert_eq!(click(&mut h, "Non merci"), Some(Asked::CraftNo(true)));
        // Refused: it can be taken back.
        let mut h = craft(true, OFF);
        assert!(h.query_by_label("Activer Apps Craft").is_none());
        assert_eq!(click(&mut h, "Annuler"), Some(Asked::CraftNo(false)));
        // A read-only project is left alone.
        let mut h = craft(false, CraftNow { may: false, ..OFF });
        assert_eq!(click(&mut h, "Activer Apps Craft"), None);
    }

    /// Switched on, from here or from the project's settings, even after « Non merci ».
    #[test]
    fn craft_on_only_asks_for_apps_when_there_is_none() {
        for declined in [false, true] {
            let mut h = craft(declined, CraftNow { on: true, ..OFF });
            assert!(h.query_by_label("Non merci").is_none());
            assert_eq!(click(&mut h, "Choisir les apps Craft"), Some(Asked::CraftApps));
        }
        let h = craft(false, CraftNow { on: true, may: true, no_app: false });
        assert!(h.query_by_label("Choisir les apps Craft").is_none());
    }

    #[test]
    fn the_design_apps_are_prepared_or_left_out() {
        let design = |declined, ready| {
            let d = Design { declined, ..Default::default() };
            drawn(320.0, move |ui| design_card(ui, &d, ready))
        };
        let mut h = design(false, false);
        for name in ["Préparer l'équipe Design", "Sans ces apps"] {
            assert!(h.get_by_label(name).rect().right() <= 320.0, "{name}");
        }
        assert_eq!(click(&mut h, "Préparer l'équipe Design"), Some(Asked::DesignOpen));
        assert_eq!(click(&mut h, "Sans ces apps"), Some(Asked::DesignNo(true)));
        let mut h = design(true, false);
        assert!(h.query_by_label("Préparer l'équipe Design").is_none());
        assert_eq!(click(&mut h, "Annuler"), Some(Asked::DesignNo(false)));
        // Installed since, even after « Sans ces apps ».
        let h = design(true, true);
        assert!(h.query_by_label("Annuler").is_none());
    }

    fn skills(now: &[SkillNow], width: f32) -> Drawn {
        let names = (0..now.len()).map(|i| format!("skill-{i}")).collect();
        let k = Skills { team: "dev".into(), name: "Dev".into(), skills: names };
        let now = now.to_vec();
        drawn(width, move |ui| skills_list(ui, &k, &now))
    }

    #[test]
    fn each_skill_is_seen_or_left_on_its_own() {
        let mut h = skills(&[SkillNow::Allowed, SkillNow::Waiting], 640.0);
        h.get_by_label("skill-0");
        assert_eq!(click(&mut h, "Voir ce skill"), Some(Asked::See(1)));
        assert_eq!(click(&mut h, "Garder ainsi"), Some(Asked::Keep(1, true)));
        // One button per skill, none for them all.
        let h = skills(&[SkillNow::Waiting; 3], 640.0);
        assert_eq!(h.query_all_by_label("Voir ce skill").count(), 3);
        assert!(h.query_by_label_contains("Tout est réglé").is_none());
    }

    #[test]
    fn a_skill_left_as_it_is_can_be_taken_back() {
        let mut h = skills(&[SkillNow::Allowed, SkillNow::Kept], 640.0);
        h.get_by_label("Tout est réglé : tu n'as plus rien à faire ici.");
        assert_eq!(click(&mut h, "Annuler"), Some(Asked::Keep(1, false)));
    }

    #[test]
    fn a_dangerous_or_missing_skill_can_only_be_left() {
        for now in [SkillNow::Danger, SkillNow::Missing] {
            let mut h = skills(&[now], 640.0);
            assert!(h.query_by_label("Voir ce skill").is_none(), "{now:?}");
            assert_eq!(click(&mut h, "Garder ainsi"), Some(Asked::Keep(0, true)));
        }
    }

    #[test]
    fn the_buttons_stay_within_a_narrow_message() {
        let h = skills(&[SkillNow::Waiting], 260.0);
        for name in ["Voir ce skill", "Garder ainsi"] {
            let r = h.get_by_label(name).rect();
            assert!(r.left() >= 0.0 && r.right() <= 260.0, "{name}: {r:?}");
        }
    }

    fn added(name: &str, level: Option<Level>, validated: bool) -> Added {
        let finding = |level| Finding {
            rule: Rule::Network,
            level,
            file: "a.sh".into(),
            line: 1,
            excerpt: "x".into(),
        };
        let scan = Report {
            rules: RULES,
            at: 0,
            fingerprint: "f".into(),
            findings: level.map(finding).into_iter().collect(),
            more: 0,
        };
        Added {
            fetched: Fetched {
                name: name.into(),
                repo: "o/r".into(),
                path: String::new(),
                commit: String::new(),
                reference: String::new(),
                added_at: 0,
                folder: String::new(),
                scan: Some(scan),
                autonomous: validated.then(|| "f".into()),
                facts: Default::default(),
            },
            description: String::new(),
            dir: format!("/s/{name}").into(),
        }
    }

    #[test]
    fn where_a_skill_stands_follows_its_validation_then_the_choice() {
        let all = [
            added("tdd", None, true),
            added("pdf", Some(Level::Review), false),
            added("bad", Some(Level::Danger), false),
        ];
        let kept = ["TDD".to_string(), "lint".to_string()];
        let open = Open::default();
        let now = |name: &str, kept: &[String]| skill_now(name, &all, &open, kept);
        // Allowed before « Garder ainsi »: allowed.
        assert_eq!(now("TDD", &kept), SkillNow::Allowed);
        assert_eq!(now("pdf", &kept), SkillNow::Waiting);
        assert_eq!(now("bad", &kept), SkillNow::Danger);
        assert_eq!(now("lint", &[]), SkillNow::Missing);
        assert_eq!(now("lint", &kept), SkillNow::Kept);
    }
}
