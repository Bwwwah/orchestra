//! The space's team discussion: one channel for everybody (`GENERAL`) and one per team, where
//! people and AIs write (`TeamMsg`). Not the discussion of one project (`model::ChatMsg`).
//!
//! The messages also live in a Loro document (`Workspace::discussion_crdt`, base64): one entry
//! per message, its id, holding the message as JSON. A message is only ever added, never
//! changed nor removed, so joining two documents keeps the messages of both sides. In a team
//! space, what is new goes to the server and from it to the others (`LiveMsg::Discussion`);
//! the window and an AI writing the file join theirs (`collab::merge_disk`).
//!
//! Every message goes through `post`, which masks the secrets in it before it is kept. The
//! space's server checks who wrote what it receives and that nothing was rewritten (`taken`).

use crate::model::{Team, Workspace};
use crate::project::{RECEIVED_AUTHOR_MAX, RECEIVED_CHAT_MAX};
use crate::teams::{decode, encode, entries, load, save};
use loro::ExportMode;
use serde::{Deserialize, Serialize};

/// The map of the Loro document holding the messages.
const MESSAGES: &str = "messages";

/// The channel of the whole space; the others are the teams', by their id.
pub const GENERAL: &str = "general";

/// What a card is about (`MsgCard::kind`): a step of a project, a debate of the space.
pub const CARD_STEP: &str = "step";
pub const CARD_DEBATE: &str = "debate";

/// One message of the team discussion.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct TeamMsg {
    #[serde(default)]
    pub id: String,
    /// `GENERAL`, or the id of a team.
    #[serde(default)]
    pub channel: String,
    /// The member who wrote it (`ProjectMember::id`) or, for an AI, the one it works for.
    /// Empty outside a team space.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person: String,
    /// Written by an AI: which (`Ai::key`). Empty for a person.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ai: String,
    /// The author's name when it was written.
    #[serde(default)]
    pub author: String,
    /// The author's team (its id), when known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub team: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub at: u64,
    /// What it is about, shown under it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub card: Option<MsgCard>,
}

impl TeamMsg {
    /// Written by the person `me` (its member id; empty outside a team space), not by an AI.
    pub fn is_by(&self, me: &str) -> bool {
        self.ai.is_empty() && self.person == me
    }

    /// Written by the same person or AI as `other`.
    pub fn same_author(&self, other: &TeamMsg) -> bool {
        (&self.ai, &self.person, &self.author) == (&other.ai, &other.person, &other.author)
    }
}

/// Something of a project attached to a message.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct MsgCard {
    /// `CARD_STEP`; a kind this version doesn't know shows its title only.
    #[serde(default)]
    pub kind: String,
    /// The project's page.
    #[serde(default)]
    pub project: String,
    /// The step's id.
    #[serde(default)]
    pub id: String,
    /// Its title when the message was written.
    #[serde(default)]
    pub title: String,
}

/// The channels of the space, in their order: id and name.
pub fn channels(teams: &[Team]) -> Vec<(String, String)> {
    std::iter::once((
        GENERAL.to_string(),
        crate::tr!("Général", "General").to_string(),
    ))
    .chain(teams.iter().map(|t| (t.id.clone(), t.name.clone())))
    .collect()
}

/// The channel an AI names by its id or its name, whatever its case. Err: which there are.
pub fn channel_named(teams: &[Team], want: &str) -> Result<String, String> {
    let low = want.trim().to_lowercase();
    let all = channels(teams);
    if let Some((id, _)) = all
        .iter()
        .find(|(id, name)| *id == want.trim() || name.trim().to_lowercase() == low)
    {
        return Ok(id.clone());
    }
    let names: Vec<&str> = all.iter().map(|(_, n)| n.as_str()).collect();
    Err(format!("no channel {want} (channels: {})", names.join(", ")))
}

/// The team AI `key` speaks for in `channel`: the channel's when it is one of its members,
/// else the first team that has it (empty: none).
pub fn team_of_ai(teams: &[Team], key: &str, channel: &str) -> String {
    teams
        .iter()
        .find(|t| t.id == channel && t.has_ai(key))
        .or_else(|| teams.iter().find(|t| t.has_ai(key)))
        .map(|t| t.id.clone())
        .unwrap_or_default()
}

/// The team the person of key `id` speaks for in `channel`: as `team_of_ai`.
pub fn team_of_person(teams: &[Team], id: &str, channel: &str) -> String {
    teams
        .iter()
        .find(|t| t.id == channel && t.has_person(id))
        .or_else(|| teams.iter().find(|t| t.has_person(id)))
        .map(|t| t.id.clone())
        .unwrap_or_default()
}

