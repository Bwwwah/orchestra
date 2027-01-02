//! « Autoriser » or « Non » for a skill that needs the person's consent in a project
//! (`skills::consent`): what it is for, for which team, and what the check found, in plain
//! words. The same rows show in the message of the inbox and on the screen Skills, « 1 skill
//! attend ton accord », where a refusal is changed too.

use super::clean::text;
use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::skills::autonomous::{Open, Refused};
use crate::skills::consent::{self, Card, Key, Now};
use crate::skills::github::{self, Added};

/// The cards are read again this often while shown.
const LOOK_EVERY: Duration = Duration::from_secs(3);
/// The kinds of points named; the others are counted.
const FOUND_SHOWN: usize = 4;

/// The cards of a project on the screen Skills, as they were at the last look.
pub(super) struct Look {
    project: String,
    at: Instant,
    cards: Vec<Card>,
    open: Open,
}

/// What isn't known of a skill from `repo`, whose author is a `stranger` or whose files may be
/// `altered`, in plain words.
fn unknown(stranger: bool, altered: bool, repo: &str) -> Vec<String> {
    let mut said = Vec::new();
    if stranger {
        said.push(if repo.is_empty() {
            crate::tr!(
                "Il vient d'un dossier de cet ordinateur : Orchestra ne connaît pas son auteur.",
                "It comes from a folder of this computer: Orchestra doesn't know its author."
            )
            .into()
        } else {
            let from = cut_chars(repo, 60);
            crate::trf!(
                "Orchestra ne connaît pas son auteur ({from}).",
                "Orchestra doesn't know its author ({from})."
            )
        });
    }
    if altered {
        said.push(
            crate::tr!(
                "Rien ne dit que ses fichiers sont ceux de son auteur.",
                "Nothing says that its files are its author's."
            )
            .into(),
        );
    }
    said
}

/// `unknown` for the skill `f`, before it is switched on in a project.
pub(super) fn unknown_of(f: &github::Fetched) -> Vec<String> {
    unknown(!crate::skills::auto::known_author(f), consent::altered(f), &f.repo)
}

/// What the check found and what isn't known of the skill, in plain words.
fn why(c: &Card) -> String {
    let mut said = Vec::new();
    if !c.found.is_empty() {
        let mut points: Vec<String> =
            c.found.iter().take(FOUND_SHOWN).map(|r| r.label().to_string()).collect();
        if let more @ 1.. = c.found.len().saturating_sub(FOUND_SHOWN) {
            points.push(crate::trf!("{more} de plus", "{more} more"));
        }
        let points = points.join(" ; ");
        said.push(crate::trf!("Le contrôle a relevé : {points}.", "The check found: {points}."));
    }
    said.extend(unknown(c.stranger, c.altered, &c.skill.repo));
    if c.found.is_empty() {
        said.push(
            crate::tr!("Le contrôle n'a rien relevé.", "The check found nothing.").into(),
        );
    }
    said.join(" ")
}

/// What became of a skill that no longer waits, in the inbox.
fn became(now: Now) -> Option<(&'static str, Color32)> {
    Some(match now {
        Now::Waiting => return None,
        Now::Allowed => (
            crate::tr!(
                "Autorisé pour ce projet : les prochaines sessions pourront s'en servir.",
                "Allowed for this project: the next sessions can use it."
            ),
            palette::DONE,
        ),
        Now::Refused => (
            crate::tr!(
                "Refusé pour ce projet, et ce ne sera plus demandé. Ça se change dans Réglages › Skills.",
                "Refused for this project, and it won't be asked again. This is changed in Settings › Skills."
            ),
            palette::TEXT_SECOND,
        ),
        Now::RefusedEverywhere => (
            crate::tr!(
                "Refusé pour tous tes projets. Ça se change dans Réglages › Skills, menu du skill.",
                "Refused for all your projects. This is changed in Settings › Skills, in the skill's menu."
            ),
            palette::TEXT_SECOND,
        ),
        Now::Danger => (
            crate::tr!(
                "Le contrôle y trouve maintenant un danger : il ne peut pas être autorisé.",
                "The check now finds a danger in it: it can't be allowed."
            ),
            palette::BLOCKED,
        ),
        Now::Off => (
            crate::tr!(
                "Il est éteint dans ce projet : il n'y a plus rien à autoriser.",
                "It is switched off in this project: there is nothing left to allow."
            ),
            palette::TEXT_SECOND,
        ),
        Now::Gone => (
            crate::tr!(
                "Ce skill n'est plus dans Orchestra sur cet ordinateur.",
                "This skill is no longer in Orchestra on this computer."
            ),
            palette::TEXT_SECOND,
        ),
    })
}

