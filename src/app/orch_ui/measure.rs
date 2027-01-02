//! What is known of a Claude subscription's use, as the dashboard, « Sessions IA » and
//! « Mes tâches » all say it: not used yet, being measured, the figure, or a measure that no
//! longer comes, the only one that alerts. Claude Code tells its figures after an answer: as
//! long as it hasn't answered there is nothing to read, and nothing is broken. Only what is
//! shown is decided here; the sessions' limits and stops don't look at it.

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};

/// Claude answered, and no figure came for as long: the measure is lost.
const LOST_MS: u64 = 2 * 60_000;
/// A figure read this little before an answer counts for it: the two are stamped by two
/// programs, and an answer is written in several goes.
const SLACK_MS: u64 = 30_000;
/// The length of Claude's window: an answer older than this leaves none running.
const WINDOW_MS: u64 = 5 * 3_600_000;

/// What is known of a subscription's use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum Measure {
    /// Nothing follows it: an AI that tells nothing, or Claude Code not linked to Orchestra.
    Off,
    /// No window running and no session: nothing to read, which is normal.
    NotYet,
    /// A session runs and Claude hasn't answered yet, or only just.
    Waiting,
    Read(f32),
    /// Claude answers and its figures no longer come: the last one known, and its age (ms).
    Lost {
        last: Option<f32>,
        age: u64,
    },
}

impl Measure {
    /// `figure`: the one known, never past its reset. `linked`: Claude Code's status line
    /// leads to Orchestra.
    fn of(figure: Option<f32>, running: bool, linked: bool, seen: &Watch, now: u64) -> Measure {
        match figure {
            last if seen.lost(now) => Measure::Lost {
                last,
                age: now.saturating_sub(seen.read_at),
            },
            Some(f) => Measure::Read(f),
            None if running || seen.pending.is_some() => Measure::Waiting,
            None if linked => Measure::NotYet,
            None => Measure::Off,
        }
    }

    /// The figure, even an old one; None: unknown, never to be taken for 0 %.
    pub(in crate::app) fn value(self) -> Option<f32> {
        match self {
            Measure::Read(f) => Some(f),
            Measure::Lost { last, .. } => last,
            Measure::Off | Measure::NotYet | Measure::Waiting => None,
        }
    }

    /// In the place of the figure.
    pub(super) fn said(self) -> String {
        match (self, self.value()) {
            (_, Some(f)) => format!("{f:.0} %"),
            (Measure::NotYet, _) => crate::tr!("Pas encore utilisé", "Not used yet").into(),
            (Measure::Waiting, _) => crate::tr!("Mesure en cours…", "Measuring…").into(),
            _ => "—".into(),
        }
    }

    /// How old the figure is, when new ones no longer come.
    pub(in crate::app) fn age(self) -> Option<String> {
        match self {
            Measure::Lost { last: Some(_), age } => Some(crate::trf!(
                "lu il y a {}",
                "read {} ago",
                crate::usage::left_text(age)
            )),
            _ => None,
        }
    }
}

/// What was seen of a Claude subscription: its last figure, and the answers of its sessions.
#[derive(Clone, Debug, Default)]
pub(super) struct Watch {
    /// When its 5-hour window was last read (real clock, ms).
    read_at: u64,
    /// The last answer seen.
    answered: u64,
    /// The first answer no figure came for.
    pending: Option<u64>,
}

impl Watch {
    /// At `now`, the last reading of the 5-hour window dates from `read`, and the last
    /// answer of the subscription's sessions from `answer`.
    pub(super) fn note(&mut self, read: Option<u64>, answer: Option<u64>, now: u64) {
        self.read_at = self.read_at.max(read.unwrap_or(0));
        let told = self.read_at + SLACK_MS;
        if let Some(a) = answer.filter(|a| *a > self.answered) {
            self.answered = a;
            self.pending.get_or_insert(a);
        }
        let over = now.saturating_sub(self.answered) > WINDOW_MS;
        self.pending = self.pending.filter(|p| *p > told && !over);
    }

    fn lost(&self, now: u64) -> bool {
        self.pending.is_some_and(|p| now.saturating_sub(p) >= LOST_MS)
    }

    /// The link was just put right: the next answer tells whether it holds.
    fn repaired(&mut self) {
        self.pending = None;
    }
}

/// The last answer of each Claude subscription with sessions running.
fn last_answers(runs: &[LiveRun]) -> HashMap<Meter, Option<u64>> {
    let mut answers = HashMap::new();
    for r in runs.iter().filter(|r| r.on_claude()) {
        let last: &mut Option<u64> = answers.entry(r.meter()).or_default();
        *last = (*last).max(r.reader.answered_at);
    }
    answers
}

