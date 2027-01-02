//! The tutorial: the screen dimmed except the area being presented, with a bubble next to it
//! (text, Précédent / Suivant / Passer, counter « 2/5 »). The areas are named: the screens
//! record where they drew them (`mark`) and each stop of the tour points at one by name; a stop
//! whose area isn't on screen is skipped over, so the tour never shows an empty frame.

use super::*;

/// One stop: the area it presents, the screen it is on (the tour opens it first), and what is
/// said about it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Stop {
    pub target: &'static str,
    pub place: View,
    pub title: &'static str,
    pub text: &'static str,
}

/// The tour in progress.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tour {
    pub stops: Vec<Stop>,
    pub at: usize,
    /// The stop whose screen was last opened, and on which pass: its area gets a few frames
    /// to appear before the stop is skipped.
    shown: Option<(usize, u64)>,
}

impl Tour {
    pub fn new(stops: Vec<Stop>) -> Tour {
        Tour {
            stops,
            at: 0,
            shown: None,
        }
    }

    pub fn current(&self) -> Option<&Stop> {
        self.stops.get(self.at)
    }

    /// « 2/5 ».
    pub fn counter(&self) -> String {
        format!("{}/{}", self.at + 1, self.stops.len())
    }

    pub fn is_last(&self) -> bool {
        self.at + 1 >= self.stops.len()
    }

    /// Next stop; false (and no move) on the last one.
    pub fn next(&mut self) -> bool {
        if self.is_last() {
            return false;
        }
        self.at += 1;
        true
    }

    pub fn previous(&mut self) -> bool {
        if self.at == 0 {
            return false;
        }
        self.at -= 1;
        true
    }
}

/// Frames a stop's area gets to appear after its screen opens, before the stop is skipped.
const ARRIVAL_PASSES: u64 = 6;