/// How many messages of `channel` the person `me` (its member id; empty outside a team
/// space) didn't write. Messages are only ever added: the ones read are a count of these
/// (`Settings::discussion_read`), which a message written earlier and received late, or
/// another computer's clock, can't fool.
pub fn from_others(ws: &Workspace, channel: &str, me: &str) -> usize {
    ws.discussion
        .iter()
        .filter(|m| m.channel == channel && !m.is_by(me))
        .count()
}

/// The messages of `channel` the person `me` hasn't seen yet.
pub fn unread(ws: &Workspace, channel: &str, me: &str) -> usize {
    let read = ws.settings.discussion_read.get(channel).copied();
    from_others(ws, channel, me).saturating_sub(read.unwrap_or(0))
}

/// The person `me` has seen all of `channel`. Returns true when something was unread.
pub fn mark_read(ws: &mut Workspace, channel: &str, me: &str) -> bool {
    if unread(ws, channel, me) == 0 {
        return false;
    }
    let n = from_others(ws, channel, me);
    ws.settings.discussion_read.insert(channel.to_string(), n);
    true
}

/// Post `msg` in its channel: its secrets masked, its id and its time given here. Returns the
/// message's id. Err: why not (said to an AI as it is).
pub fn post(ws: &mut Workspace, mut msg: TeamMsg) -> Result<String, String> {
    if !channels(&ws.teams).iter().any(|(id, _)| *id == msg.channel) {
        return Err(format!("no channel {}", msg.channel));
    }
    // Masked before it is cut: half a key would no longer be recognised.
    msg.text = crate::messaging::without_secrets(msg.text.trim());
    if let Some(c) = &mut msg.card {
        c.title = crate::messaging::without_secrets(&c.title);
    }
    if msg.text.is_empty() {
        return Err("the message is empty".into());
    }
    msg.id = crate::model::new_id();
    msg.at = crate::model::now_ms();
    tidy(&mut msg);
    let id = msg.id.clone();
    ws.discussion.push(msg);
    record(ws);
    Ok(id)
}

/// A message brought to a reasonable size, whoever wrote it.
fn tidy(m: &mut TeamMsg) {
    if m.text.chars().count() > RECEIVED_CHAT_MAX {
        m.text = m.text.chars().take(RECEIVED_CHAT_MAX).collect::<String>() + "…";
    }
    m.author = crate::richtext::one_line(&m.author, RECEIVED_AUTHOR_MAX);
    m.person = crate::project::received_person(&m.person);
}

/// The messages a document holds, oldest first. One this version can't read is left out (the
/// document keeps it).
fn messages_of(doc: &loro::LoroDoc) -> Vec<TeamMsg> {
    let mut out: Vec<TeamMsg> = entries(doc, MESSAGES)
        .into_iter()
        .filter_map(|(id, j)| {
            let mut m: TeamMsg = serde_json::from_str(&j).ok()?;
            m.id = id;
            tidy(&mut m);
            Some(m)
        })
        .collect();
    out.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
    out
}

/// Bring the messages the space's document doesn't have into it (making one if it has none).
fn record(ws: &mut Workspace) {
    if ws.discussion.is_empty() {
        return;
    }
    let doc = load(ws.discussion_crdt.as_deref());
    let known = entries(&doc, MESSAGES);
    let new: Vec<(String, String)> = ws
        .discussion
        .iter()
        .filter(|m| !known.contains_key(&m.id))
        .map(|m| (m.id.clone(), serde_json::to_string(m).unwrap_or_default()))
        .collect();
    if new.is_empty() {
        return;
    }
    write(&doc, &new);
    if let Some(s) = save(&doc) {
        ws.discussion_crdt = Some(s);
    }
}

/// Write `list` (id, message as JSON) into the document, as one edit.
fn write(doc: &loro::LoroDoc, list: &[(String, String)]) {
    let text: Vec<&str> = list.iter().map(|(_, j)| j.as_str()).collect();
    let _ = doc.set_peer_id(crate::crdt::peer_for(
        "discussion",
        doc,
        &text.join("\u{0}"),
    ));
    let map = doc.get_map(MESSAGES);
    for (id, j) in list {
        let _ = map.insert(id, j.as_str());
    }
    doc.commit();
}

/// A discussion document received (whole, or only what is new) joined into the space's.
/// Returns true when it brought something (the workspace is then to be saved).
pub fn absorb(ws: &mut Workspace, theirs: &str) -> bool {
    record(ws);
    let Some(doc) = crate::teams::joined(ws.discussion_crdt.as_deref(), theirs) else {
        return false;
    };
    ws.discussion = messages_of(&load(Some(&doc)));
    ws.discussion_crdt = Some(doc);
    true
}