/// A skill, and « Autoriser » (true) or « Non » (false) while it waits. `refused`: one that was
/// refused can be allowed from here.
pub(in crate::app) fn row(ui: &mut egui::Ui, c: &Card, refused: bool) -> Option<bool> {
    let mut asked = None;
    let frame = egui::Frame::new()
        .fill(palette::AI_ROW)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 12));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        let name = RichText::new(cut_chars(&c.skill.name, 80)).font(typo::semibold(13.5));
        ui.add(egui::Label::new(name.color(palette::TEXT)).wrap());
        let says = cut_chars(c.says.trim(), 220);
        if !says.is_empty() {
            text(ui, says, 13.0, palette::TEXT_SECOND);
        }
        let changes = refused && c.now == Now::Refused;
        if let Some((said, ink)) = became(c.now).filter(|_| !changes) {
            text(ui, said, 13.0, ink);
            return;
        }
        if !c.team.is_empty() {
            let team = cut_chars(&c.team, 60);
            let said = crate::trf!("Pour l'équipe {team}.", "For the team {team}.");
            text(ui, said, typo::CAPTION, palette::TEXT_FAINT);
        }
        let ink = if c.found.is_empty() { palette::TEXT_SECOND } else { palette::BLOCKED };
        text(ui, why(c), 13.0, ink);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            let yes = kit::accent_button(ui, crate::tr!("Autoriser", "Allow"));
            let yes = yes.on_hover_text(crate::tr!(
                "Pour ce projet seulement. L'IA pourra lire ses consignes ; aucun outil ne lui est permis en plus.",
                "For this project only. The AI may read its instructions; no other tool is allowed to it."
            ));
            if yes.clicked() {
                asked = Some(true);
            }
            if changes {
                return;
            }
            let no = kit::button(ui, crate::tr!("Non", "No"), false).on_hover_text(crate::tr!(
                "L'IA s'en passe dans ce projet, et ce ne sera plus demandé.",
                "The AI does without it in this project, and it won't be asked again."
            ));
            if no.clicked() {
                asked = Some(false);
            }
        });
    });
    asked
}

fn title(n: usize) -> String {
    match n {
        1 => crate::tr!("1 skill attend ton accord", "1 skill waits for your consent").into(),
        n => crate::trf!("{n} skills attendent ton accord", "{n} skills wait for your consent"),
    }
}

/// On the screen Skills: the skills that wait for an answer, then those refused. The skill
/// answered, by its place, and the answer.
pub(super) fn cards(ui: &mut egui::Ui, all: &[Card]) -> Option<(usize, bool)> {
    let mut asked = None;
    let waiting = all.iter().filter(|c| c.now == Now::Waiting).count();
    for (now, n) in [(Now::Waiting, waiting), (Now::Refused, all.len() - waiting)] {
        if n == 0 {
            continue;
        }
        let mut frame = kit::card_frame();
        if now == Now::Waiting {
            let edge = egui::Stroke::new(1.0, palette::AI_BORDER);
            frame = frame.fill(palette::AI_CARD).stroke(edge);
        }
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            let head = match now {
                Now::Waiting => title(n),
                _ => crate::tr!("Refusés pour ce projet", "Refused for this project").into(),
            };
            let head = RichText::new(head).font(typo::title(typo::CARD_TITLE));
            ui.add(egui::Label::new(head.color(palette::TEXT)).wrap());
            if now == Now::Waiting {
                let said = crate::tr!(
                    "L'IA voulait s'en servir ici. Ses tâches n'attendent pas : elles se font sans.",
                    "The AI wanted to use them here. Its tasks don't wait: they are done without."
                );
                text(ui, said, 13.0, palette::TEXT_SECOND);
            }
            for (i, c) in all.iter().enumerate().filter(|(_, c)| c.now == now) {
                let said = ui.push_id(("consent", i), |ui| row(ui, c, true)).inner;
                asked = said.map(|yes| (i, yes)).or(asked);
            }
        });
        ui.add_space(8.0);
    }
    asked
}

