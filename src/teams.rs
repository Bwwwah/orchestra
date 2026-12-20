//! The space's teams (`model::Team`): who takes the steps of each domain.
//!
//! A space that never had teams gets the four of `defaults` when it is read: Design,
//! Développement, Tests, Sécurité, nobody in them yet.
//!
//! The teams also live in a small Loro document (`Workspace::teams_crdt`, base64): one entry
//! per team, its id, holding the team as JSON. Before copies are joined, each side's teams
//! are brought into its document (`reconcile`), as edits of their own; joining the documents
//! then keeps every team added or removed on either side, and for a team changed on both
//! sides, the later change. In a team space the document goes to the server and from it to
//! the others (`LiveMsg::Teams`); the window and an AI writing the file join theirs
//! (`collab::merge_disk`).
//!
//! The four teams of a new space are recorded the same way on every computer (same names,
//! same edit), so two computers that made them apart don't get them twice.

use crate::model::{Team, TeamMember, Workspace};
use base64::Engine;
use loro::{ExportMode, LoroDoc};
use std::collections::BTreeMap;

const TEAMS: &str = "teams";

/// The four teams of a new space, in their order (same ids as the new interface's colours).
pub fn defaults() -> Vec<Team> {
    [
        ("design", crate::tr!("Design", "Design"), "#F472B6"),
        ("dev", crate::tr!("Développement", "Development"), "#60A5FA"),
        ("tests", crate::tr!("Tests", "Tests"), "#4ADE80"),
        ("security", crate::tr!("Sécurité", "Security"), "#F5A524"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (id, name, color))| Team {
        id: id.into(),
        name: name.into(),
        color: color.into(),
        rank: i as u32,
        ..Default::default()
    })
    .collect()
}

/// A space that never had teams gets the four of `defaults`, recorded at once in its
/// document (so that later changes come after them). One whose teams were all removed keeps
/// none.
pub fn ensure_defaults(ws: &mut Workspace) {
    if ws.teams.is_empty() && ws.teams_crdt.is_none() {
        ws.teams = defaults();
        reconcile(ws);
    }
}

fn decode(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(s).ok()
}

fn load(s: Option<&str>) -> LoroDoc {
    s.and_then(decode)
        .and_then(|bytes| {
            let d = LoroDoc::new();
            d.import(&bytes).ok().map(|_| d)
        })
        .unwrap_or_default()
}

