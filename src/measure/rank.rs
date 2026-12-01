//! Ranking of the simplifications the AI proposes: each one has an expected gain and a risk
//! of changing the behaviour. The AI is asked for a fixed format; this reads it back
//! (tolerantly, French or English) and orders the list, best gain for least risk first.

/// Three levels, for the gain and for the risk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Low = 1,
    Medium = 2,
    High = 3,
}

impl Level {
    /// Reads « faible », « moyen », « élevé », « low », « high »… ; None when not recognised.
    fn parse(s: &str) -> Option<Level> {
        let s = s.trim().to_lowercase();
        let s = s.trim_matches(|c: char| !c.is_alphabetic());
        if s.starts_with("faib")
            || s.starts_with("bas")
            || s.starts_with("low")
            || s.starts_with("min")
        {
            Some(Level::Low)
        } else if s.starts_with("moy") || s.starts_with("med") || s.starts_with("mod") {
            Some(Level::Medium)
        } else if s.starts_with("él")
            || s.starts_with("el")
            || s.starts_with("fort")
            || s.starts_with("haut")
            || s.starts_with("high")
            || s.starts_with("maj")
            || s.starts_with("import")
        {
            Some(Level::High)
        } else {
            None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Level::Low => crate::tr!("faible", "low"),
            Level::Medium => crate::tr!("moyen", "medium"),
            Level::High => crate::tr!("élevé", "high"),
        }
    }
}

/// One proposed simplification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Simplification {
    pub title: String,
    /// File and function, as the AI wrote them.
    pub place: String,
    pub change: String,
    pub gain: Level,
    pub risk: Level,
}

impl Simplification {
    /// Higher is better: a big gain with a small risk. Unknown levels were set to medium.
    fn score(&self) -> i32 {
        self.gain as i32 - self.risk as i32
    }

    /// The step to propose, written « Theme: action » on one line: the change, where, and
    /// what the gain and the risk are expected to be.
    pub fn step_title(&self) -> String {
        let mut t = format!("Refactor : {}", self.title);
        if !self.place.is_empty() {
            t.push_str(&format!(" ({})", self.place));
        }
        t.push_str(&crate::trf!(
            " — gain {}, risque {}",
            " — gain {}, risk {}",
            self.gain.label(),
            self.risk.label()
        ));
        crate::richtext::one_line(&t, crate::project::STEP_MAX)
    }
}

/// The steps to propose for a ranked list, in the same order.
pub fn step_titles(list: &[Simplification]) -> Vec<String> {
    list.iter().map(Simplification::step_title).collect()
}

/// The part of the prompt that asks for the format `parse` reads.
pub const FORMAT: &str = "Format de la réponse, strictement : pour chaque simplification, un bloc\n\
### <titre court>\n\
Fichier: <chemin et fonction>\n\
Changement: <ce qu'il faut changer>\n\
Gain: faible|moyen|élevé\n\
Risque: faible|moyen|élevé\n\
Les blocs sont séparés par une ligne vide. Rien d'autre avant ni après les blocs. « Risque » est \
le risque de changer le comportement.";

/// Reads the AI's answer and orders it: best score first, then smaller risk, then bigger gain,
/// then the AI's own order. Blocks without a title or without a change are dropped.
pub fn parse(answer: &str) -> Vec<Simplification> {
    let mut items: Vec<Simplification> = Vec::new();
    let mut cur: Option<Simplification> = None;
    let flush = |cur: &mut Option<Simplification>, items: &mut Vec<Simplification>| {
        if let Some(s) = cur.take()
            && !s.title.is_empty()
            && !s.change.is_empty()
        {
            items.push(s);
        }
    };
    for raw in answer.lines() {
        let line = raw.trim().trim_start_matches(['-', '*', ' ']).trim();
        if let Some(title) = line.strip_prefix("###") {
            flush(&mut cur, &mut items);
            cur = Some(Simplification {
                title: title.trim().trim_matches('*').trim().to_string(),
                place: String::new(),
                change: String::new(),
                gain: Level::Medium,
                risk: Level::Medium,
            });
            continue;
        }
        let Some(s) = cur.as_mut() else { continue };
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().trim_matches('*').trim().to_lowercase();
        let value = value.trim().trim_matches('*').trim();
        match key.as_str() {
            "fichier" | "file" => s.place = value.to_string(),
            "changement" | "change" => s.change = value.to_string(),
            "gain" => s.gain = Level::parse(value).unwrap_or(Level::Medium),
            "risque" | "risk" => s.risk = Level::parse(value).unwrap_or(Level::Medium),
            _ => {}
        }
    }
    flush(&mut cur, &mut items);
    // `sort_by` is stable: equal entries keep the AI's order.
    items.sort_by(|a, b| {
        b.score()
            .cmp(&a.score())
            .then(a.risk.cmp(&b.risk))
            .then(b.gain.cmp(&a.gain))
    });
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "\
### Découper run()
Fichier: src/a.rs, run
Changement: extraire trois fonctions
Gain: moyen
Risque: élevé

### Retirer la dépendance foo
Fichier: Cargo.toml
Changement: supprimer foo
Gain: faible
Risque: faible

### Factoriser le test
- **Fichier:** src/b.rs
- **Changement:** une aide commune
- **Gain:** Élevé
- **Risque:** Faible
";

    #[test]
    fn the_list_is_ordered_by_gain_then_risk() {
        let r = parse(ANSWER);
        let titles: Vec<&str> = r.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Factoriser le test",
                "Retirer la dépendance foo",
                "Découper run()"
            ]
        );
        assert_eq!(r[0].gain, Level::High);
        assert_eq!(r[0].risk, Level::Low);
        assert_eq!(r[0].place, "src/b.rs");
    }

    #[test]
    fn english_levels_and_unknown_ones_are_read() {
        let r = parse("### A\nChange: x\nGain: high\nRisk: banana\n");
        assert_eq!(r[0].gain, Level::High);
        assert_eq!(r[0].risk, Level::Medium);
    }

    #[test]
    fn a_block_without_change_or_text_outside_blocks_is_dropped() {
        let r = parse("Voici la liste\nGain: élevé\n### Vide\nGain: élevé\n### B\nChangement: y\n");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].title, "B");
    }

    #[test]
    fn a_simplification_becomes_a_one_line_step() {
        let r = parse(ANSWER);
        let t = r[0].step_title();
        assert!(t.starts_with("Refactor : Factoriser le test (src/b.rs)"), "{t}");
        assert!(!t.contains('\n'));
        assert_eq!(step_titles(&r).len(), 3);
    }

    #[test]
    fn ties_keep_the_ai_order() {
        let r = parse("### 1\nChangement: a\n### 2\nChangement: b\n");
        assert_eq!(r[0].title, "1");
        assert_eq!(r[1].title, "2");
    }
}
