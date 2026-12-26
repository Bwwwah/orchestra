//! The trash: the pages, database rows, steps
//! and projects deleted (trash.rs), filtered by kind. Each line: its name, its kind, where
//! it was, who deleted it and when, the days left of its 30 (orange under 5), « Restaurer »
//! and « Supprimer définitivement ». « Vider la corbeille » at the top. Nothing is deleted
//! for good on a single click: a second one confirms.

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::trash::{Entry, Kind, Ref, SOON_DAYS, days_left};

/// Around the screen, and the screen's widest.
const PAD: f32 = 24.0;
const MAX_W: f32 = 860.0;

/// What the person asked on the screen.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Restore(Ref),
    Delete(Ref),
    Empty,
}

/// The screen's state, kept for the session: the filter (None: everything) and the
/// deletion waiting for its second click.
#[derive(Clone, Default)]
struct State {
    filter: Option<Kind>,
    confirm: Option<Confirm>,
}

#[derive(Clone, Debug, PartialEq)]
enum Confirm {
    Empty,
    Delete(Ref),
}

fn state_key() -> egui::Id {
    egui::Id::unique("trash-screen")
}

impl NotesApp {
    pub(in crate::app) fn trash_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let ctx = ui.ctx().clone();
        let mut st: State = ctx.data(|d| d.get_temp(state_key())).unwrap_or_default();
        let list = self.ws.trash_entries();
        let asked = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("trash")
            .show(ui, |ui| screen(ui, &list, now_ms(), &mut st))
            .inner;
        ctx.data_mut(|d| d.insert_temp(state_key(), st));
        actions.extend(asked.map(|a| match a {
            Asked::Restore(r) => Action::RestoreTrashed(r),
            Asked::Delete(r) => Action::DeleteTrashed(r),
            Asked::Empty => Action::EmptyTrash,
        }));
    }
}

/// The whole screen, centred: its head, the filters, then a card of lines.
fn screen(ui: &mut egui::Ui, list: &[Entry], now: u64, st: &mut State) -> Option<Asked> {
    let avail = ui.available_width();
    let margin = if avail < 600.0 { 16.0 } else { PAD };
    let width = (avail - 2.0 * margin).clamp(240.0, MAX_W);
    let mut asked = None;
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 8.0;
            asked = head(ui, list, st);
            filters(ui, list, &mut st.filter);
            ui.add_space(8.0);
            let shown: Vec<&Entry> = list
                .iter()
                .filter(|e| st.filter.is_none_or(|k| e.kind == k))
                .collect();
            kit::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                if shown.is_empty() {
                    let said = if list.is_empty() {
                        crate::tr!("La corbeille est vide.", "The trash is empty.")
                    } else {
                        crate::tr!(
                            "Rien de ce type dans la corbeille.",
                            "Nothing of this kind in the trash."
                        )
                    };
                    ui.label(
                        RichText::new(said)
                            .font(typo::text(typo::TEXT))
                            .color(palette::TEXT_FAINT),
                    );
                }
                for (i, e) in shown.iter().enumerate() {
                    if i > 0 {
                        ui.separator();
                    }
                    if let Some(a) = line(ui, e, now, &mut st.confirm) {
                        asked = Some(a);
                    }
                }
            });
            ui.add_space(PAD);
        });
    });
    asked
}

/// The title and « Vider la corbeille » (or its confirmation), then what the trash keeps.
fn head(ui: &mut egui::Ui, list: &[Entry], st: &mut State) -> Option<Asked> {
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(crate::tr!("Corbeille", "Trash"))
                .font(typo::title(typo::SCREEN_TITLE))
                .color(palette::TEXT),
        );
        if list.is_empty() {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if st.confirm == Some(Confirm::Empty) {
                let sure = crate::trf!(
                    "Supprimer {} élément(s) pour de bon",
                    "Delete {} item(s) for good",
                    list.len()
                );
                if danger(ui, &sure).clicked() {
                    asked = Some(Asked::Empty);
                    st.confirm = None;
                }
                if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                    st.confirm = None;
                }
            } else if kit::button(
                ui,
                crate::tr!("Vider la corbeille", "Empty the trash"),
                false,
            )
            .clicked()
            {
                st.confirm = Some(Confirm::Empty);
            }
        });
    });
    ui.label(
        RichText::new(crate::trf!(
            "Tout reste ici {} jours, puis est supprimé définitivement. Une IA peut y mettre des choses, jamais la vider.",
            "Everything stays here {} days, then is deleted for good. An AI can put things here, never empty it.",
            crate::trash::KEEP_DAYS
        ))
        .font(typo::text(typo::TEXT))
        .color(palette::TEXT_SECOND),
    );
    asked
}