/// The guided tour, on the morning board (`morning.rs`): the field to ask the AI, « À
/// traiter », the task flow, the team columns, the subscriptions, then the left column and its
/// « Discussion » entry; last the AI bubble, on « Projets » since the board has none.
pub(super) fn tour_stops() -> Vec<Stop> {
    let home = View::Home;
    vec![
        Stop {
            target: "morning:ask",
            place: home,
            title: crate::tr!("Demander à l'IA", "Ask the AI"),
            text: crate::tr!(
                "Commencez ici : une idée, une question ou un problème sur un de vos projets. L'IA lit le projet et donne son avis, sans rien modifier. « Mes questions » garde vos échanges, et vos débats entre deux IA.",
                "Start here: an idea, a question or a problem about one of your projects. The AI reads the project and gives its opinion, changing nothing. “My questions” keeps your exchanges, and your debates between two AIs."
            ),
        },
        Stop {
            target: "morning:todo",
            place: home,
            title: crate::tr!("À traiter", "To deal with"),
            text: crate::tr!(
                "Ce qui attend votre décision : questions des IA, débats à trancher, plans à valider, travail à fusionner et échecs, chacun avec son bouton. Une ligne part une fois réglée, pas une fois lue. Répondez ici : une session en pause reprend.",
                "What waits for your decision: the AIs' questions, debates to decide, plans to validate, work to merge and failures, each with its button. A line leaves once settled, not once read. Answer here: a paused session goes on."
            ),
        },
        Stop {
            target: "morning:flow",
            place: home,
            title: crate::tr!("Flux des tâches", "Task flow"),
            text: crate::tr!(
                "Les tâches ouvertes de tous les projets, comptées chez leur équipe, puis celles qui attendent la fusion.",
                "The open tasks of every project, counted at their team, then those waiting for the merge."
            ),
        },
        Stop {
            target: "morning:teams",
            place: home,
            title: crate::tr!("Les équipes", "The teams"),
            text: crate::tr!(
                "Une colonne par équipe : qui y travaille, personnes et IA, ses tâches en cours, bloquées et finies, ses skills. Choisissez une équipe dans le volet de gauche pour ne garder que sa colonne.",
                "One column per team: who works in it, people and AIs, its tasks in progress, blocked and finished, its skills. Pick a team in the left column to keep its column alone."
            ),
        },
        Stop {
            target: "morning:usage",
            place: home,
            title: crate::tr!("Vos abonnements", "Your subscriptions"),
            text: crate::tr!(
                "Ce que vos IA ont consommé de chaque abonnement cette semaine, d'un coup d'œil. Le détail et la part gardée pour vous sont dans l'écran Sessions IA.",
                "What your AIs used of each subscription this week, at a glance. The details and the share kept for you are on the AI sessions screen."
            ),
        },
        Stop {
            target: "nav:column",
            place: home,
            title: crate::tr!("Le volet de gauche", "The left column"),
            text: crate::tr!(
                "Tous les écrans, du tableau de bord au Wiki, sous la recherche. Dessous, vos équipes ; tout en bas, la discussion et les réglages, où sont aussi les skills. Un skill allumé dans un projet sert avec vous comme quand une IA y travaille seule.",
                "Every screen, from the dashboard to the Wiki, under the search. Below them, your teams; at the very bottom, the discussion and the settings, where the skills are too. A skill switched on in a project serves with you and when an AI works alone there."
            ),
        },
        Stop {
            target: "nav:discussion",
            place: home,
            title: crate::tr!("Discussion", "Discussion"),
            text: crate::tr!(
                "Un canal pour tout l'espace et un par équipe, où les personnes et les IA s'écrivent. Mentionnez une IA avec « @ » pour lui confier une demande. Le volet s'ouvre et se ferme ici, depuis n'importe quel écran.",
                "One channel for the whole space and one per team, where people and AIs write. Mention an AI with “@” to hand it a request. The panel opens and closes here, from any screen."
            ),
        },
        Stop {
            target: "bubble:ai",
            place: View::Projects,
            title: crate::tr!("La bulle IA", "The AI bubble"),
            text: crate::tr!(
                "Une question rapide à une IA sur l'écran affiché. La réponse reste pour vous ; un bouton la partage dans la discussion du projet. Dans un projet, « Ouvrir en grand » continue dans son onglet « Demander à l'IA », et « Terminal » ouvre son IA dans le terminal si c'est un projet de code.",
                "A quick question to an AI about the screen shown. The answer stays yours; a button shares it in the project's discussion. In a project, “Open full size” goes on in its “Ask the AI” tab, and “Terminal” opens its AI in the terminal if it is a code project."
            ),
        },
    ]
}

fn mark_key(name: &str) -> egui::Id {
    egui::Id::unique(("tutorial-area", name))
}

fn want_key() -> egui::Id {
    egui::Id::unique("tutorial-want")
}

fn scrolled_key() -> egui::Id {
    egui::Id::unique("tutorial-scrolled")
}

/// Record where `name` was drawn this frame. If the tour is presenting it and it isn't fully
/// visible in the scroll area drawing it, scroll it into view (once per stop).
pub fn mark(ui: &egui::Ui, name: &str, rect: egui::Rect) {
    let ctx = ui.ctx();
    // Read the pass number first: calling `ctx` inside `data_mut` locks the context twice and
    // freezes the app.
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(mark_key(name), (rect, pass)));
    let want: Option<String> = ctx.data(|d| d.get_temp(want_key()));
    if want.as_deref() != Some(name) {
        return;
    }
    let done: Option<String> = ctx.data(|d| d.get_temp(scrolled_key()));
    if done.as_deref() == Some(name) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(scrolled_key(), name.to_string()));
    if !ui.clip_rect().contains_rect(rect) {
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
    }
}

/// Where `name` was drawn, if it was on the last frames.
pub fn area(ctx: &egui::Context, name: &str) -> Option<egui::Rect> {
    let (rect, pass): (egui::Rect, u64) = ctx.data(|d| d.get_temp(mark_key(name)))?;
    (ctx.cumulative_pass_nr().saturating_sub(pass) <= 2).then_some(rect)
}

