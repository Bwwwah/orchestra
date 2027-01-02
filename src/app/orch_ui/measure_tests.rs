//! What is said of a Claude subscription's use, followed as `usage_tick` does (a reading every
//! few seconds, and the answers of its sessions).

use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const MIN: u64 = 60_000;
const HOUR: u64 = 60 * MIN;
/// Any moment.
const T0: u64 = 1_800_000_000_000;

fn with_session(w: &Watch, figure: Option<f32>, now: u64) -> Measure {
    Measure::of(figure, true, true, w, now)
}

fn alone(w: &Watch, figure: Option<f32>, now: u64) -> Measure {
    Measure::of(figure, false, true, w, now)
}

/// The false alert: the app open for hours without Claude, then a session starts.
#[test]
fn an_app_open_for_hours_says_nothing_is_wrong_when_a_session_starts() {
    let mut w = Watch::default();
    for t in (T0..T0 + 6 * HOUR).step_by(MIN as usize) {
        w.note(None, None, t);
        assert_eq!(alone(&w, None, t), Measure::NotYet);
    }
    // The session starts, and takes its time before the first answer.
    let start = T0 + 6 * HOUR;
    for t in (start..start + 10 * MIN).step_by(3_000) {
        w.note(None, None, t);
        assert_eq!(with_session(&w, None, t), Measure::Waiting);
    }
    // It answers; its figure comes a few seconds later.
    let answer = start + 10 * MIN;
    w.note(None, Some(answer), answer + 1_000);
    assert_eq!(with_session(&w, None, answer + 1_000), Measure::Waiting);
    w.note(Some(answer + 300), Some(answer), answer + 4_000);
    assert_eq!(with_session(&w, Some(1.0), answer + 4_000), Measure::Read(1.0));
}

#[test]
fn a_window_that_ends_during_a_session_is_no_failure() {
    let mut w = Watch::default();
    // Measured, then a long command: no answer while the window starts again.
    w.note(Some(T0 + 500), Some(T0), T0 + 1_000);
    for t in (T0 + MIN..T0 + 40 * MIN).step_by(MIN as usize) {
        // Its figure is dropped; the last reading is still known.
        w.note(Some(T0 + 500), Some(T0), t);
        assert_eq!(with_session(&w, None, t), Measure::Waiting);
    }
    // The first answer of the new window, and its figure.
    let next = T0 + 40 * MIN;
    w.note(Some(T0 + 500), Some(next), next + 1_000);
    assert_eq!(with_session(&w, None, next + 1_000), Measure::Waiting);
    w.note(Some(next + 400), Some(next), next + 4_000);
    assert_eq!(with_session(&w, Some(2.0), next + 4_000), Measure::Read(2.0));
}

#[test]
fn a_measure_that_no_longer_comes_alerts_after_two_minutes() {
    let mut w = Watch::default();
    w.note(Some(T0), Some(T0), T0);
    // Claude goes on answering, its figures don't come any more.
    let broken = T0 + 5 * MIN;
    let mut answer = broken;
    while answer < broken + 2 * MIN {
        w.note(Some(T0), Some(answer), answer);
        assert_eq!(with_session(&w, Some(42.0), answer), Measure::Read(42.0));
        answer += 10_000;
    }
    // Two minutes after the first of these answers, not after the last.
    w.note(Some(T0), Some(answer), answer);
    let lost = with_session(&w, Some(42.0), answer);
    assert_eq!(lost, Measure::Lost { last: Some(42.0), age: 7 * MIN });
    // With the last figure and its age; none known is never « 0 % ».
    assert_eq!(lost.said(), "42 %");
    assert_eq!(lost.age().unwrap(), "lu il y a 7 min");
    assert_eq!(with_session(&w, None, answer).said(), "—");
    // The session over, it is still broken; a figure comes back: no more alert.
    assert!(matches!(alone(&w, None, answer), Measure::Lost { last: None, .. }));
    w.note(Some(answer + 1_000), Some(answer), answer + 2_000);
    assert_eq!(alone(&w, Some(44.0), answer + 2_000), Measure::Read(44.0));
}

#[test]
fn a_lost_measure_is_forgotten_once_its_window_is_over_or_the_link_is_repaired() {
    let mut w = Watch::default();
    w.note(None, Some(T0), T0);
    w.note(None, Some(T0), T0 + 4 * HOUR);
    assert!(w.lost(T0 + 4 * HOUR));
    w.note(None, None, T0 + 5 * HOUR + MIN);
    assert_eq!(alone(&w, None, T0 + 5 * HOUR + MIN), Measure::NotYet);

    let mut w = Watch::default();
    w.note(None, Some(T0), T0 + 3 * MIN);
    assert!(w.lost(T0 + 3 * MIN));
    w.repaired();
    // The same answer, seen again, doesn't bring it back; the next one does if it still fails.
    w.note(None, Some(T0), T0 + 4 * MIN);
    assert!(!w.lost(T0 + 10 * MIN));
    w.note(None, Some(T0 + 11 * MIN), T0 + 11 * MIN);
    assert!(w.lost(T0 + 13 * MIN));
}