/// The card of the skill `key`; what it does is in plain words when Orchestra knows it.
fn card(added: &[Added], open: &Open, key: &Key, team: &str) -> Card {
    plain(added, consent::card(added, open, key, team))
}

fn plain(added: &[Added], c: Card) -> Card {
    let a = added.iter().find(|a| c.skill.is(&a.fetched));
    match a.and_then(plain_summary) {
        Some(says) => Card { says: says.into(), ..c },
        None => c,
    }
}

impl NotesApp {
    /// What the project `id` lets its sessions read; None: it is no longer there.
    pub(in crate::app) fn open_of(&self, id: &str) -> Option<Open> {
        let page = self.ws.page(id).filter(|p| !p.trashed)?;
        Some(Open::of(id, page.project.as_ref()?))
    }

    /// The card of the skill `a` in its window, on in the project `id` shown, when it waits for
    /// the person's answer there or was refused. Its name and what it does are just above.
    pub(super) fn consent_of(&self, id: &str, a: &Added) -> Option<Card> {
        let look = self.skill_add.consents.as_ref().filter(|l| l.project == id)?;
        let c = consent::card(&self.skill_add.added, &look.open, &Key::of(&a.fetched), "");
        let asks = matches!(c.now, Now::Waiting | Now::Refused | Now::RefusedEverywhere);
        asks.then(|| Card { says: String::new(), ..c })
    }

    /// The cards of the skills `keys`, asked about for `team` in the project `id`. Reads the
    /// files of every skill.
    pub(in crate::app) fn consent_cards(&self, id: &str, keys: &[Key], team: &str) -> Vec<Card> {
        let added = github::added(&github::store_dir());
        let open = self.open_of(id).unwrap_or_default();
        keys.iter().map(|k| card(&added, &open, k, team)).collect()
    }

    /// Looks at the skills asked about in the project `shown`, when it is due.
    pub(super) fn look_at_consents(&mut self, ctx: &egui::Context, shown: Option<&str>) {
        let Some(id) = shown else {
            self.skill_add.consents = None;
            return;
        };
        ctx.request_repaint_after(LOOK_EVERY);
        let former = self.skill_add.consents.as_ref();
        if former.is_some_and(|l| l.project == id && l.at.elapsed() < LOOK_EVERY) {
            return;
        }
        let added = &self.skill_add.added;
        let open = self.open_of(id).unwrap_or_default();
        let cards = consent::cards(added, &open).into_iter().map(|c| plain(added, c)).collect();
        let look = Look { project: id.into(), at: Instant::now(), cards, open };
        self.skill_add.consents = Some(look);
    }

    /// The cards of the last look for the project `id`, and what it let its sessions read then.
    pub(super) fn consents_shown(&self, id: &str) -> (Vec<Card>, Open) {
        let look = self.skill_add.consents.as_ref().filter(|l| l.project == id);
        look.map(|l| (l.cards.clone(), l.open.clone())).unwrap_or_default()
    }

    /// The person switched the skill `a` on in the project `id`, its files being those `shown`:
    /// the AIs working alone there may read it. When its files just changed, it waits for
    /// « Autoriser », and its card says so.
    pub(super) fn allowed_by_switch(&mut self, id: &str, a: &Added, shown: &str) {
        if let Err(Refused::Io(e)) = consent::switched_on(id, a, shown) {
            self.fail(e);
        }
    }