/// Where to put a bubble of `size` next to `target` inside `screen`: under it if it fits, else
/// above, else beside; always kept inside the screen.
pub fn bubble_pos(target: egui::Rect, size: egui::Vec2, screen: egui::Rect) -> egui::Pos2 {
    let gap = 12.0;
    let mut p = if target.bottom() + gap + size.y <= screen.bottom() {
        egui::pos2(target.left(), target.bottom() + gap)
    } else if target.top() - gap - size.y >= screen.top() {
        egui::pos2(target.left(), target.top() - gap - size.y)
    } else if target.right() + gap + size.x <= screen.right() {
        egui::pos2(target.right() + gap, target.top())
    } else {
        egui::pos2(target.left() - gap - size.x, target.top())
    };
    p.x = p.x.clamp(screen.left() + 8.0, (screen.right() - size.x - 8.0).max(screen.left() + 8.0));
    p.y = p.y.clamp(screen.top() + 8.0, (screen.bottom() - size.y - 8.0).max(screen.top() + 8.0));
    p
}

impl NotesApp {
    /// Begin the guided tour.
    pub(super) fn start_tour(&mut self) {
        self.tour = Some(Tour::new(tour_stops()));
    }

    /// Open the screen of the tour's current stop.
    fn open_place(&mut self, place: View) {
        // The morning board shows every team's column, not one team's alone.
        if place == View::Home {
            self.dashboard_team = None;
        }
        self.view = place;
    }

