//! Selecting several tasks in « Par tâche »: a violet box takes the place of the one that
//! finishes a task, so that no click finishes one. What is selected is kept while the app
//! runs, never saved.

use super::task_cards::Board;
use super::*;
use crate::app::parts::kit;
use crate::app::style::palette;
use crate::project::Step;
use std::collections::BTreeSet;

/// A selection box.
const BOX: f32 = 20.0;

/// The tasks selected in a project, while the mode is on.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Selection {
    pub ids: BTreeSet<String>,
    /// The last one clicked: where a click with Shift starts from.
    from: Option<String>,
}

fn key(page_id: &str) -> egui::Id {
    egui::Id::unique(("task-selection", page_id))
}

/// The selection in project `page_id`; None: the mode is off.
pub(super) fn load(ctx: &egui::Context, page_id: &str) -> Option<Selection> {
    ctx.data(|d| d.get_temp(key(page_id)))
}

pub(super) fn store(ctx: &egui::Context, page_id: &str, selection: Option<Selection>) {
    ctx.data_mut(|d| match selection {
        Some(s) => {
            d.insert_temp(key(page_id), s);
        }
        None => d.remove::<Selection>(key(page_id)),
    });
}

/// Turns the mode on, with nothing selected, or off.
pub(super) fn toggle(ctx: &egui::Context, page_id: &str) {
    let to = load(ctx, page_id).is_none().then(Selection::default);
    store(ctx, page_id, to);
}

/// Whether Escape was pressed for the mode, and not to close a menu.
pub(super) fn escaped(ctx: &egui::Context) -> bool {
    !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

/// How many of `ids` are selected.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    None,
    Some,
    All,
}

impl Selection {
    /// Leaves out the tasks that are gone.
    pub fn keep(&mut self, pr: &Project) {
        self.ids.retain(|id| pr.steps.iter().any(|s| s.id == *id));
    }

    fn part(&self, ids: &[String]) -> Part {
        match ids.iter().filter(|id| self.ids.contains(*id)).count() {
            0 => Part::None,
            n if n == ids.len() => Part::All,
            _ => Part::Some,
        }
    }

    /// A click on the box of `ids` (a task, or those of a group): all of them selected, or none
    /// when they all were. With `shift`, everything from the last click to them in `order`, the
    /// tasks that can be selected as they are shown.
    fn click(&mut self, order: &[String], ids: &[String], shift: bool) {
        let at = |id: &String| order.iter().position(|x| x == id);
        let from = self.from.as_ref().and_then(at).filter(|_| shift);
        if let Some(from) = from {
            let run = ids.iter().filter_map(at).chain([from]);
            let (first, last) = run.fold((from, from), |(a, b), i| (a.min(i), b.max(i)));
            self.ids.extend(order[first..=last].iter().cloned());
            return;
        }
        if self.part(ids) == Part::All {
            self.ids.retain(|id| !ids.contains(id));
        } else {
            self.ids.extend(ids.iter().cloned());
        }
        self.from = ids.first().cloned();
    }
}

/// Why `s` can't be selected; None: it can.
pub(super) fn locked(b: &Board, s: &Step) -> Option<String> {
    if s.status == StepStatus::Done {
        let said = crate::tr!("Cette tâche est finie.", "This task is finished.");
        return Some(said.into());
    }
    if let Some(ai) = tasks::at_work(b.sessions, s) {
        return Some(crate::trf!(
            "{ai} s'occupe de cette tâche : tu pourras la sélectionner quand l'IA aura fini.",
            "{ai} is at work on this task: you can select it once the AI is done."
        ));
    }
    if s.awaiting_choice() {
        let said = crate::tr!(
            "Cette tâche attend le choix d'une maquette : choisis-la d'abord.",
            "This task waits for a mockup to be chosen: choose it first."
        );
        return Some(said.into());
    }
    s.awaiting_merge().then(|| {
        crate::tr!(
            "Cette tâche attend la fusion : il n'y a plus rien d'autre à y changer.",
            "This task waits for the merge: there is nothing else left to change."
        )
        .into()
    })
}

