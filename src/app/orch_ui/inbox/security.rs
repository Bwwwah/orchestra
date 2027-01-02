//! A message about the scan of a project before a session (`preflight`): one card for each of
//! its points, with « Voir la ligne », « C'est normal » and « Corriger avec l'IA ».

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::model::InboxMsg;
use crate::preflight::known::{self, KIND};
use crate::preflight::points::{self, Now, Points, State};

/// The project's files are read again this often while the message is shown.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// The points of the message shown, as they were at the last look.
pub(in crate::app) struct SecurityLook {
    msg: String,
    at: Instant,
    now: Vec<Now>,
    handled: bool,
}

/// What a click on a point asks for, with its place in the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum PointAsked {
    See(usize),
    Accept(usize),
    /// « Annuler » after « C'est normal ».
    Undo(usize),
    Fix(usize),
}

/// The points, those already told by a former message last.
pub(super) fn points_list(ui: &mut egui::Ui, p: &Points, look: &SecurityLook) -> Option<PointAsked> {
    let mut asked = None;
    let intro = if look.handled {
        crate::tr!(
            "Tous les points sont traités : tu n'as plus rien à faire ici.",
            "Every point is dealt with: nothing left for you to do here."
        )
    } else {
        crate::tr!(
            "Voici où regarder et quoi faire :",
            "Here is where to look and what to do:"
        )
    };
    let color = if look.handled { palette::DONE } else { palette::TEXT_SECOND };
    line(ui, intro, typo::text(14.0), color);
    let mixed = p.list.iter().any(|x| !x.old);
    let mut told = false;
    for (i, (point, now)) in p.list.iter().zip(&look.now).enumerate() {
        if point.old && mixed && !told {
            told = true;
            let head = crate::tr!("Déjà signalé avant", "Already told before");
            line(ui, head, typo::semibold(typo::CAPTION), palette::TEXT_FAINT);
        }
        let card = |ui: &mut egui::Ui| point_card(ui, point, now);
        match ui.push_id(("security-point", i), card).inner {
            Some(Click::See) => asked = Some(PointAsked::See(i)),
            Some(Click::Accept) => asked = Some(PointAsked::Accept(i)),
            Some(Click::Undo) => asked = Some(PointAsked::Undo(i)),
            Some(Click::Fix) => asked = Some(PointAsked::Fix(i)),
            None => {}
        }
    }
    if p.more > 0 {
        let more = p.more;
        let said = crate::trf!(
            "… et {more} autre{s} point{s}, dans « Réglages du projet » › Sécurité.",
            "… and {more} more point{s}, in “Project settings” › Security.",
            s = crate::i18n::plural(more)
        );
        line(ui, &said, typo::text(13.0), palette::TEXT_FAINT);
    }
    asked
}

enum Click {
    See,
    Accept,
    Undo,
    Fix,
}

pub(super) fn line(ui: &mut egui::Ui, said: &str, font: egui::FontId, color: Color32) {
    // Written with Markdown's marks for the message in words.
    let said = RichText::new(said.replace('`', "")).font(font).color(color);
    ui.add(egui::Label::new(said).wrap());
}

fn point_card(ui: &mut egui::Ui, p: &points::Point, now: &Now) -> Option<Click> {
    let mut asked = None;
    egui::Frame::new()
        .fill(palette::BG)
        .stroke(egui::Stroke::new(1.0, palette::BORDER))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            let problem = p.known.problem;
            line(ui, problem.name(), typo::semibold(13.5), palette::TEXT);
            let mut place = p.known.file.clone();
            if let Some(n) = now.line {
                place.push_str(&crate::trf!(", ligne {n}", ", line {n}"));
            }
            line(ui, &place, typo::code(12.0), palette::TEXT_SECOND);
            match now.state {
                State::Accepted => {
                    let said = crate::tr!(
                        "Accepté : ce point n'est plus signalé, tant que sa ligne ne change pas.",
                        "Accepted: this point is no longer told, as long as its line doesn't change."
                    );
                    if kit::done_message(ui, said) {
                        asked = Some(Click::Undo);
                    }
                }
                State::Fixed => line(
                    ui,
                    crate::tr!(
                        "Corrigé : ce point n'est plus dans le dossier du projet.",
                        "Fixed: this point is no longer in the project's folder."
                    ),
                    typo::text(13.0),
                    palette::DONE,
                ),
                State::Waiting => {
                    let (what, risk, todo) = (&p.what, problem.risk(), problem.todo());
                    if !what.is_empty() {
                        let what = crate::trf!("Trouvé : {what}", "Found: {what}");
                        line(ui, &what, typo::text(13.0), palette::TEXT_SECOND);
                    }
                    let risk = crate::trf!("Risque : {risk}", "Risk: {risk}");
                    line(ui, &risk, typo::text(13.0), palette::TEXT_SECOND);
                    let todo = crate::trf!("À faire : {todo}", "What to do: {todo}");
                    line(ui, &todo, typo::text(13.0), palette::TEXT);
                    ui.add_space(2.0);
                    asked = waiting_buttons(ui, now);
                }
            }
        });
    asked
}