fn save(doc: &LoroDoc) -> Option<String> {
    doc.export(ExportMode::Snapshot)
        .ok()
        .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The document's entries: team id -> the team as JSON.
fn entries(doc: &LoroDoc) -> BTreeMap<String, String> {
    match doc.get_map(TEAMS).get_deep_value() {
        loro::LoroValue::Map(m) => m
            .iter()
            .filter_map(|(k, v)| match v {
                loro::LoroValue::String(s) => Some((k.to_string(), s.to_string())),
                _ => None,
            })
            .collect(),
        _ => BTreeMap::new(),
    }
}

/// The teams a document holds, in their order. One this version can't read is left out.
fn teams_of(doc: &LoroDoc) -> Vec<Team> {
    let mut out: Vec<Team> = entries(doc)
        .values()
        .filter_map(|j| serde_json::from_str(j).ok())
        .collect();
    out.sort_by(|a, b| a.rank.cmp(&b.rank).then_with(|| a.id.cmp(&b.id)));
    out
}

/// Bring the space's teams into its document (making one if it has none): each team added,
/// changed or removed since is an edit of this program. Returns true when the document
/// changed. Nothing to do for a space without teams nor document.
pub fn reconcile(ws: &mut Workspace) -> bool {
    let had = ws.teams_crdt.is_some();
    if ws.teams.is_empty() && !had {
        return false;
    }
    let doc = load(ws.teams_crdt.as_deref());
    let target: BTreeMap<String, String> = ws
        .teams
        .iter()
        .map(|t| (t.id.clone(), serde_json::to_string(t).unwrap_or_default()))
        .collect();
    let now = entries(&doc);
    if now == target && had {
        return false;
    }
    if now != target {
        let text: Vec<&str> = target.values().map(String::as_str).collect();
        let _ = doc.set_peer_id(crate::crdt::peer_for("equipes", &doc, &text.join("\u{0}")));
        let map = doc.get_map(TEAMS);
        for k in now.keys().filter(|k| !target.contains_key(*k)) {
            let _ = map.delete(k);
        }
        for (k, v) in &target {
            if now.get(k) != Some(v) {
                let _ = map.insert(k, v.as_str());
            }
        }
        doc.commit();
    }
    match save(&doc) {
        Some(s) => {
            ws.teams_crdt = Some(s);
            true
        }
        None => false,
    }
}

/// Two teams documents joined: None when `theirs` can't be read or brings nothing `ours`
/// doesn't have. Used by the space's server too, for the document it keeps.
pub fn joined(ours: Option<&str>, theirs: &str) -> Option<String> {
    let bytes = decode(theirs)?;
    let doc = load(ours);
    let before = doc.oplog_vv();
    doc.import(&bytes).ok()?;
    (doc.oplog_vv() != before).then(|| save(&doc)).flatten()
}

/// A teams document received (from the space's server) joined into the space's teams.
/// Returns true when they changed (the workspace is then to be saved).
pub fn absorb(ws: &mut Workspace, theirs: &str) -> bool {
    // What changed here goes into our document first, so it isn't lost in the join.
    reconcile(ws);
    let Some(doc) = joined(ws.teams_crdt.as_deref(), theirs) else {
        return false;
    };
    ws.teams = teams_of(&load(Some(&doc)));
    ws.teams_crdt = Some(doc);
    true
}

/// Another copy of the workspace's teams (the file written meanwhile by an AI) joined into
/// ours. A copy that knows nothing of teams (written by an older version) changes nothing.
/// Returns true when ours changed.
pub fn merge(ws: &mut Workspace, theirs: &Workspace) -> bool {
    if theirs.teams.is_empty() && theirs.teams_crdt.is_none() {
        return false;
    }
    let mut t = Workspace {
        teams: theirs.teams.clone(),
        teams_crdt: theirs.teams_crdt.clone(),
        ..Default::default()
    };
    reconcile(&mut t);
    match t.teams_crdt {
        Some(doc) => absorb(ws, &doc),
        None => false,
    }
}

/// The colours a team can take in Réglages › Espace et membres: the four of the default
/// teams first, then others that stay readable on the dark cards.
pub const COLORS: [&str; 8] = [
    "#F472B6", "#60A5FA", "#4ADE80", "#F5A524", "#8B7CF6", "#22D3EE", "#F87171", "#A3E635",
];

/// How a team is composed, as Réglages › Espace et membres changes it. Every change leaves
/// the team as it was when there is nothing to do, and says whether it did something.
impl Team {
    /// The person of key `id` is in the team.
    pub fn has_person(&self, id: &str) -> bool {
        !id.is_empty() && self.members.iter().any(|m| m.person == id)
    }

    /// The AI `key` (`Ai::key`) is in the team, on whatever account.
    pub fn has_ai(&self, key: &str) -> bool {
        !key.is_empty() && self.members.iter().any(|m| m.ai == key)
    }

    /// Adds the person of key `id`, once.
    pub fn add_person(&mut self, id: &str) -> bool {
        if id.is_empty() || self.has_person(id) {
            return false;
        }
        self.members.push(TeamMember {
            person: id.into(),
            ..Default::default()
        });
        true
    }

    /// Adds the AI `key` on its default account, once.
    pub fn add_ai(&mut self, key: &str) -> bool {
        if key.is_empty() || self.has_ai(key) {
            return false;
        }
        self.members.push(TeamMember {
            ai: key.into(),
            ..Default::default()
        });
        true
    }

    /// Removes the member at `i` (a person or an AI).
    pub fn remove_member(&mut self, i: usize) -> bool {
        if i >= self.members.len() {
            return false;
        }
        self.members.remove(i);
        true
    }

    /// The account the AI `key` works on in the team (empty: its default one).
    pub fn set_account(&mut self, key: &str, account: &str) -> bool {
        match self.members.iter_mut().find(|m| !key.is_empty() && m.ai == key) {
            Some(m) if m.account != account => {
                m.account = account.into();
                true
            }
            _ => false,
        }
    }

    /// The skill `name` added to the team's, or taken out of them (whatever its case).
    pub fn toggle_skill(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let before = self.skills.len();
        self.skills.retain(|s| !s.eq_ignore_ascii_case(name));
        if self.skills.len() == before {
            self.skills.push(name.into());
        }
        true
    }

    /// The team's colour, « #RRGGBB »; anything else changes nothing.
    pub fn set_color(&mut self, hex: &str) -> bool {
        let ok = hex.len() == 7
            && hex.starts_with('#')
            && hex[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !ok || self.color.eq_ignore_ascii_case(hex) {
            return false;
        }
        self.color = hex.to_ascii_uppercase();
        true
    }
}

/// The red, green and blue of a colour « #RRGGBB » (None for anything else).
pub fn rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_team_is_composed_person_by_person_and_ai_by_ai() {
        let mut t = defaults().remove(1);
        assert!(t.add_person("cle"));
        assert!(!t.add_person("cle"), "once");
        assert!(!t.add_person(""));
        assert!(t.add_ai("claude"));
        assert!(!t.add_ai("claude"), "once");
        assert!(t.has_person("cle") && t.has_ai("claude") && !t.has_ai("codex"));
        // The AI's account: its default one until chosen.
        assert_eq!(t.members[1].account, "");
        assert!(t.set_account("claude", "pro-2"));
        assert!(!t.set_account("claude", "pro-2"));
        assert!(!t.set_account("codex", "x"), "not in the team");
        assert_eq!(t.members[1].account, "pro-2");
        assert!(t.remove_member(0));
        assert!(!t.remove_member(5));
        assert!(!t.has_person("cle"));
        assert_eq!(t.members.len(), 1);
    }

    #[test]
    fn a_teams_skills_and_colour_change() {
        let mut t = defaults().remove(0);
        assert!(t.toggle_skill("tdd"));
        assert!(t.toggle_skill(" code-review "));
        assert_eq!(t.skills, ["tdd", "code-review"]);
        assert!(t.toggle_skill("TDD"), "whatever its case");
        assert_eq!(t.skills, ["code-review"]);
        assert!(!t.toggle_skill("  "));
        assert!(t.set_color("#22d3ee"));
        assert_eq!(t.color, "#22D3EE");
        assert!(!t.set_color("#22D3EE"), "the same");
        for bad in ["22D3EE", "#22D3E", "#GGGGGG", "#ééé"] {
            assert!(!t.set_color(bad), "{bad}");
        }
        assert_eq!(rgb("#22D3EE"), Some([0x22, 0xD3, 0xEE]));
        assert_eq!(rgb("rouge"), None);
        assert!(COLORS.iter().all(|c| rgb(c).is_some()));
        assert_eq!(&COLORS[..4], defaults().iter().map(|t| t.color.as_str()).collect::<Vec<_>>());
    }

    fn space() -> Workspace {
        let mut ws = Workspace::default();
        ensure_defaults(&mut ws);
        ws
    }

    fn names(ws: &Workspace) -> Vec<&str> {
        ws.teams.iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn a_space_without_teams_gets_the_four_default_ones() {
        let ws = space();
        let ids: Vec<&str> = ws.teams.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["design", "dev", "tests", "security"]);
        assert!(ws.teams_crdt.is_some());
        assert!(
            ws.teams
                .iter()
                .all(|t| t.members.is_empty() && t.color.starts_with('#'))
        );
        // Read back from a file: the same, and not given again.
        let json = serde_json::to_string(&ws).unwrap();
        let mut back: Workspace = serde_json::from_str(&json).unwrap();
        ensure_defaults(&mut back);
        assert_eq!(back.teams, ws.teams);
        assert_eq!(back.teams_crdt, ws.teams_crdt);
    }

    #[test]
    fn a_space_whose_teams_were_all_removed_keeps_none() {
        let mut ws = space();
        ws.teams.clear();
        reconcile(&mut ws);
        ensure_defaults(&mut ws);
        assert!(ws.teams.is_empty());
    }

    #[test]
    fn an_old_file_without_teams_still_reads_and_a_team_it_cant_read_is_left_out() {
        let ws: Workspace = serde_json::from_str(r#"{"pages":[]}"#).unwrap();
        assert!(ws.teams.is_empty() && ws.teams_crdt.is_none());
        let ws: Workspace = serde_json::from_str(
            r#"{"teams":[{"id":"a","name":"A"},{"name":42},{"id":"b","name":"B","members":[{"ai":"codex"},7]}]}"#,
        )
        .unwrap();
        assert_eq!(names(&ws), ["A", "B"]);
        assert_eq!(ws.teams[1].members.len(), 1);
    }

    #[test]
    fn two_computers_that_made_the_default_teams_apart_dont_get_them_twice() {
        let mut a = space();
        let b = space();
        assert!(!merge(&mut a, &b), "nothing new: {:?}", names(&a));
        assert_eq!(a.teams.len(), 4);
    }

    #[test]
    fn changes_made_on_both_sides_are_all_kept() {
        let mut a = space();
        let mut b = a.clone();
        // Here: someone joins Design. There: Tests is removed and a team added.
        a.teams[0].members.push(TeamMember {
            person: "cle".into(),
            ..Default::default()
        });
        b.teams.retain(|t| t.id != "tests");
        b.teams.push(Team {
            id: "data".into(),
            name: "Données".into(),
            rank: 9,
            ..Default::default()
        });
        assert!(merge(&mut a, &b));
        assert_eq!(
            names(&a),
            ["Design", "Développement", "Sécurité", "Données"]
        );
        assert_eq!(a.teams[0].members.len(), 1);
        // And the other way: the same teams.
        let a_now = a.clone();
        assert!(merge(&mut b, &a_now));
        assert_eq!(b.teams, a.teams);
        // Joined again: nothing new.
        assert!(!merge(&mut a, &b));
    }

    #[test]
    fn the_same_team_changed_on_both_sides_keeps_one_change_whole() {
        let mut a = space();
        let mut b = a.clone();
        a.teams[1].name = "Code".into();
        b.teams[1].color = "#000000".into();
        merge(&mut a, &b);
        merge(&mut b, &a.clone());
        assert_eq!(a.teams, b.teams);
        let dev = &a.teams[1];
        assert!(
            (dev.name == "Code") != (dev.color == "#000000"),
            "one change, whole: {dev:?}"
        );
    }

    #[test]
    fn a_copy_that_knows_nothing_of_teams_changes_nothing() {
        let mut a = space();
        let before = a.teams.clone();
        assert!(!merge(&mut a, &Workspace::default()));
        assert_eq!(a.teams, before);
    }

    #[test]
    fn the_servers_document_takes_only_news() {
        let a = space();
        let doc = a.teams_crdt.clone().unwrap();
        let kept = joined(None, &doc).expect("first one is news");
        assert!(joined(Some(&kept), &doc).is_none());
        assert!(joined(Some(&kept), "pas du base64 !").is_none());
        let mut b = a.clone();
        b.teams[2].skills.push("tdd".into());
        reconcile(&mut b);
        let kept = joined(Some(&kept), b.teams_crdt.as_deref().unwrap()).expect("news");
        let mut c = Workspace::default();
        assert!(absorb(&mut c, &kept));
        assert_eq!(c.teams, b.teams);
    }
}
