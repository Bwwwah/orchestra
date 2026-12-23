//! « Refaire ce tri chaque mois »: when the next sort of the skills is due, and the one message
//! it leaves in the inbox when there is something to tidy up or to add.
//!
//! Only dates and words: what is proposed comes from `cleanup` and `recommend`, and nothing is
//! switched off or added from here.

use super::cleanup::Proposal;
use super::recommend::Recommendation;
use crate::dates::{civil, day_index, days_from_civil};

/// The kind of its message in the inbox (`InboxMsg::kind`).
pub const KIND: &str = "skills";

/// What there is to do in a project.
#[derive(Clone, Debug)]
pub struct Found {
    pub title: String,
    pub off: Vec<Proposal>,
    pub add: Vec<Recommendation>,
}

/// The day a month after `day` (days since 1970): the same one of the next month, or its last.
fn month_after(day: i64) -> i64 {
    let next = |(y, m): (i64, u32)| if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let (y, m, d) = civil(day);
    let (y, m) = next((y, m));
    let (after_y, after_m) = next((y, m));
    let last = days_from_civil(after_y, after_m, 1) - 1;
    (days_from_civil(y, m, 1) + i64::from(d) - 1).min(last)
}

/// The day of the next sort (days since 1970), `since` being the day of the last one, or the
/// day it was asked for (`Settings::skill_sort_since`); None: not asked for. A day that can't
/// be read, or well after `today` (the clock was wrong), makes it due today; one day ahead is
/// only a journey to another time zone.
pub fn next(since: &str, today: i64) -> Option<i64> {
    if since.is_empty() {
        return None;
    }
    let from = day_index(since).filter(|d| *d <= today + 1);
    Some(from.map_or(today, month_after))
}

/// Whether the sort is to be done `today`: its day came, maybe while Orchestra was closed.
pub fn due(since: &str, today: i64) -> bool {
    next(since, today).is_some_and(|day| day <= today)
}

/// The title and the text (Markdown) of the message about what was `found`; None: nothing to
/// propose, so nothing to say.
pub fn message(found: &[Found]) -> Option<(String, String)> {
    let off: usize = found.iter().map(|f| f.off.len()).sum();
    let add: usize = found.iter().map(|f| f.add.len()).sum();
    let mut counts = Vec::new();
    if off > 0 {
        counts.push(crate::trf!("{off} à éteindre", "{off} to switch off"));
    }
    if add > 0 {
        counts.push(crate::trf!("{add} à ajouter", "{add} to add"));
    }
    if counts.is_empty() {
        return None;
    }
    let counts = counts.join(", ");
    let title = crate::trf!("Tri des skills : {counts}", "Skills to sort: {counts}");
    let mut text = String::new();
    for f in found
        .iter()
        .filter(|f| !f.off.is_empty() || !f.add.is_empty())
    {
        text.push_str(&format!("**{}**\n", f.title));
        for p in &f.off {
            let (name, why) = (&p.name, p.why.says());
            text.push_str(&crate::trf!(
                "- À éteindre : {name}. {why}\n",
                "- To switch off: {name}. {why}\n"
            ));
        }
        for r in &f.add {
            let (name, what) = (r.skill.name(), r.what);
            text.push_str(&crate::trf!(
                "- À ajouter : {name}. {what}.",
                "- To add: {name}. {what}."
            ));
            if r.record.is_none() {
                text.push_str(crate::tr!(
                    " Sa sécurité reste à contrôler.",
                    " Its security is still to be checked."
                ));
            }
            text.push('\n');
        }
        text.push('\n');
    }
    text.push_str(crate::tr!(
        "Rien n'a été changé : c'est toi qui choisis, dans l'écran Skills.",
        "Nothing was changed: you choose, on the Skills screen."
    ));
    Some((title, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::cleanup::Why;
    use crate::skills::packs;

    fn day(s: &str) -> i64 {
        day_index(s).unwrap()
    }

    #[test]
    fn the_next_sort_is_the_same_day_a_month_later() {
        for (since, wanted) in [
            ("2026-12-23", "2027-01-23"),
            ("2026-11-30", "2026-12-30"),
            // The last day of a shorter month.
            ("2027-01-31", "2027-02-28"),
            ("2028-01-30", "2028-02-29"),
            ("2027-03-31", "2027-04-30"),
        ] {
            assert_eq!(next(since, day(since)), Some(day(wanted)), "{since}");
        }
    }

    #[test]
    fn it_is_due_from_its_day_on_and_never_when_not_asked_for() {
        let since = "2026-12-23";
        assert!(!due(since, day("2026-12-23")));
        assert!(!due(since, day("2027-01-22")));
        assert!(due(since, day("2027-01-23")));
        assert!(due(since, day("2027-06-01")), "Orchestra was closed");
        assert_eq!(next("", day(since)), None);
        assert!(!due("", day(since)));
    }

    #[test]
    fn a_wrong_day_doesnt_stop_the_sorts_but_a_journey_starts_none() {
        let today = day("2026-12-23");
        assert!(due("bientôt", today));
        assert!(due("2031-01-01", today));
        assert!(!due("2026-12-24", today));
    }

    fn off(name: &str) -> Proposal {
        Proposal {
            dir: name.into(),
            name: name.into(),
            why: Why::Blocked,
        }
    }

    fn add(name: &str) -> Recommendation {
        Recommendation {
            skill: packs::find(name).unwrap(),
            what: "Lit et remplit des PDF",
            why: String::new(),
            because: String::new(),
            have: None,
            record: None,
        }
    }

    fn found(title: &str, off: Vec<Proposal>, add: Vec<Recommendation>) -> Found {
        Found {
            title: title.into(),
            off,
            add,
        }
    }

    #[test]
    fn one_message_tells_every_project_that_has_something() {
        let all = [
            found("Site", vec![off("tdd"), off("wizard")], vec![add("pdf")]),
            found("Rangé", vec![], vec![]),
            found("Appli", vec![off("tdd")], vec![]),
        ];
        let (title, text) = message(&all).unwrap();
        assert_eq!(title, "Tri des skills : 3 à éteindre, 1 à ajouter");
        assert_eq!(
            text,
            "**Site**\n\
             - À éteindre : tdd. Bloqué par le contrôle de sécurité.\n\
             - À éteindre : wizard. Bloqué par le contrôle de sécurité.\n\
             - À ajouter : pdf. Lit et remplit des PDF. Sa sécurité reste à contrôler.\n\n\
             **Appli**\n\
             - À éteindre : tdd. Bloqué par le contrôle de sécurité.\n\n\
             Rien n'a été changé : c'est toi qui choisis, dans l'écran Skills."
        );
        let (title, _) = message(&[found("Site", vec![], vec![add("pdf")])]).unwrap();
        assert_eq!(title, "Tri des skills : 1 à ajouter");
    }

    #[test]
    fn nothing_to_propose_gives_no_message() {
        assert!(message(&[]).is_none());
        assert!(message(&[found("Site", vec![], vec![])]).is_none());
    }
}