/// The box of task `s`, for `selection`.
pub(super) fn task_box(ui: &mut egui::Ui, b: &Board, s: &Step, selection: &mut Selection) {
    let ids = std::slice::from_ref(&s.id);
    let part = selection.part(ids);
    // One an AI took since it was selected can still be taken out.
    let why = locked(b, s).filter(|_| part == Part::None);
    if select_box(ui, part, why.as_deref(), &s.title) {
        click(ui, b, s, selection);
    }
}

/// A click on the box or the title of task `s`.
pub(super) fn click(ui: &egui::Ui, b: &Board, s: &Step, selection: &mut Selection) {
    let shift = ui.input(|i| i.modifiers.shift);
    if selection.ids.contains(&s.id) || b.selectable.contains(&s.id) {
        selection.click(&b.selectable, std::slice::from_ref(&s.id), shift);
    }
}

/// The box of the group `title`: its sub-tasks `subs` that can be selected.
pub(super) fn group_box(
    ui: &mut egui::Ui,
    b: &Board,
    title: &str,
    subs: &[&Step],
    selection: &mut Selection,
) {
    let free = |s: &&&Step| b.selectable.contains(&s.id);
    let ids: Vec<String> = subs.iter().filter(free).map(|s| s.id.clone()).collect();
    let none = crate::tr!(
        "Aucune sous-tâche à sélectionner : elles sont finies, prises par une IA ou en attente de fusion.",
        "No sub-task to select: they are finished, taken by an AI or waiting for the merge."
    );
    if select_box(ui, selection.part(&ids), ids.is_empty().then_some(none), title) {
        let shift = ui.input(|i| i.modifiers.shift);
        selection.click(&b.selectable, &ids, shift);
    }
}

/// The box that selects the task `name`, outside a project's page. Whether it was clicked.
pub(in crate::app) fn pick_box(ui: &mut egui::Ui, on: bool, why: Option<&str>, name: &str) -> bool {
    select_box(ui, if on { Part::All } else { Part::None }, why, name)
}

/// A violet box: full with a check when all is selected, with a dash when some is, else its
/// outline. Grey when it can't be selected, with `why` on hover. Whether it was clicked.
fn select_box(ui: &mut egui::Ui, part: Part, why: Option<&str>, name: &str) -> bool {
    let free = why.is_none();
    let sense = if free { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(BOX), sense);
    let p = ui.painter();
    let c = rect.center();
    let line = |points: &[(f32, f32)]| {
        let points = points.iter().map(|&(x, y)| c + egui::vec2(x, y)).collect();
        p.add(egui::Shape::line(points, egui::Stroke::new(2.0, palette::ON_ACCENT)));
    };
    if part != Part::None {
        p.rect_filled(rect, 6.0, palette::ACCENT);
    }
    match part {
        Part::All => line(&[(-4.5, 0.0), (-1.5, 3.5), (5.0, -3.5)]),
        Part::Some => line(&[(-4.5, 0.0), (4.5, 0.0)]),
        Part::None => {
            let ink = if !free {
                palette::BUTTON_BORDER
            } else if r.hovered() {
                palette::ACCENT_LIGHT
            } else {
                palette::ACCENT
            };
            p.rect_stroke(rect, 6.0, (1.5, ink), egui::StrokeKind::Inside);
        }
    }
    if r.has_focus() {
        let ring = (1.5, palette::ACCENT_LIGHT);
        p.rect_stroke(rect.expand(2.0), 8.0, ring, egui::StrokeKind::Outside);
    }
    let on = part == Part::All;
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, free, on, name));
    match why {
        Some(why) => {
            r.on_hover_text(why);
            false
        }
        None => r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(),
    }
}