/// A session's use on its card: how full its bar is, and the words under it. `usual`: what
/// they are once it is measured.
pub(super) fn session_use(
    measure: Measure,
    measured: bool,
    ceiling: Option<f32>,
    usual: (f32, String),
) -> (f32, String) {
    match measure {
        Measure::Lost { last: None, .. } => (0.0, crate::tr!("Non mesuré", "Not measured").into()),
        // Its own share is still unknown: never « 0 % ».
        _ if !measured || measure.value().is_none() => {
            let mut said = Measure::Waiting.said();
            if let Some(c) = ceiling {
                said.push_str(&crate::trf!(
                    " · arrêt à {c:.0} % de la fenêtre de 5 h",
                    " · stops at {c:.0} % of the 5-hour window"
                ));
            }
            (0.0, said)
        }
        _ => match measure.age() {
            Some(age) => (usual.0, format!("{} · {age}", usual.1)),
            None => usual,
        },
    }
}

/// The measure of a Claude subscription is lost.
pub(super) struct Alert {
    meter: Meter,
    /// The added account's name; empty: the usual one.
    account: String,
    last: Option<f32>,
    age: u64,
    /// « Réparer » was clicked: whether Claude Code's status line leads here.
    linked: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum Act {
    /// See whether the status line leads here.
    Check,
    Relink,
    HideToday,
}

fn alert_card(ui: &mut egui::Ui, a: &Alert) -> Option<Act> {
    let mut act = None;
    let frame = kit::card_frame()
        .fill(palette::ALERT_CARD)
        .stroke(egui::Stroke::new(1.0, palette::ALERT_BORDER));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        let words = |ui: &mut egui::Ui, text: &str, font: FontId, color: Color32| {
            ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap());
        };
        let mut title = crate::tr!(
            "Orchestra n'arrive plus à lire la consommation de Claude",
            "Orchestra can no longer read Claude's use"
        )
        .to_string();
        if !a.account.is_empty() {
            title.push_str(&format!(" ({})", a.account));
        }
        words(ui, &title, typo::semibold(typo::TEXT), palette::BLOCKED);
        let text = match a.last {
            Some(last) => crate::trf!(
                "Dernière valeur connue : {last:.0} % de la fenêtre de 5 h, il y a {}. Les plafonds s'appuient dessus, sans voir ce qui a été pris depuis.",
                "Last known figure: {last:.0} % of the 5-hour window, {} ago. The limits rest on it, without seeing what was taken since.",
                crate::usage::left_text(a.age)
            ),
            None => crate::tr!(
                "Aucune valeur connue. Par prudence, une session jamais mesurée s'arrête à son deuxième tour.",
                "No known figure. To be safe, a session never measured stops at its second turn."
            )
            .into(),
        };
        words(ui, &text, typo::text(13.0), palette::TEXT_SECOND);
        match a.linked {
            Some(true) => words(
                ui,
                crate::tr!(
                    "La ligne d'état de Claude Code mène bien à Orchestra. Le chiffre doit revenir à la prochaine réponse de Claude ; sinon, mets Claude Code à jour.",
                    "Claude Code's status line does lead to Orchestra. The figure should be back at Claude's next answer; otherwise, update Claude Code."
                ),
                typo::text(13.0),
                palette::TEXT,
            ),
            Some(false) => words(
                ui,
                crate::tr!(
                    "La ligne d'état de Claude Code ne mène plus à Orchestra. La rebrancher modifie ce seul réglage ; si tu as la tienne, elle reste affichée.",
                    "Claude Code's status line no longer leads to Orchestra. Linking it again changes that setting only; if you have your own, it stays shown."
                ),
                typo::text(13.0),
                palette::TEXT,
            ),
            None => {}
        }
        ui.horizontal_wrapped(|ui| {
            let (label, does) = match a.linked {
                Some(false) => (crate::tr!("Rebrancher", "Link again"), Act::Relink),
                Some(true) => (crate::tr!("Vérifier à nouveau", "Check again"), Act::Check),
                None => (crate::tr!("Réparer", "Repair"), Act::Check),
            };
            if kit::button(ui, label, a.linked == Some(false)).clicked() {
                act = Some(does);
            }
            let hide = crate::tr!("Masquer pour aujourd'hui", "Hide for today");
            if kit::button(ui, hide, false).clicked() {
                act = Some(Act::HideToday);
            }
        });
    });
    act
}