    /// The person's click on the card `c` of the project `id`: « Autoriser » (`yes`) or « Non ».
    pub(in crate::app) fn consent_said(&mut self, id: &str, c: &Card, yes: bool) {
        // Checked again if its files changed since they were shown.
        let added = github::added(&github::store_dir());
        let name = &c.skill.name;
        let got = match added.iter().find(|a| c.skill.is(&a.fetched)) {
            Some(a) => consent::answer(id, a, &c.fingerprint, yes),
            None => Ok(()),
        };
        self.skill_add.added = added;
        // Read again at once.
        self.skill_add.consents = None;
        self.skill_add.shelf = Default::default();
        self.inbox_look_again();
        match got {
            Ok(()) => {}
            Err(Refused::Danger) => self.fail(crate::trf!(
                "« {name} » ne peut pas être autorisé : le contrôle y a trouvé un danger.",
                "« {name} » can't be allowed: the check found a danger in it."
            )),
            Err(Refused::NotScanned | Refused::Changed) => self.fail(crate::trf!(
                "Les fichiers de « {name} » viennent de changer : relis ce que le contrôle a trouvé, puis réponds.",
                "The files of « {name} » just changed: read again what the check found, then answer."
            )),
            Err(Refused::Io(e)) => self.fail(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::scan::Rule;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn waiting(name: &str, now: Now) -> Card {
        Card {
            skill: Key { name: name.into(), repo: "someone/skills".into(), ..Default::default() },
            team: "Tests".into(),
            now,
            says: "Écrit des tests.".into(),
            found: vec![Rule::Network],
            stranger: true,
            altered: false,
            fingerprint: "f".into(),
        }
    }

    type Out = Option<(usize, bool)>;

    fn drawn(all: Vec<Card>, width: f32) -> Harness<'static, Out> {
        let mut h = Harness::builder().with_size([width, 900.0]).build_ui_state(
            move |ui, out: &mut Out| {
                if crate::app::fonts_ready(ui)
                    && let Some(a) = cards(ui, &all)
                {
                    *out = Some(a);
                }
            },
            None,
        );
        h.run_steps(4);
        h
    }

    fn click(h: &mut Harness<'static, Out>, label: &str) -> Out {
        *h.state_mut() = None;
        h.get_by_label(label).click();
        h.run_steps(24);
        *h.state()
    }

    #[test]
    fn a_skill_that_waits_is_allowed_or_refused() {
        for width in [900.0, 280.0] {
            let mut h = drawn(vec![waiting("vitest", Now::Waiting)], width);
            h.get_by_label("1 skill attend ton accord");
            for said in ["Écrit des tests.", "Pour l'équipe Tests."] {
                h.get_by_label(said);
            }
            h.get_by_label(
                "Le contrôle a relevé : Accède à Internet. Orchestra ne connaît pas son auteur (someone/skills).",
            );
            for name in ["Autoriser", "Non"] {
                let r = h.get_by_label(name).rect();
                assert!(r.left() >= 0.0 && r.right() <= width, "{name}: {r:?}");
            }
            assert_eq!(click(&mut h, "Autoriser"), Some((0, true)));
            assert_eq!(click(&mut h, "Non"), Some((0, false)));
        }
    }

    /// A refusal is changed there, and takes no part in the count of those that wait.
    #[test]
    fn a_refusal_can_be_changed() {
        let all = vec![waiting("a", Now::Waiting), waiting("b", Now::Waiting), waiting("c", Now::Refused)];
        let h = drawn(all, 900.0);
        h.get_by_label("2 skills attendent ton accord");
        assert_eq!(h.query_all_by_label("Non").count(), 2);
        let mut h = drawn(vec![waiting("c", Now::Refused)], 900.0);
        assert!(h.query_by_label_contains("ton accord").is_none());
        h.get_by_label("Refusés pour ce projet");
        assert!(h.query_by_label("Non").is_none());
        assert_eq!(click(&mut h, "Autoriser"), Some((0, true)));
        assert!(drawn(vec![], 900.0).query_by_label("Autoriser").is_none());
    }

    #[test]
    fn what_is_not_known_is_said() {
        let c = waiting("a", Now::Waiting);
        let clean = Card { found: vec![], altered: true, ..c.clone() };
        assert_eq!(
            why(&clean),
            "Orchestra ne connaît pas son auteur (someone/skills). Rien ne dit que ses fichiers sont ceux de son auteur. Le contrôle n'a rien relevé."
        );
        let rules = [Rule::Network, Rule::Upload, Rule::Privilege, Rule::DynamicCode, Rule::Program, Rule::Hooks];
        let many = Card { found: rules.to_vec(), ..c };
        assert!(why(&many).contains("; 2 de plus."), "{}", why(&many));
    }
}