/// « Tout » and one tab per kind, each with its count.
fn filters(ui: &mut egui::Ui, list: &[Entry], filter: &mut Option<Kind>) {
    let count = |k: Option<Kind>| {
        list.iter()
            .filter(|e| k.is_none_or(|k| e.kind == k))
            .count()
            .to_string()
    };
    let counts: Vec<String> = std::iter::once(None)
        .chain(Kind::ALL.map(Some))
        .map(count)
        .collect();
    let mut tabs = vec![kit::Tab {
        value: None,
        label: crate::tr!("Tout", "All"),
        count: Some(&counts[0]),
    }];
    for (i, k) in Kind::ALL.into_iter().enumerate() {
        tabs.push(kit::Tab {
            value: Some(k),
            label: k.plural(),
            count: Some(&counts[i + 1]),
        });
    }
    kit::tabs(ui, filter, &tabs);
}

/// A red button, for what can't be undone.
fn danger(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .font(typo::semibold(13.0))
                .color(Color32::WHITE),
        )
        .fill(palette::SENT_BACK)
        .corner_radius(8.0)
        .min_size(egui::vec2(0.0, kit::BUTTON_H)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// How many days are left, said short.
fn days_said(left: u64) -> String {
    match left {
        0 => crate::tr!("Supprimé aujourd'hui", "Deleted today").into(),
        1 => crate::tr!("1 jour restant", "1 day left").into(),
        n => crate::trf!("{} jours restants", "{} days left", n),
    }
}

/// Under its name: its kind, where it was, who deleted it and when.
fn facts(e: &Entry) -> String {
    let mut parts = vec![e.kind.label().to_string()];
    if !e.place.is_empty() {
        // A skill's is a folder.
        let place = match e.kind {
            Kind::Skill => projects::tilde(&e.place),
            _ => e.place.clone(),
        };
        parts.push(crate::trf!("dans {}", "in {}", place));
    }
    let when = chrome::relative_time(e.at);
    parts.push(if e.by.trim().is_empty() {
        crate::trf!("supprimé {}", "deleted {}", when)
    } else {
        crate::trf!("supprimé par {} {}", "deleted by {} {}", e.by.trim(), when)
    });
    parts.join(" · ")
}

/// One line: its name and facts on the left; its days left, « Supprimer définitivement »
/// (then its confirmation) and « Restaurer » on the right.
fn line(ui: &mut egui::Ui, e: &Entry, now: u64, confirm: &mut Option<Confirm>) -> Option<Asked> {
    let mut asked = None;
    let left = days_left(e.at, now);
    let sure = *confirm == Some(Confirm::Delete(e.what.clone()));
    ui.push_id(format!("{:?}", e.what), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if sure {
                    if danger(
                        ui,
                        crate::tr!("Confirmer la suppression", "Confirm the deletion"),
                    )
                    .clicked()
                    {
                        asked = Some(Asked::Delete(e.what.clone()));
                        *confirm = None;
                    }
                    if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                        *confirm = None;
                    }
                } else {
                    if kit::button(ui, crate::tr!("Restaurer", "Restore"), false).clicked() {
                        asked = Some(Asked::Restore(e.what.clone()));
                    }
                    let forever = ui
                        .add(
                            egui::Button::new(
                                RichText::new(crate::tr!(
                                    "Supprimer définitivement",
                                    "Delete for good"
                                ))
                                .font(typo::medium(13.0))
                                .color(palette::TEXT_SECOND),
                            )
                            .frame_when_inactive(false)
                            .min_size(egui::vec2(0.0, kit::BUTTON_H)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if forever.clicked() {
                        *confirm = Some(Confirm::Delete(e.what.clone()));
                    }
                }
                let ink = if left < SOON_DAYS {
                    palette::BLOCKED
                } else {
                    palette::TEXT_FAINT
                };
                ui.label(
                    RichText::new(days_said(left))
                        .font(typo::medium(typo::CAPTION))
                        .color(ink),
                );
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let name = if e.name.trim().is_empty() {
                        crate::tr!("Sans titre", "Untitled")
                    } else {
                        e.name.as_str()
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(name)
                                .font(typo::text(typo::TEXT))
                                .color(palette::TEXT),
                        )
                        .truncate(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(facts(e))
                                .font(typo::text(typo::CAPTION))
                                .color(palette::TEXT_FAINT),
                        )
                        .truncate(),
                    );
                });
            });
        });
    });
    asked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trash::DAY_MS;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const NOW: u64 = 100 * DAY_MS;

    fn entry(what: Ref, kind: Kind, name: &str, by: &str, days_ago: u64) -> Entry {
        Entry {
            what,
            kind,
            name: name.into(),
            place: if kind == Kind::Row {
                "Idées".into()
            } else {
                String::new()
            },
            by: by.into(),
            at: NOW - days_ago * DAY_MS,
        }
    }

    fn list() -> Vec<Entry> {
        vec![
            entry(Ref::Page("p".into()), Kind::Page, "Brouillon", "Damien", 1),
            entry(
                Ref::Item("r".into()),
                Kind::Row,
                "Mode sombre",
                "claude-code",
                3,
            ),
            entry(
                Ref::Item("s".into()),
                Kind::Step,
                "Écrire les tests",
                "",
                27,
            ),
            entry(
                Ref::Page("x".into()),
                Kind::Project,
                "Vieux site",
                "Damien",
                29,
            ),
        ]
    }

    fn harness(list: Vec<Entry>) -> Harness<'static, (State, Option<Asked>)> {
        Harness::builder().with_size([900.0, 700.0]).build_ui_state(
            move |ui, (st, asked): &mut (State, Option<Asked>)| {
                crate::app::setup_fonts(ui.ctx());
                if let Some(a) = screen(ui, &list, NOW, st) {
                    *asked = Some(a);
                }
            },
            (State::default(), None),
        )
    }

    #[test]
    fn days_left_are_said_and_counted_from_thirty() {
        assert_eq!(days_said(days_left(NOW - DAY_MS, NOW)), "29 jours restants");
        assert_eq!(
            days_said(days_left(NOW - 29 * DAY_MS, NOW)),
            "1 jour restant"
        );
        assert_eq!(days_said(0), "Supprimé aujourd'hui");
    }

    #[test]
    fn each_line_says_its_kind_place_and_who() {
        let e = &list()[1];
        assert!(facts(e).starts_with("Ligne de base · dans Idées · supprimé par claude-code "));
        let e = &list()[2];
        assert!(facts(e).starts_with("Étape · supprimé il y a"));
    }

    #[test]
    fn the_filters_count_and_show_one_kind() {
        let mut h = harness(list());
        h.run();
        h.get_by_label("Tout 4");
        h.get_by_label("Brouillon");
        h.get_by_label("3 jours restants");
        h.get_by_label("Étapes 1").click();
        h.run();
        assert_eq!(h.state().0.filter, Some(Kind::Step));
        assert!(h.query_by_label("Brouillon").is_none());
        h.get_by_label("Écrire les tests");
        h.get_by_label("Projets 1").click();
        h.run();
        h.get_by_label("Vieux site");
    }

    #[test]
    fn restore_at_once_delete_for_good_on_a_second_click() {
        let mut h = harness(list());
        h.run();
        h.get_all_by_label("Restaurer").next().unwrap().click();
        h.run();
        assert_eq!(h.state().1, Some(Asked::Restore(Ref::Page("p".into()))));
        h.get_all_by_label("Supprimer définitivement")
            .nth(1)
            .unwrap()
            .click();
        h.run();
        assert_eq!(
            h.state().0.confirm,
            Some(Confirm::Delete(Ref::Item("r".into())))
        );
        h.get_by_label("Confirmer la suppression").click();
        h.run();
        assert_eq!(h.state().1, Some(Asked::Delete(Ref::Item("r".into()))));
        h.get_by_label("Vider la corbeille").click();
        h.run();
        h.get_by_label("Supprimer 4 élément(s) pour de bon").click();
        h.run();
        assert_eq!(h.state().1, Some(Asked::Empty));
    }

    #[test]
    fn an_empty_trash_says_so() {
        let mut h = harness(vec![]);
        h.run();
        h.get_by_label("La corbeille est vide.");
        assert!(h.query_by_label("Vider la corbeille").is_none());
    }
}