fn waiting_buttons(ui: &mut egui::Ui, now: &Now) -> Option<Click> {
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        let see = match now.line {
            Some(_) => crate::tr!("Voir la ligne", "See the line"),
            None => crate::tr!("Voir le fichier", "See the file"),
        };
        if kit::button(ui, see, false).clicked() {
            asked = Some(Click::See);
        }
        if kit::button(ui, crate::tr!("C'est normal", "It's normal"), false)
            .on_hover_text(crate::tr!(
                "Ne plus signaler ce point dans ce projet, tant que sa ligne ne change pas.",
                "No longer tell this point in this project, as long as its line doesn't change."
            ))
            .clicked()
        {
            asked = Some(Click::Accept);
        }
        let fix = crate::tr!("Corriger avec l'IA", "Fix with the AI");
        let fix = ui.add_enabled_ui(now.here, |ui| kit::accent_button(ui, fix)).inner;
        let fix = fix
            .on_hover_text(crate::tr!(
                "Ouvre l'IA du projet dans un terminal : elle explique d'abord et attend ton accord.",
                "Opens the project's AI in a terminal: it explains first and waits for your approval."
            ))
            .on_disabled_hover_text(crate::tr!(
                "Ce point n'a pas été retrouvé dans le dossier du projet : il est peut-être seulement dans la copie d'une session.",
                "This point wasn't found in the project's folder: it may only be in a session's copy."
            ));
        if fix.clicked() {
            asked = Some(Click::Fix);
        }
    });
    asked
}

impl NotesApp {
    /// Where the files of the project `id` are on this computer.
    pub(in crate::app) fn security_root(&self, id: &str) -> Option<std::path::PathBuf> {
        points::root_of(&self.ws.page(id)?.project.as_ref()?.folder)
    }