/// Another copy of the workspace's discussion (the file written meanwhile by an AI) joined
/// into ours. Returns true when ours changed.
pub fn merge(ws: &mut Workspace, theirs: &Workspace) -> bool {
    if theirs.discussion.is_empty() && theirs.discussion_crdt.is_none() {
        return false;
    }
    let mut t = Workspace {
        discussion: theirs.discussion.clone(),
        discussion_crdt: theirs.discussion_crdt.clone(),
        ..Default::default()
    };
    record(&mut t);
    match t.discussion_crdt {
        Some(doc) if ws.discussion_crdt.as_ref() != Some(&doc) => absorb(ws, &doc),
        _ => false,
    }
}

/// What `doc` has that `sent` doesn't, to send alone: the discussion grows, a message
/// doesn't carry all of it. The whole of `doc` when nothing was sent; None: nothing new.
pub fn news(doc: &str, sent: Option<&str>) -> Option<String> {
    let Some(sent) = sent else {
        return Some(doc.to_string());
    };
    if sent == doc {
        return None;
    }
    let now = load(Some(doc));
    let had = load(Some(sent)).oplog_vv();
    if now.oplog_vv() == had {
        return None;
    }
    now.export(ExportMode::updates(&had)).ok().map(|b| encode(&b))
}

/// What the space's server made of a discussion document sent by a member (`taken`).
pub struct Taken {
    /// The document to keep.
    pub doc: String,
    /// What it adds to the one kept before: to pass on to the others.
    pub news: String,
    /// The server corrected something: the sender is to get the news too.
    pub corrected: bool,
}

/// For the space's server: `theirs`, sent by the member of key `member`, joined into the
/// document it keeps. No message comes in under another member's id (only its name is left,
/// as for `ChatMsg`), and a message already there can't be changed nor removed. None: nothing
/// new, or not a document.
pub fn taken(ours: Option<&str>, theirs: &str, member: &str) -> Option<Taken> {
    let bytes = decode(theirs)?;
    let doc = load(ours);
    let before = doc.oplog_vv();
    let had = entries(&doc, MESSAGES);
    doc.import(&bytes).ok()?;
    if doc.oplog_vv() == before {
        return None;
    }
    let now = entries(&doc, MESSAGES);
    let mut fixes: Vec<(String, String)> = had
        .iter()
        .filter(|(id, j)| now.get(*id) != Some(*j))
        .map(|(id, j)| (id.clone(), j.clone()))
        .collect();
    fixes.extend(
        now.iter()
            .filter(|(id, _)| !had.contains_key(*id))
            .filter_map(|(id, j)| Some((id.clone(), unsigned(j, member)?))),
    );
    if !fixes.is_empty() {
        write(&doc, &fixes);
    }
    let news = encode(&doc.export(ExportMode::updates(&before)).ok()?);
    Some(Taken {
        doc: save(&doc)?,
        news,
        corrected: !fixes.is_empty(),
    })
}