impl NotesApp {
    /// Follow the answers and the figures of the Claude subscriptions; `usual`: when the
    /// usual account's 5-hour window was last read.
    pub(super) fn watches_tick(&mut self, usual: Option<u64>) {
        let now = crate::model::wall_ms();
        let mut answers = last_answers(&self.orch.runs);
        answers.entry(usual_claude()).or_default();
        // Still to be cleared once its sessions are over.
        for (m, _) in self.orch.watches.iter().filter(|(_, w)| w.pending.is_some()) {
            answers.entry(m.clone()).or_default();
        }
        for (m, answer) in answers {
            let read = if m == usual_claude() {
                usual
            } else {
                crate::accounts::added(m.0, &m.1)
                    .ok()
                    .and_then(|a| crate::usage::reported(Some(&a)))
                    .and_then(|u| u.five_read_at())
            };
            self.orch.watches.entry(m).or_default().note(read, answer, now);
        }
    }

    /// What is known of the subscription `meter`, `figure` being the one to show.
    pub(super) fn measure(&self, meter: &Meter, figure: Option<f32>) -> Measure {
        if meter.0 != Agent::ClaudeCode {
            return figure.map_or(Measure::Off, Measure::Read);
        }
        let running = self.orch.runs.iter().any(|r| r.on_claude() && r.meter() == *meter);
        let seen = self.orch.watches.get(meter).cloned().unwrap_or_default();
        let now = crate::model::wall_ms();
        Measure::of(figure, running, self.ais.tracking, &seen, now)
    }

    /// The alerts to show now, but those hidden for the day.
    fn measure_alerts(&self) -> Vec<Alert> {
        let figures = self.figures_by_meter();
        let today = crate::dates::local_day(crate::model::wall_ms());
        let mut alerts: Vec<Alert> = self
            .orch
            .watches
            .keys()
            .filter(|m| self.ws.settings.orch.measure_hidden.get(&m.1) != Some(&today))
            .filter_map(|m| {
                let five = figures.get(m).and_then(|f| f.five);
                let Measure::Lost { last, age } = self.measure(m, five) else {
                    return None;
                };
                let name = |(a, _): &(crate::accounts::Account, _)| a.id == m.1;
                let account = self.ais.on_accounts.iter().find(|x| name(x));
                let checked = self.orch.link_seen.as_ref().filter(|(x, _)| x == m);
                Some(Alert {
                    meter: m.clone(),
                    account: account.map(|(a, _)| a.name.clone()).unwrap_or_default(),
                    last,
                    age,
                    linked: checked.map(|(_, linked)| *linked),
                })
            })
            .collect();
        alerts.sort_by(|a, b| a.meter.1.cmp(&b.meter.1));
        alerts
    }

    /// The alerts, one card each; gives what was clicked, for `measure_act`.
    pub(in crate::app) fn measure_cards(&self, ui: &mut egui::Ui) -> Option<(Meter, Act)> {
        let mut clicked = None;
        for a in self.measure_alerts() {
            // Its age goes on, even with nothing else moving.
            ui.ctx().request_repaint_after(Duration::from_secs(30));
            if let Some(act) = alert_card(ui, &a) {
                clicked = Some((a.meter, act));
            }
            ui.add_space(8.0);
        }
        clicked
    }

    pub(in crate::app) fn measure_act(&mut self, (meter, act): (Meter, Act)) {
        // An added account that can't be found is never taken for the usual one.
        let account = match meter.1.as_str() {
            "" => Ok(None),
            id => crate::accounts::added(meter.0, id).map(Some),
        };
        match act {
            Act::Check => match account {
                Ok(a) => {
                    let linked = crate::usage::tracking_works(a.as_ref());
                    self.orch.link_seen = Some((meter, linked));
                }
                Err(e) => self.fail(e),
            },
            Act::Relink => {
                let exe = std::env::current_exe().unwrap_or_default();
                match account.and_then(|a| crate::usage::start_tracking(&exe, a.as_ref())) {
                    Ok(()) => {
                        self.orch.link_seen = None;
                        if meter.1.is_empty() {
                            self.ais.tracking = true;
                        }
                        self.orch.watches.entry(meter).or_default().repaired();
                        self.ack(crate::tr!(
                            "Ligne d'état rebranchée : le chiffre revient à la prochaine réponse de Claude.",
                            "Status line linked again: the figure is back at Claude's next answer."
                        ));
                    }
                    Err(e) => self.fail(crate::trf!(
                        "Impossible de changer la ligne d'état de Claude Code : {e}",
                        "Couldn't change Claude Code's status line: {e}"
                    )),
                }
            }
            Act::HideToday => {
                let today = crate::dates::local_day(crate::model::wall_ms());
                let hidden = &mut self.ws.settings.orch.measure_hidden;
                hidden.retain(|_, day| *day == today);
                hidden.insert(meter.1, today);
                self.dirty_since.get_or_insert_with(Instant::now);
            }
        }
    }
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;