/// Over the cards: « Tout sélectionner », then a button per team that has tasks to select. A
/// click on one whose tasks are all selected takes them out.
pub(super) fn quick_picks(ui: &mut egui::Ui, b: &Board, selection: &mut Selection) {
    if b.selectable.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        let all = if selection.part(&b.selectable) == Part::All {
            crate::tr!("Tout désélectionner", "Deselect all")
        } else {
            crate::tr!("Tout sélectionner", "Select all")
        };
        if kit::button(ui, all, false).clicked() {
            selection.click(&b.selectable, &b.selectable, false);
        }
        for t in b.teams {
            let of = |id: &&String| {
                let s = b.pr.steps.iter().find(|s| s.id == **id);
                s.is_some_and(|s| s.team_id.as_ref() == Some(&t.id))
            };
            let ids: Vec<String> = b.selectable.iter().filter(of).cloned().collect();
            if ids.is_empty() {
                continue;
            }
            let label = format!("{} · {}", t.name, ids.len());
            let r = if selection.part(&ids) == Part::All {
                kit::accent_button(ui, &label)
            } else {
                kit::button(ui, &label, false)
            };
            let help = crate::trf!(
                "Sélectionner les tâches de l'équipe {}",
                "Select the tasks of the {} team",
                t.name
            );
            if r.on_hover_text(help).clicked() {
                selection.click(&b.selectable, &ids, false);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::team_steps::Asked;
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    struct Tested {
        pr: Project,
        sessions: Vec<StepSession>,
        asked: Option<Asked>,
    }

    /// « Relire », « Export » split into « Maquette » (Design), « Code » and « Reste »
    /// (Développement), then « Publier », in selection mode.
    fn harness(change: impl FnOnce(&mut Tested, &[String])) -> (Harness<'static, Tested>, Vec<String>) {
        let mut pr = Project::default();
        let mut ids = vec![pr.add_step("Relire", "moi")];
        let g = pr.add_group("Export", None);
        for (title, team) in [("Maquette", "design"), ("Code", "dev"), ("Reste", "dev")] {
            let id = pr.add_step(title, "moi");
            pr.set_step_team(&id, Some(team));
            assert!(pr.set_step_group(&id, Some(&g), &[]));
            ids.push(id);
        }
        ids.push(pr.add_step("Publier", "moi"));
        let mut state = Tested { pr, sessions: vec![], asked: None };
        change(&mut state, &ids);
        let teams = crate::teams::defaults();
        let mut h = Harness::builder().with_size([1000.0, 900.0]).build_ui_state(
            move |ui, s: &mut Tested| {
                if !crate::app::fonts_ready(ui) {
                    toggle(ui.ctx(), "p");
                    return;
                }
                let mut b = Board {
                    page_id: "p",
                    pr: &s.pr,
                    teams: &teams,
                    sessions: &s.sessions,
                    me: "",
                    versions: true,
                    debates: &[],
                    busy: vec![],
                    selectable: vec![],
                };
                let got = task_cards::selecting(ui, &mut b, &mut |_, _, _| {});
                s.asked = got.or(s.asked.take());
            },
            state,
        );
        h.run();
        (h, ids)
    }

    fn click(h: &mut Harness<'static, Tested>, name: &str) {
        h.get_by_role_and_label(egui::Role::CheckBox, name).click();
        h.run_steps(24);
    }

    fn press(h: &mut Harness<'static, Tested>, name: &str) {
        h.get_by_label(name).click();
        h.run_steps(24);
    }

    /// The titles selected, in the project's order.
    fn selected(h: &Harness<'static, Tested>) -> String {
        let s = load(&h.ctx, "p").expect("the mode is on");
        let steps = h.state().pr.steps.iter().filter(|x| s.ids.contains(&x.id));
        steps.map(|x| x.title.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_click_selects_and_never_finishes_a_task() {
        let (mut h, _) = harness(|_, _| {});
        click(&mut h, "Relire");
        assert_eq!(selected(&h), "Relire");
        // Its title too.
        h.get_by_role_and_label(egui::Role::Label, "Publier").click();
        h.run_steps(24);
        assert_eq!(selected(&h), "Relire Publier");
        click(&mut h, "Relire");
        assert_eq!(selected(&h), "Publier");
        assert_eq!(h.state().asked, None);
        assert!(h.state().pr.steps.iter().all(|s| s.status == StepStatus::Todo));
        let size = h.get_by_role_and_label(egui::Role::CheckBox, "Relire").rect().size();
        assert_eq!(size, egui::Vec2::splat(20.0));
    }

    #[test]
    fn a_group_selects_its_open_sub_tasks() {
        let (mut h, _) = harness(|s, ids| {
            crate::teams::finish(&mut s.pr, &ids[1]);
        });
        click(&mut h, "Export");
        assert_eq!(selected(&h), "Code Reste");
        click(&mut h, "Code");
        assert_eq!(selected(&h), "Reste");
        // Some of them: the click takes the others.
        click(&mut h, "Export");
        assert_eq!(selected(&h), "Code Reste");
        click(&mut h, "Export");
        assert_eq!(selected(&h), "");
    }

    #[test]
    fn what_can_t_be_changed_isn_t_selected_and_says_why() {
        let (mut h, _) = harness(|s, ids| {
            s.pr.set_step_team(&ids[0], Some(crate::teams::MERGE));
            let step = ids[2].clone();
            s.sessions.push(StepSession { step, ai: "Codex".into(), ..Default::default() });
            crate::teams::finish(&mut s.pr, &ids[1]);
        });
        for (name, why) in [
            ("Relire", "Cette tâche attend la fusion"),
            ("Code", "Codex s'occupe de cette tâche"),
            ("Maquette", "Cette tâche est finie."),
        ] {
            click(&mut h, name);
            assert_eq!(selected(&h), "", "{name}");
            let node = h.get_by_role_and_label(egui::Role::CheckBox, name);
            assert!(node.accesskit_node().is_disabled(), "{name}");
            node.hover();
            h.run_steps(60);
            h.get_by_label_contains(why);
        }
        press(&mut h, "Tout sélectionner");
        assert_eq!(selected(&h), "Reste Publier");
    }

    #[test]
    fn all_are_selected_at_once_or_a_team_s() {
        let (mut h, _) = harness(|_, _| {});
        // A team without a task has no button.
        assert!(h.query_by_label_contains("Sécurité ·").is_none());
        press(&mut h, "Développement · 2");
        assert_eq!(selected(&h), "Code Reste");
        press(&mut h, "Design · 1");
        assert_eq!(selected(&h), "Maquette Code Reste");
        press(&mut h, "Développement · 2");
        assert_eq!(selected(&h), "Maquette");
        press(&mut h, "Tout sélectionner");
        assert_eq!(selected(&h), "Relire Maquette Code Reste Publier");
        press(&mut h, "Tout désélectionner");
        assert_eq!(selected(&h), "");
    }

    #[test]
    fn shift_selects_a_run_of_tasks_and_escape_ends_the_mode() {
        let (mut h, _) = harness(|_, _| {});
        click(&mut h, "Maquette");
        let shift = egui::Modifiers::SHIFT;
        h.get_by_role_and_label(egui::Role::CheckBox, "Publier").click_modifiers(shift);
        h.run_steps(24);
        assert_eq!(selected(&h), "Maquette Code Reste Publier");
        // From the same task, upwards.
        h.get_by_role_and_label(egui::Role::CheckBox, "Relire").click_modifiers(shift);
        h.run_steps(24);
        assert_eq!(selected(&h), "Relire Maquette Code Reste Publier");
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        assert_eq!(load(&h.ctx, "p"), None);
        // Back to the boxes that finish a task.
        click(&mut h, "Relire");
        let relire = h.state().pr.steps[0].id.clone();
        assert_eq!(h.state().asked, Some(Asked::Tick(relire)));
    }

    #[test]
    fn a_task_gone_leaves_the_selection_and_one_taken_can_be_left_out() {
        let (mut h, ids) = harness(|_, _| {});
        press(&mut h, "Tout sélectionner");
        h.state_mut().pr.remove_step(&ids[4]);
        h.run_steps(4);
        assert_eq!(load(&h.ctx, "p").unwrap().ids.len(), 4);
        let step = ids[0].clone();
        h.state_mut().sessions.push(StepSession { step, ..Default::default() });
        h.run_steps(4);
        assert_eq!(selected(&h), "Relire Maquette Code Reste");
        click(&mut h, "Relire");
        assert_eq!(selected(&h), "Maquette Code Reste");
    }
}