/// The message `json` without the member's id it bears, when it isn't `member`'s; None when
/// there is nothing to take out. Read as plain JSON: what a newer version adds is kept.
fn unsigned(json: &str, member: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(json).ok()?;
    let m = v.as_object_mut()?;
    let person = m.get("person")?;
    if person.as_str() == Some("") || person.as_str() == Some(member) {
        return None;
    }
    m.remove("person");
    Some(v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space() -> Workspace {
        let mut ws = Workspace::default();
        crate::teams::ensure_defaults(&mut ws);
        ws
    }

    fn say(ws: &mut Workspace, channel: &str, text: &str) -> String {
        let msg = TeamMsg {
            channel: channel.into(),
            author: "Ana".into(),
            person: "ana".into(),
            text: text.into(),
            ..Default::default()
        };
        post(ws, msg).unwrap()
    }

    fn texts(ws: &Workspace) -> Vec<&str> {
        ws.discussion.iter().map(|m| m.text.as_str()).collect()
    }

    #[test]
    fn a_general_channel_and_one_per_team() {
        let ws = space();
        let ids: Vec<String> = channels(&ws.teams).into_iter().map(|c| c.0).collect();
        assert_eq!(ids, ["general", "design", "dev", "tests", "security"]);
        assert_eq!(channel_named(&ws.teams, " DÉVELOPPEMENT ").unwrap(), "dev");
        assert_eq!(channel_named(&ws.teams, "general").unwrap(), GENERAL);
        let err = channel_named(&ws.teams, "marketing").unwrap_err();
        assert!(err.contains("Sécurité"), "{err}");
    }

    #[test]
    fn a_message_is_kept_and_read_back_whole() {
        let mut ws = space();
        let msg = TeamMsg {
            channel: "dev".into(),
            ai: "codex".into(),
            author: "Codex".into(),
            team: "dev".into(),
            text: "  C'est prêt.  ".into(),
            card: Some(MsgCard {
                kind: CARD_STEP.into(),
                project: "p".into(),
                id: "s".into(),
                title: "Test : faire un".into(),
            }),
            ..Default::default()
        };
        let id = post(&mut ws, msg).unwrap();
        let m = ws.discussion[0].clone();
        assert_eq!((m.id.as_str(), m.text.as_str()), (id.as_str(), "C'est prêt."));
        assert!(m.at > 0);
        let back: Workspace =
            serde_json::from_str(&serde_json::to_string(&ws).unwrap()).unwrap();
        assert_eq!(back.discussion, ws.discussion);
        assert_eq!(back.discussion_crdt, ws.discussion_crdt);
        // The document holds the same message.
        assert_eq!(messages_of(&load(ws.discussion_crdt.as_deref())), [m]);
    }

    #[test]
    fn an_old_file_without_a_discussion_still_reads_and_none_is_written() {
        let ws: Workspace = serde_json::from_str(r#"{"pages":[]}"#).unwrap();
        assert!(ws.discussion.is_empty() && ws.discussion_crdt.is_none());
        assert!(!serde_json::to_string(&ws).unwrap().contains("discussion"));
        // A card of another shape doesn't lose the message; what isn't one is left out.
        let ws: Workspace = serde_json::from_str(
            r#"{"discussion":[{"id":"a","text":"A","card":7},{"id":"b","text":{}},{"id":"c","text":"C"}]}"#,
        )
        .unwrap();
        assert_eq!(texts(&ws), ["A", "C"]);
    }

    #[test]
    fn an_empty_message_or_an_unknown_channel_is_refused() {
        let mut ws = space();
        for (channel, text) in [("general", "  \n"), ("marketing", "Bonjour"), ("", "Bonjour")] {
            let msg = TeamMsg {
                channel: channel.into(),
                text: text.into(),
                ..Default::default()
            };
            assert!(post(&mut ws, msg).is_err(), "{channel}: {text}");
        }
        assert!(ws.discussion.is_empty() && ws.discussion_crdt.is_none());
    }

    #[test]
    fn secrets_are_masked_before_a_message_is_kept() {
        let mut ws = space();
        // Made up, put together here so that no scan of the code takes it for a real one.
        let key = format!("ghp_{}", "a1B2".repeat(9));
        say(&mut ws, "dev", &format!("La clé {key} marche.\npassword=hunter2"));
        let text = &ws.discussion[0].text;
        assert!(text.contains("marche") && text.contains(crate::risk::MASK), "{text}");
        let doc = entries(&load(ws.discussion_crdt.as_deref()), MESSAGES);
        let all = format!("{}{doc:?}", serde_json::to_string(&ws).unwrap());
        assert!(!all.contains(&key) && !all.contains("hunter2"), "{all}");
        // A very long one is cut.
        say(&mut ws, "dev", &"mot ".repeat(3000));
        assert_eq!(ws.discussion[1].text.chars().count(), RECEIVED_CHAT_MAX + 1);
    }

    #[test]
    fn messages_written_on_both_sides_are_all_kept() {
        let mut a = space();
        say(&mut a, "general", "Un");
        let mut b = a.clone();
        say(&mut a, "dev", "Deux");
        say(&mut b, "tests", "Trois");
        assert!(merge(&mut a, &b));
        let a_now = a.clone();
        assert!(merge(&mut b, &a_now));
        assert_eq!(a.discussion, b.discussion);
        let mut all = texts(&a);
        all.sort_unstable();
        assert_eq!(all, ["Deux", "Trois", "Un"]);
        // Joined again, or with a copy that knows nothing of it: nothing new.
        assert!(!merge(&mut a, &b));
        assert!(!merge(&mut a, &Workspace::default()));
        assert_eq!(a.discussion.len(), 3);
    }

    #[test]
    fn only_what_is_new_is_sent() {
        let mut a = space();
        for i in 0..50 {
            say(&mut a, "general", &format!("Message numéro {i}"));
        }
        let sent = a.discussion_crdt.clone().unwrap();
        assert_eq!(news(&sent, None).as_ref(), Some(&sent), "the whole, the first time");
        assert_eq!(news(&sent, Some(&sent)), None);
        let mut b = Workspace::default();
        assert!(absorb(&mut b, &sent));
        say(&mut a, "general", "Encore un");
        let new = news(a.discussion_crdt.as_deref().unwrap(), Some(&sent)).unwrap();
        assert!(new.len() * 4 < sent.len(), "{} / {}", new.len(), sent.len());
        assert!(absorb(&mut b, &new));
        // Read from A's document: messages of the same millisecond are in the order of their ids.
        let all = messages_of(&load(a.discussion_crdt.as_deref()));
        assert_eq!((all.len(), &b.discussion), (51, &all));
        assert!(!absorb(&mut b, "pas du base64 !"));
    }

    #[test]
    fn the_server_keeps_who_wrote_what_and_what_was_written() {
        let mut ana = space();
        let first = say(&mut ana, "general", "Bonjour");
        let t = taken(None, ana.discussion_crdt.as_deref().unwrap(), "ana").unwrap();
        assert!(!t.corrected);
        let kept = t.doc;
        assert!(taken(Some(&kept), &kept, "bob").is_none(), "nothing new");
        // Bob signs a message with Ana's id, rewrites hers and removes nothing else.
        let mut bob = Workspace::default();
        assert!(absorb(&mut bob, &kept));
        let forged = say(&mut bob, "general", "Je suis Ana");
        let doc = load(bob.discussion_crdt.as_deref());
        write(&doc, &[(first.clone(), r#"{"text":"Au revoir"}"#.into())]);
        let t = taken(Some(&kept), &save(&doc).unwrap(), "bob").unwrap();
        assert!(t.corrected);
        // Ana gets the news alone; Bob, who sent it, gets it back corrected.
        assert!(absorb(&mut ana, &t.news));
        assert!(absorb(&mut bob, &t.news));
        for ws in [&ana, &bob] {
            let of = |id: &str| ws.discussion.iter().find(|m| m.id == id).unwrap();
            assert_eq!((of(&first).text.as_str(), of(&first).person.as_str()), ("Bonjour", "ana"));
            assert_eq!((of(&forged).text.as_str(), of(&forged).person.as_str()), ("Je suis Ana", ""));
        }
        // Removed: put back.
        let doc = load(Some(&t.doc));
        let _ = doc.set_peer_id(7);
        let _ = doc.get_map(MESSAGES).delete(&first);
        doc.commit();
        let t = taken(Some(&t.doc), &save(&doc).unwrap(), "bob").unwrap();
        assert!(t.corrected);
        assert_eq!(messages_of(&load(Some(&t.doc))).len(), 2);
    }

    #[test]
    fn what_the_others_wrote_is_unread_until_seen() {
        let mut ws = space();
        say(&mut ws, "dev", "À moi");
        assert_eq!(unread(&ws, "dev", "ana"), 0, "one's own message is read");
        let mut ai = TeamMsg {
            channel: "dev".into(),
            person: "ana".into(),
            ai: "codex".into(),
            text: "Fini.".into(),
            ..Default::default()
        };
        post(&mut ws, ai.clone()).unwrap();
        assert_eq!((unread(&ws, "dev", "ana"), unread(&ws, "dev", "bob")), (1, 2));
        assert_eq!(unread(&ws, GENERAL, "ana"), 0);
        assert!(mark_read(&mut ws, "dev", "ana"));
        assert!(!mark_read(&mut ws, "dev", "ana"));
        // Written before the last one read, received after it: still unread.
        ai.id = "tard".into();
        ai.at = 1;
        ws.discussion.insert(0, ai);
        assert_eq!(unread(&ws, "dev", "ana"), 1);
        // Kept with the settings; a file without it still reads.
        let back: Workspace = serde_json::from_str(&serde_json::to_string(&ws).unwrap()).unwrap();
        assert_eq!(back.settings.discussion_read.get("dev"), Some(&1));
        assert!(!serde_json::to_string(&Workspace::default()).unwrap().contains("discussion_read"));
    }

    #[test]
    fn an_ai_speaks_for_the_team_of_the_channel_when_it_is_in_it() {
        let mut ws = space();
        for id in ["dev", "tests"] {
            ws.teams.iter_mut().find(|t| t.id == id).unwrap().add_ai("codex");
        }
        assert_eq!(team_of_ai(&ws.teams, "codex", "tests"), "tests");
        assert_eq!(team_of_ai(&ws.teams, "codex", GENERAL), "dev");
        assert_eq!(team_of_ai(&ws.teams, "vibe", "dev"), "");
    }
}