    /// Draw the tour in progress, if any.
    pub(super) fn tutorial_ui(&mut self, ctx: &egui::Context) {
        let pass = ctx.cumulative_pass_nr();
        loop {
            let Some(tour) = self.tour.as_mut() else { return };
            let Some(stop) = tour.current().cloned() else { break };
            // Arriving at a stop: open its screen, and give its area a few frames.
            if tour.shown.map(|(i, _)| i) != Some(tour.at) {
                tour.shown = Some((tour.at, pass));
                self.open_place(stop.place);
                ctx.request_repaint();
                break;
            }
            let since = tour.shown.map_or(0, |(_, p)| pass.saturating_sub(p));
            // Its area never came (a card the project doesn't have): on to the next stop.
            if area(ctx, stop.target).is_none() && since > ARRIVAL_PASSES {
                if !tour.next() {
                    tour.at = tour.stops.len();
                }
                continue;
            }
            break;
        }
        let Some(tour) = self.tour.as_mut() else { return };
        let Some(stop) = tour.current().cloned() else {
            self.tour = None;
            ctx.data_mut(|d| {
                d.remove::<String>(want_key());
                d.remove::<String>(scrolled_key());
            });
            return;
        };
        // Tell the screens which area is presented, so the one drawing it can scroll to it.
        ctx.data_mut(|d| {
            if d.get_temp::<String>(want_key()).as_deref() != Some(stop.target) {
                d.remove::<String>(scrolled_key());
                d.insert_temp(want_key(), stop.target.to_string());
            }
        });
        let Some(target) = area(ctx, stop.target) else {
            // Its screen is opening: wait for the area.
            ctx.request_repaint();
            return;
        };
        use super::parts::kit;
        use super::style::palette;
        let screen = ctx.content_rect();
        let hole = target.expand(6.0);
        // The dimming: four bands around the presented area, which also catch the clicks.
        let bands = [
            egui::Rect::from_min_max(screen.min, egui::pos2(screen.right(), hole.top())),
            egui::Rect::from_min_max(egui::pos2(screen.left(), hole.bottom()), screen.max),
            egui::Rect::from_min_max(
                egui::pos2(screen.left(), hole.top()),
                egui::pos2(hole.left(), hole.bottom()),
            ),
            egui::Rect::from_min_max(
                egui::pos2(hole.right(), hole.top()),
                egui::pos2(screen.right(), hole.bottom()),
            ),
        ];
        egui::Area::new(egui::Id::unique("tutorial-dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                for b in bands {
                    if b.is_positive() {
                        ui.painter().rect_filled(b, 0.0, egui::Color32::from_black_alpha(150));
                        ui.allocate_rect(b, egui::Sense::click_and_drag());
                    }
                }
                ui.painter().rect_stroke(
                    hole,
                    8.0,
                    egui::Stroke::new(2.0, palette::ACCENT),
                    egui::StrokeKind::Outside,
                );
            });
        let (mut go_next, mut go_prev, mut stop_tour) = (false, false, false);
        let (counter, last, first) = (tour.counter(), tour.is_last(), tour.at == 0);
        let size = egui::vec2(340.0, 170.0);
        let pos = bubble_pos(target, size, screen);
        egui::Area::new(egui::Id::unique("tutorial-bubble"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette::CARD)
                    .stroke(egui::Stroke::new(1.0, palette::BORDER))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(size.x - 32.0);
                        ui.label(egui::RichText::new(stop.title).font(semibold(15.0)));
                        ui.add_space(4.0);
                        ui.label(stop.text);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(&counter).weak());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let label = if last {
                                    crate::tr!("Terminer", "Finish")
                                } else {
                                    crate::tr!("Suivant", "Next")
                                };
                                let back = crate::tr!("Précédent", "Back");
                                go_next = kit::button(ui, label, true).clicked();
                                if !first {
                                    go_prev = kit::button(ui, back, false).clicked();
                                }
                                if !last {
                                    stop_tour = super::style::quiet(ui, crate::tr!("Passer", "Skip")).clicked();
                                }
                            });
                        });
                    });
            });
        if stop_tour || (go_next && last) {
            self.tour = None;
        } else if go_next {
            tour.next();
        } else if go_prev {
            tour.previous();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> Tour {
        Tour::new(tour_stops().into_iter().take(3).collect())
    }

    #[test]
    fn the_tour_moves_between_its_stops() {
        let mut t = three();
        assert_eq!(t.counter(), "1/3");
        assert!(!t.previous());
        assert!(t.next() && t.next());
        assert_eq!(t.counter(), "3/3");
        assert!(t.is_last());
        assert!(!t.next(), "no move past the last stop");
        assert!(t.previous());
        assert_eq!(t.counter(), "2/3");
    }

    /// The question's field first, the bubble last, on a screen that has it.
    #[test]
    fn the_tour_walks_the_morning_board() {
        let s = tour_stops();
        let names: Vec<_> = s.iter().map(|s| s.target).collect();
        assert_eq!(
            names,
            [
                "morning:ask",
                "morning:todo",
                "morning:flow",
                "morning:teams",
                "morning:usage",
                "nav:column",
                "nav:discussion",
                "bubble:ai",
            ]
        );
        let (bubble, board) = s.split_last().unwrap();
        assert!(board.iter().all(|st| st.place == View::Home));
        assert_eq!(bubble.place, View::Projects);
        assert_eq!(Tour::new(s).counter(), "1/8");
    }

    #[test]
    fn the_bubble_stays_on_screen_next_to_its_area() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 700.0));
        let size = egui::vec2(320.0, 150.0);
        // Room below: under the area.
        let a = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(300.0, 100.0));
        assert_eq!(bubble_pos(a, size, screen), egui::pos2(100.0, 212.0));
        // No room below: above.
        let a = egui::Rect::from_min_size(egui::pos2(100.0, 500.0), egui::vec2(300.0, 150.0));
        assert_eq!(bubble_pos(a, size, screen).y, 500.0 - 12.0 - 150.0);
        // Against the right edge: pulled back in.
        let a = egui::Rect::from_min_size(egui::pos2(900.0, 100.0), egui::vec2(90.0, 50.0));
        let p = bubble_pos(a, size, screen);
        assert!(p.x + size.x <= screen.right());
        // Taller than anything around: still inside.
        let a = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(980.0, 680.0));
        assert!(screen.contains(bubble_pos(a, size, screen)));
    }
}