/// Two accounts: the one that fails alerts, the other goes on.
#[cfg(unix)]
#[test]
fn each_account_is_followed_on_its_own_sessions() {
    use super::super::sessions::tick_tests::session;
    let on = |account: &str, answer: Option<u64>| {
        let mut r = session("p", "");
        r.account = account.into();
        r.reader.answered_at = answer;
        r
    };
    let mut by_key = on("", Some(T0 + 9 * MIN));
    by_key.budget_micro = Some(5_000_000);
    let runs = [
        on("", None),
        on("travail", Some(T0)),
        on("travail", Some(T0 + MIN)),
        by_key,
    ];
    let answers = last_answers(&runs);
    let work: Meter = (Agent::ClaudeCode, "travail".into());
    // A session paid with an API key has no subscription to measure.
    assert_eq!(answers[&usual_claude()], None);
    assert_eq!(answers[&work], Some(T0 + MIN));
    let now = T0 + 4 * MIN;
    let mut watches: HashMap<Meter, Watch> = HashMap::new();
    for (m, answer) in answers {
        watches.entry(m).or_default().note(None, answer, now);
    }
    assert!(!watches[&usual_claude()].lost(now) && watches[&work].lost(now));
}

#[test]
fn nothing_followed_isnt_said_to_be_unused() {
    let w = Watch::default();
    assert_eq!(Measure::of(None, false, false, &w, T0), Measure::Off);
    assert_eq!(Measure::of(None, false, true, &w, T0).said(), "Pas encore utilisé");
    assert_eq!(Measure::of(None, true, false, &w, T0).said(), "Mesure en cours…");
}

#[test]
fn a_session_not_measured_yet_never_shows_zero() {
    let usual = || (0.3, "3,0 % pris · arrêt à 50 % de la fenêtre de 5 h".to_string());
    let waiting = "Mesure en cours… · arrêt à 50 % de la fenêtre de 5 h";
    let of = |m, measured| session_use(m, measured, Some(50.0), usual());
    assert_eq!(of(Measure::Waiting, false), (0.0, waiting.into()));
    // The window's figure is known, not yet what this session took from it.
    assert_eq!(of(Measure::Read(40.0), false), (0.0, waiting.into()));
    assert_eq!(of(Measure::Read(40.0), true), usual());
    let lost = |last| Measure::Lost { last, age: 12 * MIN };
    assert_eq!(of(lost(None), false).1, "Non mesuré");
    assert!(of(lost(Some(40.0)), true).1.ends_with(" · lu il y a 12 min"));
}

#[test]
fn the_alert_offers_to_link_again_only_once_the_link_is_seen_broken() {
    let alert = |linked| Alert {
        meter: usual_claude(),
        account: String::new(),
        last: Some(42.0),
        age: 12 * MIN,
        linked,
    };
    let mut h = Harness::builder().with_size([700.0, 260.0]).build_ui_state(
        |ui, s: &mut (Alert, Option<Act>)| {
            if crate::app::fonts_ready(ui)
                && let Some(act) = alert_card(ui, &s.0)
            {
                s.1 = Some(act);
            }
        },
        (alert(None), None),
    );
    crate::app::setup_fonts(&h.ctx);
    h.run_steps(3);
    h.get_by_label("Orchestra n'arrive plus à lire la consommation de Claude");
    h.get_by_label_contains("42 % de la fenêtre de 5 h, il y a 12 min");
    assert!(h.query_by_label("Rebrancher").is_none());
    let click = |h: &mut Harness<(Alert, Option<Act>)>, label: &str| {
        h.get_by_label(label).click();
        // Long enough for the next click not to make a double one.
        h.run_steps(24);
        h.state_mut().1.take()
    };
    assert_eq!(click(&mut h, "Réparer"), Some(Act::Check));
    h.state_mut().0 = alert(Some(false));
    h.run_steps(3);
    assert_eq!(click(&mut h, "Rebrancher"), Some(Act::Relink));
    assert_eq!(click(&mut h, "Masquer pour aujourd'hui"), Some(Act::HideToday));
    h.state_mut().0 = alert(Some(true));
    h.run_steps(3);
    assert!(h.query_by_label("Rebrancher").is_none());
    h.get_by_label("Vérifier à nouveau");
}