    /// Looks at the points of message `i`, shown, when it is due.
    pub(super) fn look_at_security(&mut self, ctx: &egui::Context, i: usize) {
        let m = &self.ws.inbox[i];
        let Some(p) = &m.security else {
            self.security_look = None;
            return;
        };
        ctx.request_repaint_after(LOOK_EVERY);
        let former = self.security_look.as_ref().filter(|l| l.msg == m.id);
        if former.is_some_and(|l| l.at.elapsed() < LOOK_EVERY) {
            return;
        }
        let known = known::of(&m.project);
        let now = p.now(&known, self.security_root(&m.project).as_deref());
        let handled = p.handled(&now, &known);
        self.security_look =
            Some(SecurityLook { msg: m.id.clone(), at: Instant::now(), now, handled });
        if handled && m.settled_at == 0 {
            self.ws.inbox[i].settle(crate::model::now_ms());
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// The security points of the project `id` changed: its messages with nothing left to do
    /// leave « À traiter ».
    pub(in crate::app) fn security_messages_changed(&mut self, id: &str) {
        self.security_look = None;
        let waits = |m: &InboxMsg| m.kind == KIND && m.project == id && m.settled_at == 0;
        if !self.ws.inbox.iter().any(|m| waits(m) && m.security.is_some()) {
            return;
        }
        let (known, root) = (known::of(id), self.security_root(id));
        for m in self.ws.inbox.iter_mut().filter(|m| waits(m)) {
            let Some(p) = &m.security else { continue };
            if p.handled(&p.now(&known, root.as_deref()), &known) {
                m.settle(crate::model::now_ms());
                self.dirty_since.get_or_insert_with(Instant::now);
            }
        }
    }

    /// Does what was `asked` on a point of message `i`.
    pub(super) fn security_point_asked(&mut self, ctx: &egui::Context, i: usize, asked: PointAsked) {
        let (PointAsked::See(k) | PointAsked::Accept(k) | PointAsked::Undo(k) | PointAsked::Fix(k)) = asked;
        let m = &self.ws.inbox[i];
        let project = m.project.clone();
        let Some(point) = m.security.as_ref().and_then(|p| p.list.get(k)) else { return };
        let mut point = point.known.clone();
        let look = self.security_look.as_ref().filter(|l| l.msg == m.id);
        let now = look.and_then(|l| l.now.get(k)).copied();
        // Other lines may have moved it since the message.
        point.line = now.map_or(point.line, |n| n.line);
        match asked {
            PointAsked::See(_) => self.see_point(&project, &point, now.is_some_and(|n| n.here)),
            PointAsked::Accept(_) | PointAsked::Undo(_) => {
                let saved = match asked {
                    PointAsked::Accept(_) => known::accept(&project, &point),
                    _ => known::undo_accept(&project, &point),
                };
                if matches!(asked, PointAsked::Undo(_)) {
                    self.ws.inbox[i].settled_at = 0;
                    self.inbox_look_again();
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
                if let Err(e) = saved {
                    self.fail(e);
                }
                self.security_changed(&project);
            }
            PointAsked::Fix(_) => {
                let (Some(root), Some(page)) = (self.security_root(&project), self.ws.page(&project)) else {
                    return;
                };
                let title = page.display_title();
                let prompt = points::fix_prompt(&title, &point, point.line);
                let title = crate::trf!("Sécurité · {title}", "Security · {title}");
                self.open_project_ai(ctx, &project, &title, &root.to_string_lossy(), prompt);
            }
        }
    }

    /// Opens the file of the point `k` at its line. `here`: it is in the project's folder;
    /// else the copies of the project's sessions are looked in first, the newest first.
    fn see_point(&mut self, project: &str, k: &known::Known, here: bool) {
        let copies = self.ws.runs.iter().rev().filter(|r| r.project == project && !r.worktree.is_empty());
        let mut roots: Vec<_> = copies.map(|r| std::path::PathBuf::from(&r.worktree)).collect();
        if let Some(root) = self.security_root(project) {
            roots.insert(if here { 0 } else { roots.len() }, root);
        }
        let Some((root, file)) = points::file_in(k, &roots) else {
            let file = &k.file;
            self.fail(crate::trf!("Fichier introuvable : {file}", "File not found: {file}"));
            return;
        };
        match crate::opener::open_at_line(&root, &file, k.line) {
            Ok(true) => {}
            // It opened at its top: say where to go.
            Ok(false) => {
                if let Some(n) = k.line {
                    self.ack(crate::trf!("Fichier ouvert : va à la ligne {n}.", "File opened: go to line {n}."));
                }
            }
            Err(e) => self.fail(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preflight::Problem;
    use crate::preflight::known::Known;
    use crate::preflight::points::Point;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn point(file: &str, line: Option<usize>, old: bool) -> Point {
        let problem = if line.is_some() { Problem::KeyInFile } else { Problem::EnvTracked };
        let known = Known { problem, file: file.into(), print: "x".into(), line };
        Point { known, what: "jeton GitHub dans ce fichier".into(), old, here: true }
    }

    type Shown = (bool, Points, SecurityLook, Option<PointAsked>);

    /// The points as drawn, each with its state and whether it is in the folder.
    fn shown(list: Vec<(Point, State, bool)>, more: usize, width: f32) -> Harness<'static, Shown> {
        let now = |(p, state, here): &(Point, State, bool)| Now { state: *state, here: *here, line: p.known.line };
        let look = SecurityLook {
            msg: "m".into(),
            at: Instant::now(),
            now: list.iter().map(now).collect(),
            handled: list.iter().all(|(_, s, _)| *s != State::Waiting),
        };
        let points = Points { list: list.into_iter().map(|(p, ..)| p).collect(), more };
        let mut h = Harness::builder().with_size([width, 900.0]).build_ui_state(
            |ui, (ready, points, look, asked): &mut Shown| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                if let Some(a) = points_list(ui, points, look) {
                    *asked = Some(a);
                }
            },
            (false, points, look, None),
        );
        h.run_steps(4);
        h
    }

    fn click(h: &mut Harness<'static, Shown>, label: &str) -> Option<PointAsked> {
        h.state_mut().3 = None;
        h.get_by_label(label).click();
        h.run_steps(24);
        h.state().3
    }

    #[test]
    fn a_waiting_point_says_what_it_is_and_has_its_three_buttons() {
        let mut h = shown(vec![(point("src/k.txt", Some(3), false), State::Waiting, true)], 0, 700.0);
        h.get_by_label("Clé dans un fichier");
        h.get_by_label("src/k.txt, ligne 3");
        h.get_by_label("Risque : Toute personne qui a accès au dépôt peut se servir de cette clé.");
        assert_eq!(click(&mut h, "Voir la ligne"), Some(PointAsked::See(0)));
        assert_eq!(click(&mut h, "C'est normal"), Some(PointAsked::Accept(0)));
        assert_eq!(click(&mut h, "Corriger avec l'IA"), Some(PointAsked::Fix(0)));
    }

    #[test]
    fn an_accepted_point_can_be_undone_and_a_fixed_one_asks_nothing() {
        let list = vec![
            (point("a.txt", Some(1), false), State::Fixed, false),
            (point("b.txt", Some(2), false), State::Accepted, true),
        ];
        let mut h = shown(list, 0, 700.0);
        h.get_by_label("Tous les points sont traités : tu n'as plus rien à faire ici.");
        h.get_by_label("Corrigé : ce point n'est plus dans le dossier du projet.");
        for gone in ["Voir la ligne", "C'est normal", "Corriger avec l'IA"] {
            assert!(h.query_by_label(gone).is_none(), "{gone}");
        }
        assert_eq!(click(&mut h, "Annuler"), Some(PointAsked::Undo(1)));
    }

    /// Without a line, the button speaks of the file; the AI isn't sent after what the
    /// project's folder doesn't have.
    #[test]
    fn a_point_only_in_a_copy_is_not_given_to_the_ai() {
        let mut h = shown(vec![(point(".env", None, false), State::Waiting, false)], 0, 700.0);
        assert_eq!(click(&mut h, "Corriger avec l'IA"), None);
        assert_eq!(click(&mut h, "Voir le fichier"), Some(PointAsked::See(0)));
    }

    #[test]
    fn points_already_told_come_under_their_title_and_the_others_are_counted() {
        let w = State::Waiting;
        let list = vec![(point("a.txt", Some(1), false), w, true), (point("b.txt", Some(2), true), w, true)];
        let h = shown(list, 2, 700.0);
        let head = h.get_by_label("Déjà signalé avant").rect();
        assert!(h.get_by_label("a.txt, ligne 1").rect().bottom() < head.top());
        assert!(h.get_by_label("b.txt, ligne 2").rect().top() > head.bottom());
        h.get_by_label("… et 2 autres points, dans « Réglages du projet » › Sécurité.");
        // A reminder holds only those: no title.
        let h = shown(vec![(point("b.txt", Some(2), true), w, true)], 0, 700.0);
        assert!(h.query_by_label("Déjà signalé avant").is_none());
    }

    #[test]
    fn the_buttons_stay_within_a_narrow_message() {
        let long = format!("{}clé.txt", "un-dossier-au-nom-tres-long/".repeat(5));
        let h = shown(vec![(point(&long, Some(3), false), State::Waiting, true)], 0, 300.0);
        for name in ["Voir la ligne", "C'est normal", "Corriger avec l'IA"] {
            let r = h.get_by_label(name).rect();
            assert!(r.left() >= 0.0 && r.right() <= 300.0, "{name}: {r:?}");
        }
    }
}
