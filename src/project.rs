//! AI projects: a page can be a project that gathers what the AIs did on it — the code
//! folder, its status, a state-of-play summary written by an AI, the steps to follow and
//! the AI sessions (Claude Code, Codex, claude.ai…) that worked on it.
//!
//! A project lives inside its page (`Page::project`), so it is saved, synced, merged and
//! exported like any page, and the AIs reach it through the MCP tools in mcp.rs.

use crate::LockOrRecover;
use crate::model::{Page, Workspace, is_zero, new_id, now_ms};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

mod choice;
mod compared;
mod finished;
mod groups;
mod images;
pub use choice::{DETAIL_MAX, MAX_ROUNDS, Picked, StepMockups};
#[cfg(test)]
pub use compared::tests as compared_tests;
pub use compared::{Checked, Comparison, GAP_MAX, GAPS_MAX, Gap, Verdict};
pub use finished::FinishedTask;
pub use groups::{AFTER_MAX, GroupPlan, TaskGroup};
pub use images::{IMAGES_MAX, StepImages, is_image_name};

/// Longest state of play kept (characters), and longest step title. Step titles are what
/// the AIs work from, so they are kept whole (the window shows one line, a click shows all).
pub const SUMMARY_MAX: usize = 4000;
pub const STEP_MAX: usize = 2000;

/// The longest step the AIs are asked to write (characters): room for the details a step
/// needs to stand on its own (see `self_contained_steps`).
pub const STEP_ASKED_MAX: usize = 400;

/// Said to every AI that writes steps. Each finished step closes the autonomous session's
/// conversation: the AI doing the next one starts from zero, with only the step's text, the
/// project's state and the code. A step that leans on the text it came from, or on the
/// steps around it, can't be done well.
pub fn self_contained_steps() -> &'static str {
    crate::tr!(
        "Chaque étape sera faite plus tard par une IA qui part de zéro, dans une nouvelle conversation : \
         elle ne verra que le texte de l'étape, l'état du projet et le code, ni cette demande ni les autres étapes. \
         Chaque étape doit donc se suffire à elle-même : nomme l'endroit concerné (fichier, module ou écran) et le \
         résultat attendu, et reprends les précisions utiles (valeurs, règles, noms, contraintes). \
         Ne renvoie jamais à « l'étape précédente », à « ci-dessus » ni au texte d'origine. \
         Les précisions restent dans la même phrase, entre virgules ou parenthèses, 400 caractères au plus.",
        "Each step will be done later by an AI starting from zero, in a new conversation: it will see only \
         the step's text, the project's state and the code, neither this request nor the other steps. \
         So each step must stand on its own: name the place concerned (file, module or screen) and the \
         expected result, and carry over the details that matter (values, rules, names, constraints). \
         Never refer to « the previous step », « above » or the original text. \
         The details stay in the same sentence, between commas or brackets, 400 characters at most."
    )
}

/// How an AI must write a step, said in its prompts and in the MCP tools' errors.
pub const AI_STEP_FORMAT: &str = "« Theme: action » — a short theme (1 to 4 words), a colon, then ONE action with its verb first (in French: « Thème : action à l'infinitif »), e.g. « Sécurité : échapper le nom du dossier passé à git (src/git.rs) ». One action per step: no « ; », « puis », « then », no second sentence.";

/// A step written by an AI, checked against `AI_STEP_FORMAT` and tidied (one line, « Thème :
/// action » spacing, the theme's first letter upper case). Err: why it doesn't fit, to tell
/// the AI so it rewrites the step. The person's own steps are never checked.
pub fn ai_step(title: &str) -> Result<String, String> {
    let t = crate::richtext::step_title(title, STEP_MAX);
    let bad = |why: &str| Err(format!("« {t} » : {why}. Expected {AI_STEP_FORMAT}"));
    let Some((theme, action)) = t.split_once(':') else {
        return bad("no theme before a colon");
    };
    let (theme, action) = (theme.trim(), action.trim());
    let words = theme.split_whitespace().count();
    if words == 0 || words > 4 || theme.chars().count() > 40 {
        return bad("the theme must be 1 to 4 words");
    }
    if theme.chars().any(|c| matches!(c, '(' | ')' | '«' | '»' | '"' | '`')) {
        return bad("the theme must be a plain word or two");
    }
    if action.chars().filter(|c| c.is_alphabetic()).count() < 3 {
        return bad("no action after the colon");
    }
    let low = format!(" {} ", action.to_lowercase());
    let two = action.contains(';')
        || [" puis ", " ensuite ", " then ", " and then ", " et ensuite "]
            .iter()
            .any(|w| low.contains(w))
        // A second sentence: « . » followed by a capital letter.
        || action
            .split(". ")
            .skip(1)
            .any(|s| s.chars().next().is_some_and(char::is_uppercase));
    if two {
        return bad("one action per step (split it into several steps)");
    }
    let mut c = theme.chars();
    let theme: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
    Ok(format!("{theme} : {action}"))
}

/// A state of play built from lists, so every AI's summary has the same shape:
/// "Fait", "En cours", "Bloquants", then free notes.
pub fn summary_from_parts(
    done: &[String],
    doing: &[String],
    blockers: &[String],
    notes: &str,
) -> String {
    let mut out = String::new();
    for (title, items) in [
        (crate::tr!("Fait", "Done"), done),
        (crate::tr!("En cours", "In progress"), doing),
        (crate::tr!("Bloquants", "Blockers"), blockers),
    ] {
        if items.is_empty() {
            continue;
        }
        out.push_str(&format!("### {title}\n"));
        for it in items {
            out.push_str(&format!("- {}\n", crate::richtext::one_line_md(it, 300)));
        }
        out.push('\n');
    }
    if !notes.trim().is_empty() {
        out.push_str(notes.trim());
    }
    out.trim().to_string()
}

/// The state of play folded to three lines: for "Fait", "En cours" and "Bloquants", the
/// first item of the section (plain text) and how many items follow it.
#[derive(Debug, Default, PartialEq)]
pub struct SummaryDigest {
    pub lines: [Option<(String, usize)>; 3],
    /// Some text the three lines don't show: other items, notes, other sections.
    pub more: bool,
}

/// The three-line digest of a state of play written with the sections of
/// `summary_from_parts` (French or English titles). None when the text has none of them:
/// it is then shown as it was written.
pub fn summary_digest(md: &str) -> Option<SummaryDigest> {
    fn section(title: &str) -> Option<usize> {
        let t = title.trim().trim_end_matches(':').trim().to_lowercase();
        match t.as_str() {
            "fait" | "done" => Some(0),
            "en cours" | "in progress" => Some(1),
            "bloquants" | "bloquant" | "blocages" | "blockers" | "blocker" => Some(2),
            _ => None,
        }
    }
    let mut items: [Vec<String>; 3] = Default::default();
    let mut found = false;
    let mut more = false;
    let mut cur: Option<usize> = None;
    for line in md.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if l.starts_with('#') {
            cur = section(l.trim_start_matches('#'));
            found |= cur.is_some();
            more |= cur.is_none();
            continue;
        }
        let item = ["- ", "* ", "+ "].iter().find_map(|p| l.strip_prefix(p));
        match (cur, item) {
            (Some(k), Some(it)) => {
                let it = crate::richtext::one_line(it, usize::MAX);
                if !it.is_empty() {
                    items[k].push(it);
                }
            }
            _ => more = true,
        }
    }
    if !found {
        return None;
    }
    let mut d = SummaryDigest {
        lines: Default::default(),
        more,
    };
    for (k, list) in items.into_iter().enumerate() {
        d.more |= list.len() > 1;
        let n = list.len().saturating_sub(1);
        d.lines[k] = list.into_iter().next().map(|first| (first, n));
    }
    Some(d)
}

/// The value of `all` whose JSON name or label is `s`, ignoring case and outer spaces.
fn by_name<T: Copy + Serialize>(all: &[T], label: fn(T) -> &'static str, s: &str) -> Option<T> {
    let s = s.trim().to_lowercase();
    all.iter().copied().find(|&k| {
        label(k).to_lowercase() == s
            || serde_json::to_value(k).is_ok_and(|v| v.as_str() == Some(s.as_str()))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    #[default]
    Idea,
    Active,
    Paused,
    Done,
}

impl ProjectStatus {
    pub const ALL: [ProjectStatus; 4] = [
        ProjectStatus::Idea,
        ProjectStatus::Active,
        ProjectStatus::Paused,
        ProjectStatus::Done,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ProjectStatus::Idea => crate::tr!("Idée", "Idea"),
            ProjectStatus::Active => crate::tr!("En cours", "In progress"),
            ProjectStatus::Paused => crate::tr!("En pause", "Paused"),
            ProjectStatus::Done => crate::tr!("Terminé", "Done"),
        }
    }

    /// Accepts the JSON name or the French label, ignoring case.
    pub fn from_name(s: &str) -> Option<Self> {
        by_name(&Self::ALL, Self::label, s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    #[default]
    Todo,
    Doing,
    Done,
}

impl StepStatus {
    pub const ALL: [StepStatus; 3] = [StepStatus::Todo, StepStatus::Doing, StepStatus::Done];

    pub fn label(self) -> &'static str {
        match self {
            StepStatus::Todo => crate::tr!("À faire", "To-do"),
            StepStatus::Doing => crate::tr!("En cours", "In progress"),
            StepStatus::Done => crate::tr!("Terminé", "Done"),
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        by_name(&Self::ALL, Self::label, s)
    }
}

/// One step to follow. `source` says who added it: "moi", "claude-code", "codex"…
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub title: String,
    /// A status this version doesn't know (added by a newer one) reads as « à faire ».
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub status: StepStatus,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
    /// Received from another member of a shared project. Decided here only, never taken
    /// from the other copy (see `Project::merge_steps`): the AIs are told such a step comes
    /// from elsewhere, to weigh it as a request rather than an order from this computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub received: bool,
    /// The computer whose AI set the step « doing » (`store::computer_id`), and when: the
    /// step is reserved, so that two AIs on a shared project never do the same step. Shared
    /// with the other copies; cleared when the step leaves « doing ».
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub held_by: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub held_at: u64,
    /// The model the person imposed for this step (empty: Orchestra chooses). Wins over the
    /// project's (`LaunchPrefs::model`) when the step is the one a session takes first.
    /// Decided on this computer only: the models offered depend on the AIs plugged in here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// The AI the person assigned to this step (None: the project's, `LaunchPrefs::agent`).
    /// Decided on this computer only, like the model: the AIs plugged in differ per computer.
    /// An AI this version doesn't know reads as none.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub agent: Option<crate::auto::Agent>,
    /// The person responsible for the step (`ProjectMember::id`; empty: nobody). Unlike the
    /// AI and the model, it is the team's: shared with the other copies. It may name someone
    /// who is no longer, or not yet, among `Project::members`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub assignee: String,
    /// What blocks the step, as said by the AI of a session sent on it alone (empty: not
    /// blocked). A field rather than a status, so that older versions still read the
    /// project; cleared as soon as the step changes status or an AI takes it again.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub blocked: String,
    /// What the step is about in detail (empty: the title says it all): the place in the
    /// code, the expected result, the rules that matter. Shared with the other copies; the
    /// AIs read it with the title in get_project_state.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The branch the step is done on (empty: the one checked out in the project's folder):
    /// a session sent on it starts from that branch and its work is merged back into it.
    /// Such a step is started on its own, never taken by a session on the whole project.
    /// Shared with the other copies, like the repository's branches.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
    /// How urgent the step is (normal unless the person says otherwise). Shared.
    #[serde(
        default,
        skip_serializing_if = "StepPriority::is_normal",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub priority: StepPriority,
    /// The day the step is due, « YYYY-MM-DD » (empty: no date). Shared: a day, the same
    /// in every time zone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub due: String,
    /// How hard the step looked to the maestro that planned it (None: not planned by it;
    /// `calib::step_tier` then estimates it from its words). Shared: it is about the step,
    /// not about this computer's AIs.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub tier: Option<crate::catalog::Tier>,
    /// The team of the space the step belongs to (`model::Team::id`; None: no team, as for
    /// every step written before teams). Shared with the other copies, like the assignee.
    /// It may name a team this space doesn't have: it then reads as none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,
    /// The Security team's veto, or the Tests team's refusal of a sub-task
    /// (`teams::send_back`): the step went back to a team, with why. Shown red
    /// (« Renvoyée ») until that team finishes it again; meanwhile it can't be merged.
    /// Shared with the other copies, like the team. Unreadable: none.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub sent_back: Option<SentBack>,
    /// The request the step is a sub-task of (`TaskGroup::id`; None: an ordinary step). A
    /// group the project doesn't have reads as none (`Project::group_of`). Shared.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub group_id: Option<String>,
    /// The sub-tasks of the same group to finish before this one (step ids), read with
    /// `Project::prerequisites`, which leaves out the unknown ones and the circles. Shared.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub after: Vec<String>,
    /// The team that finished the step (the last sub-task of its group, or one done again after
    /// a veto), while `team_id` says it waits for the merge or was merged
    /// (`Project::finish_step`). Shared like the team.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub finished_by: Option<String>,
    /// The mockups of a step of the Design team, whether they wait for the person's choice, and
    /// the one chosen (project/choice.rs). Shared, without the pictures. Unreadable: none.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub mockups: Option<StepMockups>,
    /// What a sub-task of the Tests team found when it compared the screen with the mockups of
    /// its group (project/compared.rs). Shared, without the pictures. Unreadable: none.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub compared: Vec<Comparison>,
    /// The pictures the person joined to it (project/images.rs). Shared, without the files.
    /// Unreadable: none.
    #[serde(
        default,
        skip_serializing_if = "StepImages::is_empty",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub images: StepImages,
    /// The skills chosen for it (`skills::assign`; None: not chosen yet). On this computer only,
    /// like the AI: each has its own skills. Unreadable: none.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub skills: Option<crate::skills::assign::TaskSkills>,
    /// When it was finished (ms; 0: it is open, or was finished before this was kept). Read with
    /// `Step::finished_at`. Shared and merged like the status.
    #[serde(
        default,
        skip_serializing_if = "is_zero",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub done_at: u64,
    /// Who did it: an AI (`Agent::holder`), a person (`ProjectMember::id`, or `SOURCE_PERSON` in
    /// a project without members). Empty: not known. Kept while it waits for the merge. Shared.
    #[serde(
        default,
        skip_serializing_if = "String::is_empty",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub done_by: String,
}

/// A step sent back by the Security team before the merge, or a sub-task by Security or
/// Tests (`Step::sent_back`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SentBack {
    /// Why, as that team said it (one line).
    pub reason: String,
    /// Who sent it back: an AI's name, or a person's.
    pub by: String,
    /// When (ms): with the step's id, names the veto (the inbox tells each once).
    pub at: u64,
    /// The team it went back to (`model::Team::id`; empty: a sub-task of no team).
    pub to: String,
    /// The team that sent it back (empty: Security, the only one that could before
    /// sub-tasks). Read with `SentBack::sender`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from: String,
}

/// Longest reason kept in `SentBack::reason`.
pub const SENT_BACK_MAX: usize = 300;

impl SentBack {
    /// As received from another copy: one line each, cut.
    fn cleaned(&self) -> SentBack {
        SentBack {
            reason: crate::richtext::one_line(&self.reason, SENT_BACK_MAX),
            by: crate::richtext::one_line(&self.by, 80),
            at: self.at,
            to: crate::richtext::one_line(&self.to, 80),
            from: crate::richtext::one_line(&self.from, 80),
        }
    }

    /// The id of the team that sent it back: Tests or Security.
    pub fn sender(&self) -> &'static str {
        if self.from == crate::teams::TESTS {
            crate::teams::TESTS
        } else {
            crate::teams::VETO
        }
    }

    /// The same in a sentence: « Renvoyée par la Sécurité ».
    pub fn sender_name(&self) -> &'static str {
        if self.sender() == crate::teams::TESTS {
            crate::tr!("les Tests", "Tests")
        } else {
            crate::tr!("la Sécurité", "Security")
        }
    }
}

/// How urgent a step is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum StepPriority {
    High,
    #[default]
    Normal,
    Low,
}

impl StepPriority {
    pub const ALL: [StepPriority; 3] = [StepPriority::High, StepPriority::Normal, StepPriority::Low];

    pub fn is_normal(&self) -> bool {
        *self == StepPriority::Normal
    }

    pub fn label(self) -> &'static str {
        match self {
            StepPriority::High => crate::tr!("Haute", "High"),
            StepPriority::Normal => crate::tr!("Normale", "Normal"),
            StepPriority::Low => crate::tr!("Basse", "Low"),
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        by_name(&Self::ALL, Self::label, s)
    }
}

/// Longest description of a step (characters): a long note of the person fits whole.
pub const DESCRIPTION_MAX: usize = 20_000;

/// Longest reason kept in `Step::blocked`.
const BLOCKED_MAX: usize = 300;

/// How an autonomous session sent on one step ended, for that step (`Project::end_step`).
#[derive(Debug, Clone, PartialEq)]
pub enum StepIssue {
    /// The AI said its mission, this step, is done.
    Finished,
    /// The AI can't go on, with why.
    Blocked(String),
    /// Stopped before either, with no restart planned.
    Interrupted,
}

/// `source` of a step typed by the person in the window.
pub const SOURCE_PERSON: &str = "moi";
/// `source` of a step an AI proposed in the window and the person accepted.
pub const SOURCE_ACCEPTED: &str = "IA";

impl Step {
    /// Added by the person (typed, or an AI proposal they accepted) or received from another
    /// member: not by an AI working through MCP (add_steps, whose default source is « ia »).
    pub fn by_person(&self) -> bool {
        self.received || self.source == SOURCE_PERSON || self.source == SOURCE_ACCEPTED
    }

    /// Someone other than the person `me` (a `ProjectMember::id`, empty: unknown) is
    /// responsible for the step: choosing its AI is theirs alone.
    pub fn ai_reserved_from(&self, me: &str) -> bool {
        !self.assignee.is_empty() && self.assignee != me
    }
}

/// A step's description as kept: trimmed, without control characters other than line
/// breaks and tabs, cut at `DESCRIPTION_MAX` characters.
pub(crate) fn clean_description(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(DESCRIPTION_MAX)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// « YYYY-MM-DD », a real day of the calendar.
pub fn is_day(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| t.get(r).and_then(|x| x.parse::<u32>().ok());
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1970..=9999).contains(&y) && (1..=days).contains(&d)
}

/// A step's branch as received: dropped unless git would accept the name.
fn received_branch(b: &str) -> String {
    let b = b.trim();
    if b.len() <= 200 && crate::git::valid_branch(b) {
        b.to_string()
    } else {
        String::new()
    }
}

/// Longest title of a step received from another computer.
pub const RECEIVED_STEP_MAX: usize = 300;

/// Longest id of a person (a step's responsible, a message's author) received from another
/// computer.
const RECEIVED_PERSON_MAX: usize = 200;

/// A person's id as received: dropped unless it could be a person's.
pub(crate) fn received_person(id: &str) -> String {
    let ok = id.len() <= RECEIVED_PERSON_MAX
        && !id.chars().any(char::is_control)
        && !id.starts_with(crate::space::AI_MEMBER_PREFIX);
    if ok { id.to_string() } else { String::new() }
}

/// Longest message of a team discussion received from another computer (characters).
pub const RECEIVED_CHAT_MAX: usize = 4000;
/// Longest name of its author.
pub const RECEIVED_AUTHOR_MAX: usize = 60;

/// Whether the merge of a shared project takes their copy of a step over ours: the most
/// recent edit wins, except when both copies hold a live reservation by two different
/// computers (two AIs took the step before seeing each other): then the earlier one wins on
/// both sides, and the other AI sees it lost at its next get_project_state.
fn takes_theirs(ours: &Step, theirs: &Step) -> bool {
    let now = now_ms();
    let live = |s: &Step| {
        s.status == StepStatus::Doing
            && !s.held_by.is_empty()
            && now < s.held_at.saturating_add(HOLD_MS)
    };
    if live(ours) && live(theirs) && ours.held_by != theirs.held_by {
        return theirs.hold_key() < ours.hold_key();
    }
    theirs.updated > ours.updated
}

/// How long an AI's reservation of a step lasts without news: past that, the AI is taken as
/// gone (stopped, computer off) and another may take the step.
pub const HOLD_MS: u64 = 3 * 3600 * 1000;

impl Step {
    /// It can be split into sub-tasks: not started nor finished, not a sub-task already, and
    /// not waiting for its merge or the choice of a mockup.
    pub fn can_split(&self) -> bool {
        self.status == StepStatus::Todo
            && self.group_id.is_none()
            && !self.awaiting_merge()
            && !self.awaiting_choice()
    }

    /// Reserved by an AI on another computer, and still within `HOLD_MS` at `now`.
    pub fn held_elsewhere(&self, me: &str, now: u64) -> bool {
        self.status == StepStatus::Doing
            && !self.held_by.is_empty()
            && self.held_by != me
            && now < self.held_at.saturating_add(HOLD_MS)
    }

    /// Entrusted by the person to an AI other than the one of session `me` (a `holder_id`:
    /// computer id, `#`, the AI's `Agent::holder`): that AI's, never this session's. None
    /// when `me` names no AI (a computer alone, a person): only autonomous sessions are
    /// kept off another AI's steps.
    pub fn entrusted_elsewhere(&self, me: &str) -> Option<crate::auto::Agent> {
        let (_, h) = me.split_once('#')?;
        self.agent.filter(|a| a.holder() != h)
    }

    /// Kept from a session of AI `holder` started by person `person` (`ProjectMember::id`;
    /// None: nobody's steps are kept from it): entrusted to another AI, or given to another
    /// member of the team. A step given to `person` stays theirs to send their AI on.
    pub fn kept_from(&self, holder: &str, person: Option<&str>) -> bool {
        self.entrusted_elsewhere(holder).is_some()
            || person.is_some_and(|p| self.ai_reserved_from(p))
            || (holder.contains('#') && (self.on_own_branch() || self.awaiting_merge()))
    }

    /// Its teams have finished (`teams::finish`): it waits for the
    /// merge on main, the manager's to make (a person, in the window), never an AI's.
    pub fn awaiting_merge(&self) -> bool {
        self.status != StepStatus::Done && self.team_id.as_deref() == Some(crate::teams::MERGE)
    }

    /// Done on a branch of its own (`branch`): only a session sent on this step alone
    /// takes it, never one on the whole project (an AI session, named by a `holder_id`
    /// with its AI after `#`, is kept from it by `kept_from`).
    pub fn on_own_branch(&self) -> bool {
        !self.branch.is_empty()
    }

    /// The same team, AI, model and priority as `other`.
    pub fn same_choices(&self, other: &Step) -> bool {
        self.team_id == other.team_id
            && self.finished_by == other.finished_by
            && self.agent == other.agent
            && self.model == other.model
            && self.priority == other.priority
    }

    /// Like `held_elsewhere`, but only for another *computer*: an AI of this computer
    /// (`holder_id` = computer id, then `#` and the AI's name) doesn't count.
    pub fn held_by_other_computer(&self, computer: &str, now: u64) -> bool {
        self.status == StepStatus::Doing
            && !self.held_by.is_empty()
            && self.held_by.split('#').next() != Some(computer)
            && now < self.held_at.saturating_add(HOLD_MS)
    }

    /// Order of two reservations of one step: the earlier wins, the computer id breaks a tie,
    /// so both copies of a shared project pick the same AI.
    fn hold_key(&self) -> (u64, &str) {
        (self.held_at, self.held_by.as_str())
    }
}

/// A conversation or coding session that worked on the project.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionRef {
    /// "claude-code", "codex", "gemini-cli", "claude-web", "chatgpt"…
    pub tool: String,
    /// The tool's own session id (used to resume it).
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// Where the session is kept (a JSONL file) or its web address.
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub started: u64,
    #[serde(default)]
    pub last_activity: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Project {
    /// The project's code folder (absolute path, `~` allowed). Sessions started in it or
    /// below it belong to the project.
    #[serde(default)]
    pub folder: String,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub status: ProjectStatus,
    /// What the person wants to obtain, in their words (the Objectif live block): where the
    /// maestro starts from. Shared like the state of play: from the copy edited last.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub goal: String,
    /// State of play, written by an AI (Markdown).
    #[serde(default)]
    pub summary: String,
    /// When the summary was last written, and by whom.
    #[serde(default)]
    pub summary_updated: u64,
    #[serde(default)]
    pub summary_by: String,
    /// The project's « Leçons » page, one of its own pages, found again even renamed (read
    /// with `Workspace::lessons_page`, which checks it is still there); empty: none yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lessons_page: String,
    /// How many later sessions gave again, word for word, a lesson of the « Leçons » page
    /// (by block id; absent: none). Lessons said differently are new blocks, found again as
    /// similar (`Workspace::recurring_lessons`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub lesson_repeats: std::collections::BTreeMap<String, u32>,
    /// The person's answers to « En faire un skill du projet ? » on a recurring lesson, kept
    /// on each of its blocks (by block id): a wording added later to the same lesson keeps
    /// the answer. Read with `lesson_skill`, given with `choose_lesson_skill`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub lesson_skills: std::collections::BTreeMap<String, LessonSkill>,
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub steps: Vec<Step>,
    /// The requests split into sub-tasks (`Step::group_id`). Not steps: they don't count in
    /// the progress and no session takes them. Shared like the steps.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub groups: Vec<TaskGroup>,
    /// Steps deleted, and when: a shared project's copies agree on them (a step deleted on
    /// one computer doesn't come back from another).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub deleted_steps: std::collections::BTreeMap<String, u64>,
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub sessions: Vec<SessionRef>,
    /// "Effacer l'historique": sessions whose last activity is before this are no longer
    /// shown with the project (their files are left alone; a resumed one comes back).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sessions_cleared: u64,
    /// Last thing that happened on the project (step, summary, session…).
    #[serde(default)]
    pub last_activity: u64,
    /// Lecture seule: the project and its pages can't be edited in the window (the AIs
    /// still update the state of play and the steps through MCP).
    #[serde(default)]
    pub read_only: bool,
    /// Shared with the team (collaboration): only shared projects leave this computer.
    #[serde(default)]
    pub shared: bool,
    /// Autonomous sessions may land their work on the main branch: at the end of a
    /// session, its copy is merged into main by itself (Orchestration page).
    #[serde(default)]
    pub commit_to_main: bool,
    /// The budget per session chosen on the Orchestration page (% of the 5-hour window):
    /// kept from one session to the next, and across restarts (None: the default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_limit: Option<f32>,
    /// Where the next session stops, in absolute % of the 5-hour window, as chosen on the
    /// Orchestration page (replaces `session_limit`, a share counted from the session's
    /// start, no longer asked); kept the same way (None: the default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_ceiling: Option<f32>,
    /// The other launch choices of the Orchestration page (commits, endless and its end
    /// conditions), kept the same way (None: the defaults).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub launch: Option<LaunchPrefs>,
    /// "Regard extérieur": a short outside view asked to an AI (Markdown), by whom, when.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub review: Option<Review>,
    /// Code project or not, forced by the person (None: detected from the folder, see
    /// `shows_git_card`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<bool>,
    /// The template it was made from (None: none, or made before this was kept).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub template: Option<crate::templates::Template>,
    /// « Veille automatique » (Veille · CVE card): the dependencies are checked once a day
    /// while Orchestra is open, and an important vulnerability not handled yet starts a fix
    /// session by itself. Decided on this computer only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cve_watch: bool,
    /// When the last check taken into account by the automatic watch was made (ms).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cve_seen: u64,
    /// The example project older Orchestras made for their tutorial: no longer made, still read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub example: bool,
    /// The members of the team space the project is in (`Workspace::attach_members`); empty
    /// elsewhere. Given by the space's server to each computer, never taken from a page.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub members: Vec<ProjectMember>,
    /// The modules turned on or off for this project, by `Module::key`; one without a choice
    /// follows its default (read and written with `has_module` and `set_module`). By name, so
    /// that a module of a newer version, in a shared project, is kept rather than refused.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub module_choices: std::collections::BTreeMap<String, bool>,
    /// The decisions noted on the project (architecture, convention, abandon), append-only.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub decisions: Vec<Decision>,
    /// The teams a step of the project went through, in order (`model::Team::id`), before
    /// sub-tasks had their own; empty: all the space's teams. No longer set nor followed: kept
    /// for the steps that went through them (`teams::went_through`) and for older versions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub team_route: Vec<String>,
    /// « Aperçu »: the app's address and the other addresses it may open. This computer's own:
    /// another member never chooses what opens here.
    #[serde(
        default,
        skip_serializing_if = "Preview::is_empty",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub preview: Preview,
    /// « Nouvelles tâches »: what the AI does with a task the person adds. This computer's
    /// own, like the launch choices: it decides when this person's AI is called.
    #[serde(
        default,
        skip_serializing_if = "NewTasks::is_ask",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub new_tasks: NewTasks,
    /// « Qui choisit les skills » (`skills::picker`), shared like the modules. None: nobody
    /// chose, or a copy that went through an older version; read with `skills_picked_by`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub skill_picker: Option<crate::skills::picker::Picker>,
}

/// What the AI does with a new task (`Project::new_tasks`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NewTasks {
    /// It finds the team; for a new feature, it only asks whether to debate it first, then
    /// adds its sub-tasks as it split them.
    Auto,
    /// It finds the team, and asks before splitting.
    #[default]
    Ask,
    /// No AI is called: the person picks the team, or none.
    Manual,
}

impl NewTasks {
    pub const ALL: [NewTasks; 3] = [NewTasks::Auto, NewTasks::Ask, NewTasks::Manual];

    fn is_ask(&self) -> bool {
        *self == NewTasks::Ask
    }
}

/// What « Aperçu » (src/browser.rs) knows of a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Preview {
    /// The address last opened by the person; empty: none yet.
    #[serde(default)]
    pub address: String,
    /// The sites declared by the person besides this computer (« https://demo.exemple.fr »).
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub sites: Vec<String>,
}

impl Preview {
    fn is_empty(&self) -> bool {
        self.address.is_empty() && self.sites.is_empty()
    }
}

/// A decision noted on a project: a short sentence and its reason, signed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Decision {
    /// Unique id, so that the copies of a shared project can be merged.
    pub id: String,
    /// The decision, in Markdown.
    #[serde(default)]
    pub text: String,
    /// The member's name.
    #[serde(default)]
    pub author: String,
    /// The AI's name and model.
    #[serde(default)]
    pub ai: String,
    /// When it was noted (ms).
    #[serde(default)]
    pub at: u64,
}

/// The person's answer to « En faire un skill du projet ? » on a recurring lesson.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LessonSkill {
    /// true: accepted (the skill is to be written for this project), false: refused (no
    /// longer proposed), None: asked again (an answer taken back).
    #[serde(default)]
    pub accepted: Option<bool>,
    /// When it was given (ms): between two copies of a shared project, the latest wins.
    #[serde(default)]
    pub at: u64,
}

impl Project {
    /// The person's answer on the recurring lesson made of `blocks` (its block ids): the
    /// latest one given on any of them. None: not answered (or taken back), to propose.
    pub fn lesson_skill(&self, blocks: &[String]) -> Option<bool> {
        blocks
            .iter()
            .filter_map(|id| self.lesson_skills.get(id))
            .max_by_key(|c| c.at)
            .and_then(|c| c.accepted)
    }

    /// Keep the person's answer (None: taken back, to propose again) on every block of a
    /// recurring lesson.
    pub fn choose_lesson_skill(&mut self, blocks: &[String], accepted: Option<bool>) {
        let at = now_ms();
        for id in blocks {
            self.lesson_skills
                .insert(id.clone(), LessonSkill { accepted, at });
        }
    }
}

/// A part of the project view that a project may do without.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Module {
    Git,
    Terminal,
    /// The autonomous sessions.
    Autonomous,
    Budget,
    Versions,
    /// The Crafting Apps' MCP servers in the autonomous sessions.
    Craft,
}

impl Module {
    pub const ALL: [Module; 6] = [
        Module::Git,
        Module::Terminal,
        Module::Autonomous,
        Module::Budget,
        Module::Versions,
        Module::Craft,
    ];

    /// Whether the module is on without a choice, in a project that is code or not. Git,
    /// Terminal and Versions come with code (a folder in a git repository, among others).
    /// Craft is for documents: off in a code project, whose sessions would pay for the
    /// tools of every server. The others are on for every project.
    fn on_by_default(self, is_code: impl FnOnce() -> bool) -> bool {
        match self {
            Module::Git | Module::Terminal | Module::Versions => is_code(),
            Module::Craft => !is_code(),
            Module::Autonomous | Module::Budget => true,
        }
    }

    /// The name the module is saved under: never to be changed.
    pub fn key(self) -> &'static str {
        match self {
            Module::Git => "git",
            Module::Terminal => "terminal",
            Module::Autonomous => "autonomous",
            Module::Budget => "budget",
            Module::Versions => "versions",
            Module::Craft => "craft",
        }
    }
}

impl Project {
    /// Whether `module` is on: the choice made for this project, else its default (see
    /// `Module::on_by_default`). When that depends on code or not, the folder is looked at.
    pub fn has_module(&self, module: Module) -> bool {
        match self.module_choices.get(module.key()) {
            Some(on) => *on,
            None => module.on_by_default(|| self.is_code()),
        }
    }

    /// Whether the project is treated as code: what the person forced, else detected from
    /// the folder (looked at again every few seconds: a `git init` shows by itself).
    pub fn is_code(&self) -> bool {
        self.code.unwrap_or_else(|| detected_code(&self.folder))
    }

    /// The modules that are on, in the order of `Module::ALL`.
    pub fn modules(&self) -> Vec<Module> {
        Module::ALL
            .into_iter()
            .filter(|m| self.has_module(*m))
            .collect()
    }

    /// Turn `module` on or off for this project (None: its default again).
    pub fn set_module(&mut self, module: Module, on: Option<bool>) {
        let before = self.module_choices.get(module.key()).copied();
        if before == on {
            return;
        }
        match on {
            Some(on) => self.module_choices.insert(module.key().to_string(), on),
            None => self.module_choices.remove(module.key()),
        };
        self.touch();
    }
}

/// A member of a project's team space, one work can be given to: a person, as its server
/// knows them, or one of the space's AIs (`SpaceAi::member`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProjectMember {
    /// A person: the public half of their key (identity.rs), the same on every team server.
    /// An AI: `space::AI_MEMBER_PREFIX` and its name.
    pub id: String,
    pub name: String,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub role: crate::team::Role,
    /// An AI: the agent it runs (`Ai::key`). Empty for a person.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ai: String,
}

/// How the next autonomous session of a project starts, as last chosen by the person.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LaunchPrefs {
    #[serde(default)]
    pub commits: bool,
    #[serde(default)]
    pub endless: bool,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub end: crate::model::EndConditions,
    /// The AI the sessions are started with (None: Claude Code).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub agent: Option<crate::auto::Agent>,
    /// The model the person imposed for this project's sessions (empty: Orchestra chooses
    /// the cheapest able to do the step). A step's own model wins over it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// The economy slider (Économe / Équilibré / Qualité); Balanced isn't written.
    #[serde(
        default,
        skip_serializing_if = "is_balanced",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub saving: crate::model::Saving,
    /// « IA : Automatique »: at each start Orchestra picks the AI (and its model) among those
    /// with room under their limits, the cheapest able to do the step; `agent` is then only
    /// the fallback. Choices kept before it existed read false: their AI stays theirs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_agent: bool,
    /// How freely the autonomous sessions may act: prudent (the default, never written) or
    /// auto. Like the rest of the launch choices, this computer's own: never shared.
    #[serde(
        default,
        skip_serializing_if = "SessionMode::is_careful",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub mode: SessionMode,
}

/// The permission mode of a project's autonomous sessions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionMode {
    /// « Prudent »: the AI edits the files of its copy by itself (Claude Code's
    /// `acceptEdits`), and may only run the commands of the allow lists.
    #[default]
    Careful,
    /// « Libre » (« Auto » before): the AI decides by itself what it runs, without allow lists.
    Auto,
}

impl SessionMode {
    pub fn is_careful(&self) -> bool {
        *self == SessionMode::Careful
    }

    pub fn label(self) -> &'static str {
        match self {
            SessionMode::Careful => crate::tr!("Prudent", "Careful"),
            SessionMode::Auto => crate::tr!("Libre", "Free"),
        }
    }
}

impl Project {
    /// The mode of the project's autonomous sessions, as chosen in its launch settings
    /// (prudent when never chosen).
    pub fn session_mode(&self) -> SessionMode {
        self.launch.as_ref().map(|l| l.mode).unwrap_or_default()
    }
}

fn is_balanced(s: &crate::model::Saving) -> bool {
    *s == crate::model::Saving::Balanced
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Review {
    pub text: String,
    pub by: String,
    pub at: u64,
}

/// A page as it may leave this computer: a project's page without what only this
/// computer knows (`Project::strip_local`); the others as they are.
pub fn shareable(p: &crate::model::Page) -> crate::model::Page {
    let mut p = p.clone();
    if let Some(x) = p.project.as_mut() {
        x.strip_local();
    }
    p
}

impl Project {
    /// Remove what only this computer decides or knows: the code folder (a path of this
    /// computer, with its user name), « sur main », the launch choices and the AI sessions
    /// (their files and commands). Done before a shared project leaves this computer, and
    /// on a project received new here.
    pub fn strip_local(&mut self) {
        self.folder.clear();
        self.commit_to_main = false;
        self.session_limit = None;
        self.session_ceiling = None;
        self.launch = None;
        for s in &mut self.steps {
            s.model.clear();
            s.agent = None;
            s.skills = None;
        }
        for plan in self.groups.iter_mut().filter_map(|g| g.plan.as_mut()) {
            plan.subtasks.iter_mut().for_each(|s| s.skills = None);
        }
        self.sessions.clear();
        self.sessions_cleared = 0;
        self.cve_watch = false;
        self.cve_seen = 0;
        self.members.clear();
        self.preview = Preview::default();
        self.new_tasks = NewTasks::default();
    }

    /// A project received from another person, with what only this computer decides put
    /// back: `ours` is our copy before the merge (None for a project new here).
    ///
    /// - the code folder: theirs would make our AIs work in a folder of their choosing;
    /// - « sur main »: lets a session merge its work into main by itself;
    /// - the AI sessions (files and commands of their computer), read only.
    ///
    /// The steps are shared, but merged rather than taken (`merge_steps`): ours stay, theirs
    /// come in marked as received. A project new here takes its steps that way too.
    pub fn keep_local(&mut self, ours: Option<&Project>) {
        match ours {
            Some(o) => {
                self.folder = o.folder.clone();
                self.steps = o.steps.clone();
                self.deleted_steps = o.deleted_steps.clone();
                self.groups = o.groups.clone();
                self.commit_to_main = o.commit_to_main;
                self.session_limit = o.session_limit;
                self.session_ceiling = o.session_ceiling;
                self.launch = o.launch.clone();
                self.read_only = o.read_only;
                self.sessions = o.sessions.clone();
                self.sessions_cleared = o.sessions_cleared;
                self.cve_watch = o.cve_watch;
                self.cve_seen = o.cve_seen;
                self.members = o.members.clone();
                self.preview = o.preview.clone();
                self.new_tasks = o.new_tasks;
                // Never changes; theirs lacks it when it went through an older version.
                self.template = o.template.or(self.template);
                self.skill_picker = self.skill_picker.or(o.skill_picker);
                // Each copy counts its own sessions: the most either saw.
                for (id, n) in &o.lesson_repeats {
                    let e = self.lesson_repeats.entry(id.clone()).or_default();
                    *e = (*e).max(*n);
                }
                // The latest answer on each lesson, whichever computer gave it.
                for (id, c) in &o.lesson_skills {
                    match self.lesson_skills.get(id) {
                        Some(theirs) if theirs.at > c.at => {}
                        _ => {
                            self.lesson_skills.insert(id.clone(), *c);
                        }
                    }
                }
                // Append-only: ours and theirs are united, none lost nor doubled.
                let theirs = std::mem::take(&mut self.decisions);
                self.decisions = o.decisions.clone();
                self.merge_decisions(&theirs);
            }
            None => {
                self.merge_decisions(&[]);
                let theirs = std::mem::take(&mut self.steps);
                let tombs = std::mem::take(&mut self.deleted_steps);
                self.strip_local();
                self.merge_steps(&theirs, &tombs);
                let groups = std::mem::take(&mut self.groups);
                self.merge_groups(&groups, true);
            }
        }
    }

    /// Bring another copy's decisions into ours: append-only, united by id (the one already
    /// here is kept, never edited), those without an id dropped, sorted by date. Returns
    /// true when ours changed.
    pub fn merge_decisions(&mut self, theirs: &[Decision]) -> bool {
        let before = self.decisions.clone();
        let mut seen = std::collections::BTreeSet::new();
        self.decisions
            .retain(|d| !d.id.trim().is_empty() && seen.insert(d.id.clone()));
        for t in theirs {
            if !t.id.trim().is_empty() && seen.insert(t.id.clone()) {
                self.decisions.push(t.clone());
            }
        }
        self.decisions.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
        self.decisions != before
    }

    /// Bring another copy's steps into ours, by step id: each step keeps its most recent
    /// edit, steps new on their side come in, steps deleted on either side stay deleted.
    /// What comes in is cleaned (one line, `RECEIVED_STEP_MAX` characters at most) and
    /// marked `received`; a step already here keeps its own mark. Returns true when ours
    /// changed.
    pub fn merge_steps(
        &mut self,
        theirs: &[Step],
        their_deleted: &std::collections::BTreeMap<String, u64>,
    ) -> bool {
        let mut changed = false;
        let open = self.open_subtasks();
        for (id, t) in their_deleted {
            let e = self.deleted_steps.entry(id.clone()).or_insert(*t);
            if *t > *e {
                *e = *t;
            }
        }
        let clean = |s: &Step| crate::richtext::step_title(&s.title, RECEIVED_STEP_MAX);
        for ts in theirs {
            if ts.id.trim().is_empty() || clean(ts).is_empty() {
                continue;
            }
            match self.steps.iter_mut().find(|s| s.id == ts.id) {
                Some(s) if takes_theirs(s, ts) => {
                    (s.done_at, s.done_by) = Step::received_end(ts, Some(s));
                    s.title = clean(ts);
                    s.status = ts.status;
                    s.updated = ts.updated;
                    s.held_by = ts.held_by.clone();
                    s.held_at = ts.held_at;
                    let who = received_person(&ts.assignee);
                    // A new responsible person: the AI chosen here before no longer holds.
                    if who != s.assignee && !who.is_empty() {
                        s.agent = None;
                        s.model.clear();
                    }
                    s.assignee = who;
                    s.blocked = crate::richtext::one_line(&ts.blocked, BLOCKED_MAX);
                    s.description = clean_description(&ts.description);
                    s.branch = received_branch(&ts.branch);
                    s.priority = ts.priority;
                    s.due = if is_day(&ts.due) { ts.due.clone() } else { String::new() };
                    s.tier = ts.tier;
                    s.team_id = ts.team_id.clone();
                    s.sent_back = ts.sent_back.as_ref().map(SentBack::cleaned);
                    s.group_id = ts.group_id.clone();
                    s.after = ts.after.clone();
                    s.finished_by = ts.finished_by.clone();
                    s.mockups = ts.mockups.as_ref().map(StepMockups::cleaned);
                    s.compared = compared::cleaned(&ts.compared);
                    s.images = ts.images.cleaned();
                    s.clean_links();
                    changed = true;
                }
                Some(_) => {}
                None => {
                    let mut s = ts.clone();
                    (s.done_at, s.done_by) = Step::received_end(ts, None);
                    s.title = clean(ts);
                    s.received = true;
                    s.assignee = received_person(&ts.assignee);
                    s.blocked = crate::richtext::one_line(&ts.blocked, BLOCKED_MAX);
                    s.description = clean_description(&ts.description);
                    s.branch = received_branch(&ts.branch);
                    s.sent_back = ts.sent_back.as_ref().map(SentBack::cleaned);
                    s.mockups = ts.mockups.as_ref().map(StepMockups::cleaned);
                    s.compared = compared::cleaned(&ts.compared);
                    s.images = ts.images.cleaned();
                    s.clean_links();
                    if !is_day(&s.due) {
                        s.due.clear();
                    }
                    // Decided on each computer: another's AIs, models and skills aren't ours.
                    s.model.clear();
                    s.agent = None;
                    s.skills = None;
                    self.steps.push(s);
                    changed = true;
                }
            }
        }
        let before = self.steps.len();
        self.drop_deleted_steps();
        self.settle_groups(&open);
        changed | (before != self.steps.len())
    }

    /// Bring in what was written on this computer's own disk meanwhile (an AI through MCP,
    /// another window). Unlike `keep_local` + `merge_steps`, made for copies coming from other
    /// people, nothing is cleaned, shortened or marked `received`, and it counts whether the
    /// project is shared or not. `self` is the copy edited last; `ours` is the window's.
    /// Steps: the most recent edit of each wins, new ones come in, deleted ones stay deleted.
    /// Decisions and sessions are united; the state of play is the latest written.
    pub fn merge_disk(&mut self, ours: Option<&Project>, disk: &Project) {
        if let Some(o) = ours {
            self.keep_local(Some(o));
            if o.summary_updated > self.summary_updated {
                self.summary = o.summary.clone();
                self.summary_updated = o.summary_updated;
                self.summary_by = o.summary_by.clone();
            }
        }
        if disk.summary_updated > self.summary_updated {
            self.summary = disk.summary.clone();
            self.summary_updated = disk.summary_updated;
            self.summary_by = disk.summary_by.clone();
        }
        self.skill_picker = self.skill_picker.or(disk.skill_picker);
        let open = self.open_subtasks();
        for (id, t) in &disk.deleted_steps {
            let e = self.deleted_steps.entry(id.clone()).or_insert(*t);
            *e = (*e).max(*t);
        }
        for ds in &disk.steps {
            if ds.id.trim().is_empty() {
                continue;
            }
            match self.steps.iter_mut().find(|s| s.id == ds.id) {
                Some(s) => {
                    if takes_theirs(s, ds) {
                        let ours = std::mem::replace(s, ds.clone()).skills;
                        // Only the person, in the window, chooses skills by hand or leaves them
                        // to the AI again: a session taking the step meanwhile doesn't undo it.
                        let by_hand = |k: &crate::skills::assign::TaskSkills| k.by_person();
                        if ours.as_ref().is_some_and(by_hand) || s.skills.as_ref().is_some_and(by_hand) {
                            s.skills = ours;
                        }
                    }
                }
                None => self.steps.push(ds.clone()),
            }
        }
        self.drop_deleted_steps();
        self.merge_groups(&disk.groups, false);
        self.settle_groups(&open);
        self.merge_decisions(&disk.decisions);
        for d in &disk.sessions {
            match self
                .sessions
                .iter_mut()
                .find(|s| s.tool == d.tool && s.id == d.id)
            {
                Some(s) => {
                    if d.last_activity > s.last_activity {
                        *s = d.clone();
                    }
                }
                None => self.sessions.push(d.clone()),
            }
        }
        self.sessions_cleared = self.sessions_cleared.max(disk.sessions_cleared);
        self.last_activity = self.last_activity.max(disk.last_activity);
    }

    /// Delete one step, remembered so that a shared copy doesn't bring it back. The
    /// sub-tasks that waited for it wait for what it waited for.
    pub fn remove_step(&mut self, id: &str) -> bool {
        let Some(i) = self.steps.iter().position(|s| s.id == id) else {
            return false;
        };
        let gone = self.steps.remove(i);
        let t = now_ms();
        self.deleted_steps.insert(id.to_string(), t);
        self.pass_on_wait(&gone, Some(t));
        self.touch();
        true
    }

    /// Put back `step`, removed by `remove_step` when it was at `index`, as it was. Returns
    /// its id: the other copies of a shared project keep it deleted, so there it comes back as
    /// a new one.
    pub fn put_back_step(&mut self, mut step: Step, index: usize) -> String {
        if self.shared {
            step.id = new_id();
        } else {
            self.deleted_steps.remove(&step.id);
        }
        step.mark_edited();
        let id = step.id.clone();
        if !self.steps.iter().any(|s| s.id == id) {
            self.steps.insert(index.min(self.steps.len()), step);
        }
        self.touch();
        id
    }

    pub fn new(folder: impl Into<String>) -> Self {
        Project {
            folder: folder.into(),
            status: ProjectStatus::Active,
            last_activity: now_ms(),
            ..Default::default()
        }
    }

    pub fn touch(&mut self) {
        self.last_activity = now_ms();
    }

    /// Notes a decision, signed. Only ever appends: no existing decision is touched.
    pub fn add_decision(&mut self, text: &str, author: &str, ai: &str, at: u64) -> String {
        let d = Decision {
            id: new_id(),
            text: text.to_string(),
            author: author.to_string(),
            ai: ai.to_string(),
            at,
        };
        let id = d.id.clone();
        self.decisions.push(d);
        self.touch();
        id
    }

    pub fn add_step(&mut self, title: &str, source: &str) -> String {
        let t = now_ms();
        let s = Step {
            id: new_id(),
            title: crate::richtext::step_title(title, STEP_MAX),
            status: StepStatus::Todo,
            source: source.to_string(),
            created: t,
            updated: t,
            received: false,
            held_by: String::new(),
            held_at: 0,
            model: String::new(),
            agent: None,
            assignee: String::new(),
            blocked: String::new(),
            description: String::new(),
            branch: String::new(),
            priority: StepPriority::Normal,
            due: String::new(),
            tier: None,
            team_id: None,
            sent_back: None,
            group_id: None,
            after: Vec::new(),
            finished_by: None,
            mockups: None,
            compared: Vec::new(),
            images: StepImages::default(),
            skills: None,
            done_at: 0,
            done_by: String::new(),
        };
        let id = s.id.clone();
        self.steps.push(s);
        self.touch();
        id
    }

    pub fn set_step_status(&mut self, id: &str, status: StepStatus) -> bool {
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.status != status {
            s.done_by = if status == StepStatus::Done { s.finisher() } else { String::new() };
            s.status = status;
            s.blocked.clear();
            s.updated = now_ms();
            s.done_at = if status == StepStatus::Done { s.updated } else { 0 };
            self.last_activity = s.updated;
            if status != StepStatus::Doing {
                s.held_by.clear();
                s.held_at = 0;
            }
        }
        true
    }

    /// Impose `model` for step `id` (empty: Orchestra chooses again). False: no such step.
    pub fn set_step_model(&mut self, id: &str, model: &str) -> bool {
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        let model = model.trim();
        if s.model != model {
            s.model = model.to_string();
            self.touch();
        }
        true
    }

    /// Assign `agent` to step `id` (None: the project's AI again). False: no such step.
    pub fn set_step_agent(&mut self, id: &str, agent: Option<crate::auto::Agent>) -> bool {
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.agent != agent {
            s.agent = agent;
            self.touch();
        }
        true
    }

    /// Keep `skills` as those of step `id` (None: not chosen). On this computer only: not an
    /// edit for the other copies. False: no such step.
    pub fn set_step_skills(
        &mut self,
        id: &str,
        skills: Option<crate::skills::assign::TaskSkills>,
    ) -> bool {
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        s.skills = skills;
        true
    }

    /// The role of the person `me` (their key) in the project's space. Outside a team space
    /// nobody else is there: they are its manager. In one, a person its server doesn't list
    /// is a plain member.
    pub fn role_of(&self, me: &str) -> crate::team::Role {
        let mut people = self.members.iter().filter(|m| m.ai.is_empty()).peekable();
        if people.peek().is_none() {
            return crate::team::Role::Admin;
        }
        people.find(|m| m.id == me).map(|m| m.role).unwrap_or_default()
    }

    /// Make the person `member` responsible for step `id` (empty: nobody). An edit of the
    /// step, so the other copies of a shared project take it. False: no such step, or
    /// `member` isn't a person among the project's members.
    pub fn set_step_assignee(&mut self, id: &str, member: &str) -> bool {
        let person = |m: &ProjectMember| m.id == member && m.ai.is_empty();
        if !member.is_empty() && !self.members.iter().any(person) {
            return false;
        }
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.assignee != member {
            s.assignee = member.to_string();
            s.mark_edited();
            self.last_activity = s.updated;
        }
        true
    }

    /// Rewrite the title of step `id`. An edit of the step, so the other copies of a shared
    /// project take it. False: no such step, or an empty title (nothing changes).
    pub fn set_step_title(&mut self, id: &str, title: &str) -> bool {
        let title = title.trim();
        if title.is_empty() {
            return false;
        }
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.title != title {
            s.title = title.to_string();
            s.mark_edited();
            self.last_activity = s.updated;
        }
        true
    }

    /// Rewrite the description of step `id` (empty: none). Shared like the title. False:
    /// no such step.
    pub fn set_step_description(&mut self, id: &str, text: &str) -> bool {
        let text = clean_description(text);
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.description != text {
            s.description = text;
            s.mark_edited();
            self.last_activity = s.updated;
        }
        true
    }

    /// Do step `id` on `branch` (empty: the folder's own). False: no such step, or not a
    /// name git accepts.
    pub fn set_step_branch(&mut self, id: &str, branch: &str) -> bool {
        let branch = branch.trim();
        if !branch.is_empty() && !crate::git::valid_branch(branch) {
            return false;
        }
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.branch != branch {
            s.branch = branch.to_string();
            s.mark_edited();
            self.last_activity = s.updated;
        }
        true
    }

    /// Set how urgent step `id` is. False: no such step.
    pub fn set_step_priority(&mut self, id: &str, priority: StepPriority) -> bool {
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.priority != priority {
            s.priority = priority;
            s.mark_edited();
            self.last_activity = s.updated;
        }
        true
    }

    /// Set the day step `id` is due, « YYYY-MM-DD » (empty: no date). False: no such step,
    /// or not such a date.
    pub fn set_step_due(&mut self, id: &str, due: &str) -> bool {
        let due = due.trim().to_string();
        if !due.is_empty() && !is_day(&due) {
            return false;
        }
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.due != due {
            s.due = due;
            s.mark_edited();
            self.last_activity = s.updated;
        }
        true
    }

    /// Put step `id` in team `team` (None or empty: no team). Shared like the assignee.
    /// False: no such step.
    pub fn set_step_team(&mut self, id: &str, team: Option<&str>) -> bool {
        let team = team.map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.team_id != team {
            s.team_id = team;
            s.finished_by = None;
            if s.status != StepStatus::Done {
                s.done_by.clear();
            }
            s.mark_edited();
            self.last_activity = s.updated;
        }
        true
    }

    /// Undo a change of team, AI or priority: step `was.id`, still as the change `left` it,
    /// gets back what `was` says of them. False: it is gone or was changed again, and stays as
    /// it is.
    pub fn put_back_choices(&mut self, was: &Step, left: &Step) -> bool {
        let same = |s: &&mut Step| s.id == was.id && s.same_choices(left);
        let Some(s) = self.steps.iter_mut().find(same) else {
            return false;
        };
        // The AI and its model stay on this computer: not an edit for the other copies.
        if s.team_id != was.team_id || s.priority != was.priority {
            s.mark_edited();
        }
        s.team_id = was.team_id.clone();
        s.finished_by = was.finished_by.clone();
        s.agent = was.agent;
        s.model = was.model.clone();
        s.priority = was.priority;
        self.touch();
        true
    }

    /// The Security team's veto on step `id` (None: lifted). Shared like the team. False:
    /// no such step.
    pub fn set_step_sent_back(&mut self, id: &str, back: Option<SentBack>) -> bool {
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if s.sent_back != back {
            s.sent_back = back;
            s.mark_edited();
            self.last_activity = s.updated;
        }
        true
    }

    /// Forget the AI and model chosen on this computer for step `id` when someone other
    /// than the person `me` is responsible for it (`Step::ai_reserved_from`), so that no
    /// session here follows a choice that isn't ours to make.
    pub fn drop_reserved_ai(&mut self, id: &str, me: &str) {
        if self.steps.iter().any(|s| s.id == id && s.ai_reserved_from(me)) {
            self.set_step_agent(id, None);
            self.set_step_model(id, "");
        }
    }

    /// An AI of computer `me` takes step `id`: « doing », reserved for `me`. Refused while an
    /// AI of another computer holds it (see `Step::held_elsewhere`); taking it again renews
    /// the reservation. Err holds who has it, for the AI.
    /// Refused too when the step is entrusted to another AI than `me`'s, or is a sub-task
    /// that waits for others (`waiting_on`).
    pub fn claim_step(&mut self, id: &str, me: &str) -> Result<(), String> {
        self.claim(id, me, false)
    }

    /// `claim_step` by a session started by person `person`: refused too for a step given
    /// to another member.
    pub fn claim_step_as(&mut self, id: &str, me: &str, person: Option<&str>) -> Result<(), String> {
        if let Some(s) = self.steps.iter().find(|s| s.id == id)
            && s.status != StepStatus::Done
            && person.is_some_and(|p| s.ai_reserved_from(p))
        {
            return Err(crate::trf!(
                "l'étape « {} » est donnée à un autre membre de l'équipe : ne la fais pas, prends une autre étape ouverte",
                "the step « {} » is given to another member of the team: don't do it, take another open step",
                s.title
            ));
        }
        self.claim(id, me, false)
    }

    /// `claim_step`; `sent`: the person sent this session on that very step, which takes it
    /// whatever AI it is entrusted to.
    fn claim(&mut self, id: &str, me: &str, sent: bool) -> Result<(), String> {
        let now = now_ms();
        if let Some(s) = self.steps.iter().find(|s| s.id == id)
            && let Some(before) = self.waiting_titles(s)
        {
            return Err(crate::trf!(
                "l'étape « {} » attend {before} : ne la fais pas, prends une autre étape ouverte",
                "the step « {} » waits for {before}: don't do it, take another open step",
                s.title
            ));
        }
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return Err(format!("no step {id}"));
        };
        if let Some(a) = s.entrusted_elsewhere(me).filter(|_| !sent) {
            return Err(crate::trf!(
                "l'étape « {} » est confiée à {} par la personne : ne la fais pas, prends une autre étape ouverte",
                "the step « {} » is entrusted to {} by the person: don't do it, take another open step",
                s.title,
                a.label()
            ));
        }
        if s.awaiting_merge() {
            return Err(crate::trf!(
                "l'étape « {} » attend la fusion sur main, réservée au manager : ne la fais pas, prends une autre étape ouverte",
                "the step « {} » waits for the merge on main, which is the manager's: don't do it, take another open step",
                s.title
            ));
        }
        if s.awaiting_choice() {
            return Err(crate::trf!(
                "l'étape « {} » attend que la personne choisisse une maquette : ne la fais pas, prends une autre étape ouverte",
                "the step « {} » waits for the person to choose a mockup: don't do it, take another open step",
                s.title
            ));
        }
        if s.held_elsewhere(me, now) {
            let mins = (now - s.held_at) / 60_000;
            return Err(crate::trf!(
                "l'étape « {} » est déjà en cours, réservée il y a {mins} min par une IA d'un autre ordinateur du projet partagé : ne la fais pas, prends une autre étape ouverte",
                "the step « {} » is already in progress, reserved {mins} min ago by an AI on another computer of the shared project: don't do it, take another open step",
                s.title
            ));
        }
        s.status = StepStatus::Doing;
        s.done_at = 0;
        s.done_by.clear();
        s.blocked.clear();
        s.held_by = me.to_string();
        s.held_at = now;
        s.updated = now;
        self.last_activity = now;
        Ok(())
    }

    /// The state of play. Any AI's Markdown is cleaned (see richtext.rs) and kept short.
    pub fn set_summary(&mut self, text: &str, by: &str) {
        self.summary = crate::richtext::clean(text, SUMMARY_MAX);
        self.summary_by = by.to_string();
        self.summary_updated = now_ms();
        self.last_activity = self.summary_updated;
    }

    /// Steps added since the state of play was written (0 while none is written).
    pub fn steps_since_summary(&self) -> usize {
        if self.summary.trim().is_empty() || self.summary_updated == 0 {
            return 0;
        }
        self.steps
            .iter()
            .filter(|s| s.created > self.summary_updated)
            .count()
    }

    /// The line saying the state of play is out of date, if steps were added since.
    pub fn stale_summary_note(&self) -> Option<String> {
        match self.steps_since_summary() {
            0 => None,
            1 => Some(
                crate::tr!(
                    "Peut-être périmé : 1 étape ajoutée depuis son écriture.",
                    "May be out of date: 1 step added since it was written."
                )
                .to_string(),
            ),
            n => Some(crate::trf!(
                "Peut-être périmé : {n} étapes ajoutées depuis son écriture.",
                "May be out of date: {n} steps added since it was written."
            )),
        }
    }

    /// (done, total)
    /// Whether a session last active at `last_activity` still shows with the project.
    pub fn session_shown(&self, last_activity: u64) -> bool {
        last_activity > self.sessions_cleared
    }

    /// Move step `id` just before step `before`, or, with None, just after the last step not
    /// yet done (the end of the open list, as shown). False when nothing moved.
    pub fn move_step(&mut self, id: &str, before: Option<&str>) -> bool {
        if before == Some(id) {
            return false;
        }
        let Some(from) = self.steps.iter().position(|s| s.id == id) else {
            return false;
        };
        if before.is_some_and(|b| !self.steps.iter().any(|s| s.id == b)) {
            return false;
        }
        let old: Vec<String> = self.steps.iter().map(|s| s.id.clone()).collect();
        let s = self.steps.remove(from);
        let to = match before {
            Some(b) => self
                .steps
                .iter()
                .position(|s| s.id == b)
                .unwrap_or(self.steps.len()),
            None => self
                .steps
                .iter()
                .rposition(|s| s.status != StepStatus::Done)
                .map_or(0, |i| i + 1),
        };
        self.steps.insert(to, s);
        let moved = self
            .steps
            .iter()
            .map(|s| s.id.as_str())
            .ne(old.iter().map(String::as_str));
        if moved {
            self.touch();
        }
        moved
    }

    /// Put the steps `ids` in that order, in the places they already take: the other
    /// steps don't move. False when nothing moved.
    pub fn reorder_steps(&mut self, ids: &[String]) -> bool {
        let slots: Vec<usize> = (0..self.steps.len())
            .filter(|&i| ids.contains(&self.steps[i].id))
            .collect();
        let wanted: Vec<Step> = ids
            .iter()
            .filter_map(|id| self.steps.iter().find(|s| s.id == *id).cloned())
            .collect();
        // An unknown or repeated id: nothing is touched.
        if wanted.len() != ids.len() || slots.len() != ids.len() {
            return false;
        }
        let moved = slots.iter().zip(&wanted).any(|(&i, s)| self.steps[i].id != s.id);
        if moved {
            for (i, s) in slots.into_iter().zip(wanted) {
                self.steps[i] = s;
            }
            self.touch();
        }
        moved
    }

    pub fn progress(&self) -> (usize, usize) {
        (
            self.steps
                .iter()
                .filter(|s| s.status == StepStatus::Done)
                .count(),
            self.steps.len(),
        )
    }

    /// The step in progress, else the first one still to do.
    #[cfg(test)]
    pub fn next_step(&self) -> Option<&Step> {
        self.next_step_for("", 0)
    }

    /// The next step for an AI of computer `me` at `now`: those reserved by another
    /// computer's AI, those entrusted to another AI than `me`'s, and the sub-tasks that wait
    /// for others (`waiting_on`), are skipped.
    pub fn next_step_for(&self, me: &str, now: u64) -> Option<&Step> {
        self.next_step_as(me, None, now)
    }

    /// `next_step_for` a session started by person `person` (a `ProjectMember::id`): the
    /// steps given to another member are skipped too (see `Step::kept_from`).
    pub fn next_step_as(&self, me: &str, person: Option<&str>, now: u64) -> Option<&Step> {
        let free = |s: &&Step| {
            (me.is_empty() || (!s.held_elsewhere(me, now) && !s.kept_from(me, person)))
                && !s.awaiting_choice()
                && self.waiting_on(s).is_empty()
        };
        self.steps
            .iter()
            .filter(free)
            .find(|s| s.status == StepStatus::Doing)
            .or_else(|| {
                self.steps
                    .iter()
                    .filter(free)
                    .find(|s| s.status == StepStatus::Todo)
            })
    }

    /// What « Lancer une IA » finds to do: the open steps grouped by the AI they are
    /// entrusted to (None: free, « N'importe quelle IA »), in the order each group first
    /// comes. Those an AI of another computer than `computer` holds are left out.
    /// Those given to a member other than `person` are left out too, like the sub-tasks that
    /// wait for others: no session takes them.
    pub fn launch_plan(&self, computer: &str, person: &str, now: u64) -> Vec<(Option<crate::auto::Agent>, usize)> {
        let mut plan: Vec<(Option<crate::auto::Agent>, usize)> = Vec::new();
        for s in self.steps.iter().filter(|s| {
            s.status != StepStatus::Done
                && !s.held_by_other_computer(computer, now)
                && !s.ai_reserved_from(person)
                && !s.on_own_branch()
                && !s.awaiting_merge()
                && !s.awaiting_choice()
                && self.waiting_on(s).is_empty()
        }) {
            match plan.iter_mut().find(|(a, _)| *a == s.agent) {
                Some((_, n)) => *n += 1,
                None => plan.push((s.agent, 1)),
            }
        }
        plan
    }

    /// The AI that should run the next step: the one assigned to it, else `default`.
    pub fn agent_for_next(&self, default: crate::auto::Agent, me: &str, now: u64) -> crate::auto::Agent {
        self.next_step_for(me, now).and_then(|s| s.agent).unwrap_or(default)
    }

    /// The project as a session sent on step `id` alone sees it: that step and no other, so
    /// that what is read from the next step (AI, model, difficulty) is read from it. None:
    /// no such step, or not one an AI of computer `computer` can take at `now` (finished,
    /// reserved by another computer's AI, waiting for the merge or for other sub-tasks). A
    /// reservation by an AI of this computer doesn't count: starting a session on the step
    /// takes it over (`start_step`).
    pub fn focused_on(&self, id: &str, computer: &str, now: u64) -> Option<Project> {
        let mut p = self.clone();
        p.steps.retain(|s| {
            s.id == id
                && s.status != StepStatus::Done
                && !s.awaiting_merge()
                && !s.awaiting_choice()
                && self.waiting_on(s).is_empty()
                && !s.held_by_other_computer(computer, now)
        });
        for s in &mut p.steps {
            s.held_by.clear();
        }
        (!p.steps.is_empty()).then_some(p)
    }

    /// A session on step `id` alone starts: the step is « doing », reserved for `holder`, even
    /// if another AI of the same computer held it (the person, or the restart of its own
    /// session, sends this one on it). False: no such step, or `focused_on` refuses it.
    pub fn start_step(&mut self, id: &str, holder: &str) -> bool {
        let computer = holder.split('#').next().unwrap_or_default();
        if self.focused_on(id, computer, now_ms()).is_none() {
            return false;
        }
        if let Some(s) = self.steps.iter_mut().find(|s| s.id == id) {
            s.held_by.clear();
        }
        self.claim(id, holder, true).is_ok()
    }

    /// The session on step `id` alone, reserved for `holder`, ended on `issue`: the step
    /// is finished, blocked (back to « to do », with why) or, interrupted, released. A step
    /// already finished or that another computer's AI holds is left alone; so is one no
    /// longer « doing » (the person or the AI moved it), unless the AI says it is blocked.
    /// An interrupted session releases only its own reservation. Returns true when the
    /// step changed.
    pub fn end_step(&mut self, id: &str, holder: &str, issue: &StepIssue) -> bool {
        let computer = holder.split('#').next().unwrap_or_default();
        let Some(s) = self.steps.iter().find(|s| s.id == id) else {
            return false;
        };
        if s.status == StepStatus::Done
            || s.awaiting_choice()
            || s.held_by_other_computer(computer, now_ms())
        {
            return false;
        }
        let doing = s.status == StepStatus::Doing;
        let ours = s.held_by == holder;
        match issue {
            StepIssue::Finished => doing && self.finish_step(id),
            StepIssue::Interrupted => {
                doing && ours && self.set_step_status(id, StepStatus::Todo)
            }
            StepIssue::Blocked(why) => {
                self.set_step_status(id, StepStatus::Todo);
                let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
                    return false;
                };
                s.blocked = crate::richtext::one_line(why, BLOCKED_MAX);
                s.mark_edited();
                self.last_activity = s.updated;
                true
            }
        }
    }

    /// Add a session, or refresh it if already known (same tool and id).
    pub fn link_session(&mut self, mut s: SessionRef) {
        s.title = crate::richtext::one_line(&s.title, 120);
        match self
            .sessions
            .iter_mut()
            .find(|x| x.tool == s.tool && x.id == s.id)
        {
            Some(old) => {
                if !s.title.is_empty() {
                    old.title = s.title;
                }
                if !s.location.is_empty() {
                    old.location = s.location;
                }
                old.started = if old.started == 0 {
                    s.started
                } else {
                    old.started.min(s.started.max(1))
                };
                old.last_activity = old.last_activity.max(s.last_activity);
            }
            None => self.sessions.push(s),
        }
        self.sessions
            .sort_by_key(|s| std::cmp::Reverse(s.last_activity));
        let latest = self.sessions.first().map(|s| s.last_activity).unwrap_or(0);
        self.last_activity = self.last_activity.max(latest);
    }
}

/// `~/x` → home/x; removes `.` and `..` and trailing slashes, without touching the disk.
pub fn normalize_folder(folder: &str) -> PathBuf {
    let f = folder.trim();
    let raw = match f.strip_prefix("~") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => dirs::home_dir()
            .unwrap_or_default()
            .join(rest.trim_start_matches('/')),
        _ => PathBuf::from(f),
    };
    let mut out = PathBuf::new();
    for c in raw.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Files whose presence at the root of a folder marks a code project.
const CODE_MARKERS: &[&str] = &[
    ".git",
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "setup.py",
    "requirements.txt",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Gemfile",
    "composer.json",
    "Makefile",
    "CMakeLists.txt",
    "Package.swift",
    "pubspec.yaml",
    "mix.exs",
    "deno.json",
    "tsconfig.json",
    "Dockerfile",
];

/// Whether a project with this folder gets the git (Versions) card: code projects, and
/// projects without a usable folder yet (the card then asks for one). A folder of documents,
/// school work or paperwork doesn't.
pub fn shows_git_card(folder: &str) -> bool {
    let folder = folder.trim();
    if folder.is_empty() {
        return true;
    }
    let dir = normalize_folder(folder);
    !dir.is_dir() || is_code_folder(&dir)
}

/// Whether a project is treated as code: what the person forced, else detected.
pub fn code_kind(folder: &str, forced: Option<bool>) -> bool {
    forced.unwrap_or_else(|| shows_git_card(folder))
}

/// `shows_git_card`, remembered for a few seconds per folder: asked at every frame, and it
/// reads the disk.
pub fn detected_code(folder: &str) -> bool {
    type Seen = std::collections::HashMap<String, (Instant, bool)>;
    static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Default::default);
    let folder = folder.trim();
    if let Some((at, code)) = SEEN.lock_or_recover().get(folder)
        && at.elapsed() < Duration::from_secs(5)
    {
        return *code;
    }
    // Looked at without the lock: a slow disk holds up this folder only.
    let code = shows_git_card(folder);
    SEEN.lock_or_recover()
        .insert(folder.to_string(), (Instant::now(), code));
    code
}

/// Whether `dir` is in a git repository: a `.git` in it or above, up to the home folder
/// (left out: a repository of settings files there doesn't make every folder code). Only
/// looks for the files, without running git.
pub(crate) fn in_git_repo(dir: &Path, home: Option<&Path>) -> bool {
    dir.ancestors()
        .take_while(|d| Some(*d) != home)
        .any(|d| d.join(".git").exists())
}

/// Source file extensions counted when no marker is found.
const CODE_EXTS: &[&str] = &[
    "rs", "py", "js", "jsx", "ts", "tsx", "go", "java", "kt", "swift", "c", "h", "cpp", "hpp",
    "cc", "cs", "rb", "php", "dart", "ex", "exs", "scala", "lua", "sh", "vue", "svelte", "m", "mm",
    "zig",
];

/// Whether `dir` looks like a code project: in a git repository (`in_git_repo`), a known
/// marker at its root (`.git`, `Cargo.toml`, `package.json`…), or at least 3 source files in
/// it or one level down (hidden folders and dependency folders skipped). A missing folder is
/// not code. Reads at most a few hundred entries.
pub fn is_code_folder(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    if CODE_MARKERS.iter().any(|m| dir.join(m).exists())
        || in_git_repo(dir, dirs::home_dir().as_deref())
    {
        return true;
    }
    let is_src = |p: &Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| CODE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
    };
    let mut found = 0;
    let mut seen = 0;
    let mut subdirs = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        seen += 1;
        if seen > 400 {
            break;
        }
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if !name.starts_with('.')
                && !matches!(
                    name.as_str(),
                    "node_modules" | "target" | "vendor" | "venv" | "__pycache__"
                )
            {
                subdirs.push(p);
            }
        } else if is_src(&p) {
            found += 1;
        }
    }
    for sub in subdirs.into_iter().take(40) {
        if found >= 3 {
            break;
        }
        for e in std::fs::read_dir(&sub)
            .into_iter()
            .flatten()
            .flatten()
            .take(200)
        {
            if e.path().is_file() && is_src(&e.path()) {
                found += 1;
            }
        }
    }
    found >= 3
}

impl Workspace {
    /// Pages that are projects (not in the trash), most recent activity first.
    pub fn projects(&self) -> Vec<&Page> {
        let mut v: Vec<&Page> = self
            .pages
            .iter()
            .filter(|p| !p.trashed && p.project.is_some())
            .collect();
        v.sort_by(|a, b| {
            let la = a
                .project
                .as_ref()
                .map(|x| x.last_activity)
                .unwrap_or(0)
                .max(a.updated);
            let lb = b
                .project
                .as_ref()
                .map(|x| x.last_activity)
                .unwrap_or(0)
                .max(b.updated);
            lb.cmp(&la)
        });
        v
    }

    /// Create a project page (top level) with an introduction block.
    pub fn create_project(&mut self, title: &str, folder: &str) -> String {
        let id = self.create_page(title, None);
        if let Some(p) = self.page_mut(&id) {
            p.icon = "🚀".into();
            p.project = Some(Project::new(folder.trim()));
            p.blocks = vec![crate::model::Block::new(
                crate::model::BlockKind::Paragraph,
                "",
            )];
        }
        id
    }

    /// The project a page belongs to (itself, or its nearest parent that is a project).
    pub fn project_of(&self, id: &str) -> Option<&Page> {
        let mut cur = self.page(id);
        for _ in 0..64 {
            let p = cur?;
            if p.project.is_some() {
                return Some(p);
            }
            cur = p.parent.as_deref().and_then(|pid| self.page(pid));
        }
        None
    }

    /// Ids of every page that belongs to a shared project (the project page and below).
    pub fn shared_ids(&self) -> std::collections::HashSet<String> {
        if self.whole_shared {
            return self.pages.iter().map(|p| p.id.clone()).collect();
        }
        let mut out = std::collections::HashSet::new();
        for p in self
            .pages
            .iter()
            .filter(|p| p.project.as_ref().is_some_and(|x| x.shared))
        {
            out.insert(p.id.clone());
            out.extend(self.descendants(&p.id));
        }
        out
    }

    /// Messages of the team discussions another person sent: only those of projects shared
    /// here, new ones, cut to a reasonable size (`RECEIVED_CHAT_MAX` characters, the author
    /// on one short line). Returns how many came in.
    pub fn accept_chat(&mut self, msgs: impl IntoIterator<Item = crate::model::ChatMsg>) -> usize {
        let shared = self.shared_ids();
        let mut n = 0;
        for mut m in msgs {
            if m.id.is_empty() || !shared.contains(&m.project) || self.chat.contains_key(&m.id) {
                continue;
            }
            if m.text.chars().count() > RECEIVED_CHAT_MAX {
                m.text = m.text.chars().take(RECEIVED_CHAT_MAX).collect::<String>() + "…";
            }
            m.author = crate::richtext::one_line(&m.author, RECEIVED_AUTHOR_MAX);
            m.author_id = received_person(&m.author_id);
            self.chat.insert(m.id.clone(), m);
            n += 1;
        }
        n
    }

    /// Of the pages another person sent, those that may come in: only pages of shared
    /// projects, never one of ours that isn't shared, nor one placed under a private page.
    /// - a page we have: only if it is shared here, and it stays under a shared page;
    /// - a new project page: only a shared one, at the top level;
    /// - a new page: only under a shared page (ours, or one accepted in the same batch).
    pub fn accept_remote(&self, pages: Vec<Page>) -> Vec<Page> {
        // A team space: everything in it is the team's.
        if self.whole_shared {
            return pages;
        }
        let shared = self.shared_ids();
        let known: std::collections::HashMap<&str, &Option<String>> = self
            .pages
            .iter()
            .map(|p| (p.id.as_str(), &p.parent))
            .collect();
        let mut allowed = shared.clone();
        let mut rest = pages;
        let mut out = vec![];
        // Pages may come in any order: take them while one more fits.
        loop {
            let before = out.len();
            let mut left = vec![];
            for p in rest {
                let ours = known.get(p.id.as_str());
                // Where it already is here (a shared project may sit in a private folder),
                // or under a shared page.
                let parent_ok = ours.is_some_and(|par| **par == p.parent)
                    || match &p.parent {
                        None => p.project.as_ref().is_some_and(|x| x.shared),
                        Some(par) => allowed.contains(par),
                    };
                let page_ok = if ours.is_some() {
                    shared.contains(&p.id)
                } else {
                    // A new page inside a shared project can't be a project of its own.
                    p.parent.is_none() || p.project.is_none()
                };
                if parent_ok && page_ok && p.project.as_ref().is_none_or(|x| x.shared) {
                    allowed.insert(p.id.clone());
                    out.push(p);
                } else {
                    left.push(p);
                }
            }
            rest = left;
            if out.len() == before || rest.is_empty() {
                break;
            }
        }
        out
    }

    /// Of the deletions another person sent, those that may apply here: pages of shared
    /// projects, and ids we don't have (a page they deleted before it reached us). Never
    /// one of our private pages, even if its id is known to them.
    pub fn accept_remote_deletions(
        &self,
        deleted: std::collections::BTreeMap<String, u64>,
    ) -> std::collections::BTreeMap<String, u64> {
        if self.whole_shared {
            return deleted;
        }
        let shared = self.shared_ids();
        deleted
            .into_iter()
            .filter(|(id, _)| shared.contains(id) || self.page(id).is_none())
            .collect()
    }

    /// A team space: keep the people its server just gave (names on one short line, each
    /// one once, none passing for an AI); `attach_members` then gives them to the projects.
    /// Returns true when the list changed.
    pub fn set_space_members(&mut self, members: Vec<ProjectMember>) -> bool {
        if !self.whole_shared {
            return false;
        }
        let mut seen = std::collections::HashSet::new();
        let members: Vec<ProjectMember> = members
            .into_iter()
            .filter(|m| {
                !m.id.trim().is_empty()
                    && !m.id.starts_with(crate::space::AI_MEMBER_PREFIX)
                    && seen.insert(m.id.clone())
            })
            .map(|mut m| {
                m.name = crate::richtext::one_line(&m.name, RECEIVED_AUTHOR_MAX);
                m.ai.clear();
                m
            })
            .collect();
        let news = members != self.space_members;
        self.space_members = members;
        news
    }

    /// A team space: every project has the space's members, its people then its AIs (`ais`,
    /// `Space::ai_members`), one made or received since too. Not an edit of its page
    /// (`updated` stays). Returns true when a project changed.
    pub fn attach_members(&mut self, ais: &[ProjectMember]) -> bool {
        if !self.whole_shared {
            return false;
        }
        let members = [self.space_members.as_slice(), ais].concat();
        let mut changed = false;
        for x in self.pages.iter_mut().filter_map(|p| p.project.as_mut()) {
            if x.members != members {
                x.members = members.clone();
                changed = true;
            }
        }
        changed
    }

    pub fn shared_copy(&self) -> Workspace {
        let ids = self.shared_ids();
        Workspace {
            pages: self
                .pages
                .iter()
                .filter(|p| ids.contains(&p.id))
                .map(shareable)
                .collect(),
            deleted: self.deleted.clone(),
            chat: self
                .chat
                .iter()
                .filter(|(_, m)| ids.contains(&m.project))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            ..Default::default()
        }
    }

    /// A private copy of a project and its pages, with new ids, that no longer follows the
    /// shared one. Returns the new project's id.
    pub fn local_copy(&mut self, id: &str) -> Option<String> {
        let mut ids = vec![id.to_string()];
        ids.extend(self.descendants(id));
        let mut map = std::collections::HashMap::new();
        for old in &ids {
            map.insert(old.clone(), new_id());
        }
        let t = now_ms();
        let mut copies = vec![];
        for old in &ids {
            let mut p = self.page(old)?.clone();
            p.id = map[old].clone();
            p.parent = p.parent.and_then(|par| map.get(&par).cloned());
            if old == id {
                p.title = format!("{} (copie locale)", p.display_title());
                if let Some(pr) = p.project.as_mut() {
                    pr.shared = false;
                }
            }
            let mut moved = std::collections::HashMap::new();
            for b in p.blocks.iter_mut() {
                moved.insert(std::mem::replace(&mut b.id, new_id()), b.id.clone());
                if let Some(n) = map.get(&b.extra) {
                    b.extra = n.clone();
                }
            }
            // The comments follow their blocks.
            for c in p.comments.values_mut() {
                if let Some(n) = moved.get(&c.block) {
                    c.block = n.clone();
                }
            }
            p.deleted_blocks.clear();
            p.created = t;
            p.updated = t;
            copies.push(p);
        }
        self.pages.extend(copies);
        Some(map[id].clone())
    }

    /// The page, or one of its parents, is a project in "lecture seule".
    pub fn is_locked(&self, id: &str) -> bool {
        let mut cur = self.page(id);
        for _ in 0..64 {
            let Some(p) = cur else { return false };
            if let Some(pr) = &p.project {
                return pr.read_only;
            }
            cur = p.parent.as_deref().and_then(|pid| self.page(pid));
        }
        false
    }

    /// Find a project by id or title (like `find_page`), only among projects.
    pub fn find_project(&self, key: &str) -> Option<&Page> {
        if let Some(p) = self.page(key).filter(|p| p.project.is_some()) {
            return Some(p);
        }
        let k = key.trim().to_lowercase();
        let list = self.projects();
        list.iter()
            .find(|p| p.title.to_lowercase() == k)
            .or_else(|| list.iter().find(|p| p.title.to_lowercase().contains(&k)))
            .copied()
    }

    /// The project whose folder holds `path` (the deepest one wins).
    pub fn project_for_path(&self, path: &Path) -> Option<&Page> {
        let path = normalize_folder(&path.to_string_lossy());
        self.projects()
            .into_iter()
            .filter_map(|p| {
                let f = p.project.as_ref()?.folder.trim();
                if f.is_empty() {
                    return None;
                }
                let f = normalize_folder(f);
                path.starts_with(&f).then(|| (f.components().count(), p))
            })
            .max_by_key(|(n, _)| *n)
            .map(|(_, p)| p)
    }
}

/// The project as Markdown, for the AIs: status, folder, summary, steps, sessions.
#[cfg(test)]
pub fn project_to_markdown(page: &Page) -> String {
    project_to_markdown_with(page, &[], false, &mut Default::default())
}

/// The project's state of play. `compact` (what an autonomous session reads before each
/// step): the finished steps are only counted and the AI sessions are left out, since a
/// session that starts a new conversation at each step reads this again and again. `teams`:
/// the space's, to name the team of each step. `cuts`: what is shortened in the steps' details.
pub fn project_to_markdown_with(
    page: &Page,
    teams: &[crate::model::Team],
    compact: bool,
    cuts: &mut crate::state_cut::Cuts,
) -> String {
    let Some(pr) = &page.project else {
        return String::new();
    };
    let mut out = format!("# {}\n\n", page.display_title());
    out.push_str(&crate::trf!(
        "- id : {}\n- statut : {}\n",
        "- id: {}\n- status: {}\n",
        page.id,
        pr.status.label()
    ));
    if !pr.folder.is_empty() {
        out.push_str(&crate::trf!(
            "- dossier : {}\n",
            "- folder: {}\n",
            pr.folder
        ));
    }
    // Code or not, so that the AIs adapt (forced by the person, or detected).
    if pr.code.is_some() || !pr.folder.trim().is_empty() {
        let code = code_kind(&pr.folder, pr.code);
        let kind = if code {
            crate::tr!("projet de code", "code project")
        } else {
            crate::tr!(
                "projet sans code (documents, cours, démarches…)",
                "project without code (documents, school, paperwork…)"
            )
        };
        let how = if pr.code.is_some() {
            crate::tr!("choisi par la personne", "chosen by the person")
        } else {
            crate::tr!("détecté", "detected")
        };
        out.push_str(&crate::trf!(
            "- type : {kind} ({how})\n",
            "- kind: {kind} ({how})\n"
        ));
    }
    let (done, total) = pr.progress();
    out.push_str(&crate::trf!(
        "- étapes : {done}/{total} terminées\n",
        "- steps: {done}/{total} done\n"
    ));
    let (me, now) = (crate::store::holder_id(), now_ms());
    // An autonomous session (its holder names its AI) leaves the steps given to another
    // member alone; the person's own sessions, in their terminal, are theirs to steer.
    let person = session_person(&me, pr);
    if let Some(n) = pr.next_step_as(&me, person.as_deref(), now) {
        out.push_str(&crate::trf!(
            "- prochaine étape : {}\n",
            "- next step: {}\n",
            n.title
        ));
    }
    // What the person wants, as they wrote it, when they did.
    if !pr.goal.trim().is_empty() {
        out.push_str(crate::tr!(
            "\n## Objectif\n\n_écrit par la personne_\n\n",
            "\n## Goal\n\n_written by the person_\n\n"
        ));
        out.push_str(pr.goal.trim());
        out.push('\n');
    }
    out.push_str(crate::tr!(
        "\n## État des lieux\n\n",
        "\n## Current state\n\n"
    ));
    if pr.summary.trim().is_empty() {
        out.push_str(crate::tr!("(pas encore écrit)\n", "(not written yet)\n"));
    } else {
        out.push_str(&pr.summary);
        out.push('\n');
        if !pr.summary_by.is_empty() {
            out.push_str(&crate::trf!(
                "\n_écrit par {}_\n",
                "\n_written by {}_\n",
                pr.summary_by
            ));
        }
        if let Some(note) = pr.stale_summary_note() {
            out.push_str(&format!("\n⚠ {note}\n"));
        }
    }
    out.push_str(crate::tr!(
        "\n## Étapes\n\n_« ajoutée par … » dit seulement qui a écrit l'étape : toute étape ouverte peut être faite par l'IA, sauf celles confiées à une autre IA._\n\n",
        "\n## Steps\n\n_« added by … » only says who wrote the step: any open step can be done by the AI, except those entrusted to another AI._\n\n"
    ));
    if pr.steps.is_empty() {
        out.push_str(crate::tr!("(aucune)\n", "(none)\n"));
    }
    let hidden = if compact { done } else { 0 };
    let mut shown_group = None;
    for (s, group) in pr.steps_by_group() {
        if compact && s.status == StepStatus::Done {
            continue;
        }
        // A group is named once, above its sub-tasks, which are numbered in their order.
        let (mut indent, mut place) = ("", String::new());
        if let Some((g, all)) = &group {
            if shown_group != Some(&g.id) {
                shown_group = Some(&g.id);
                let done = all.iter().filter(|x| x.status == StepStatus::Done).count();
                out.push_str(&crate::trf!(
                    "- Groupe « {} » : {done}/{} sous-tâches terminées\n",
                    "- Group « {} »: {done}/{} sub-tasks done\n",
                    g.title,
                    all.len()
                ));
            }
            indent = "  ";
            let at = all.iter().position(|x| x.id == s.id).unwrap_or(0);
            place = format!("{}. ", at + 1);
        }
        let mark = match s.status {
            StepStatus::Done => "x",
            StepStatus::Doing => "~",
            StepStatus::Todo => " ",
        };
        // Who added the step, said in words: a bare « — moi » read like « for me, the
        // person », and the AIs left such steps alone. The author never restricts who does it.
        let src = if s.source.is_empty() {
            String::new()
        } else if s.source == SOURCE_PERSON {
            crate::tr!(" — ajoutée par la personne", " — added by the person").to_string()
        } else if s.source == SOURCE_ACCEPTED {
            crate::tr!(
                " — proposée par une IA, acceptée par la personne",
                " — proposed by an AI, accepted by the person"
            )
            .to_string()
        } else {
            crate::trf!(" — ajoutée par {}", " — added by {}", s.source)
        };
        // Written on another computer of the shared project: the AI weighs it as a request.
        let from = if s.received {
            crate::tr!(
                " — reçue d'un autre membre du projet partagé",
                " — received from another member of the shared project"
            )
        } else {
            ""
        };
        // Another computer's AI is on it: never take it as well.
        let held = if s.held_elsewhere(&me, now) {
            crate::tr!(
                " — réservée par une IA d'un autre ordinateur, ne la prends pas",
                " — reserved by an AI on another computer, don't take it"
            )
        } else {
            ""
        };
        // Entrusted to another AI by the person: that AI's session will take it. Given to
        // another member: theirs (who it is is said just before).
        let entrusted = match s.entrusted_elsewhere(&me) {
            _ if s.status == StepStatus::Done => String::new(),
            // Its teams have finished: the merge on main is the manager's.
            _ if s.awaiting_merge() => crate::tr!(
                " — attend la fusion sur main, réservée au manager : ne la prends pas",
                " — waits for the merge on main, which is the manager's: don't take it"
            )
            .to_string(),
            _ if s.awaiting_choice() => crate::tr!(
                " — attend que la personne choisisse une maquette : ne la prends pas",
                " — waits for the person to choose a mockup: don't take it"
            )
            .to_string(),
            // A sub-task whose turn hasn't come.
            _ if let Some(before) = crate::teams::waits_for(pr, s, teams) => crate::trf!(
                " — attend {before} : ne la prends pas encore",
                " — waits for {before}: don't take it yet"
            ),
            Some(a) => crate::trf!(
                " — confiée à {}, ne la prends pas",
                " — entrusted to {}, don't take it",
                a.label()
            ),
            None if person.as_deref().is_some_and(|p| s.ai_reserved_from(p)) => crate::tr!(
                " — donnée à un autre membre, ne la prends pas",
                " — given to another member, don't take it"
            )
            .to_string(),
            // On its own branch: a session is sent on it alone (its mission names it).
            None if s.on_own_branch() => crate::trf!(
                " — sur la branche « {} » : ne la prends que si ta mission la nomme",
                " — on the branch « {} »: take it only if your mission names it",
                s.branch
            ),
            None => String::new(),
        };
        // Its team, and the numbers of the sub-tasks it comes after.
        let mut team = match crate::team_ai::team_of(s, teams) {
            Some(t) if s.status != StepStatus::Done => {
                crate::trf!(" — équipe {}", " — team {}", t.name)
            }
            _ => String::new(),
        };
        if let Some((_, all)) = &group
            && s.status != StepStatus::Done
        {
            let before = pr.prerequisites(s);
            let numbers: Vec<String> = (1..)
                .zip(all)
                .filter(|(_, x)| before.iter().any(|b| b.id == x.id))
                .map(|(n, _): (usize, _)| n.to_string())
                .collect();
            if !numbers.is_empty() {
                let numbers = numbers.join(", ");
                team.push_str(&crate::trf!(" — après {numbers}", " — after {numbers}"));
            }
        }
        // Its picture and its values are only given to the session that takes the step.
        if s.status != StepStatus::Done && !pr.mockups_for(s).is_empty() {
            team.push_str(crate::tr!(
                " — maquette choisie : passe l'étape « doing », même si elle l'est déjà, pour recevoir l'image et la fiche",
                " — mockup chosen: set the step « doing », even if it already is, to get the picture and the sheet"
            ));
        }
        // Given like the mockup, to the session that takes the step.
        if s.status != StepStatus::Done && !s.images.is_empty() {
            let n = s.images.files.len();
            team.push_str(&crate::trf!(
                " — {n} image(s) jointe(s) : passe l'étape « doing », même si elle l'est déjà, pour les recevoir",
                " — {n} picture(s) joined: set the step « doing », even if it already is, to get them"
            ));
        }
        // The person in charge, by name only: an id nobody here has is received text.
        let who = if s.assignee.is_empty() {
            String::new()
        } else {
            match pr.members.iter().find(|m| m.id == s.assignee && m.ai.is_empty()) {
                Some(m) => crate::trf!(" — responsable : « {} »", " — responsible: « {} »", m.name),
                None => crate::tr!(
                    " — responsable : membre inconnu",
                    " — responsible: unknown member"
                )
                .to_string(),
            }
        };
        // What stopped the last session sent on it: quoted, it is information.
        let blocked = if s.blocked.is_empty() {
            String::new()
        } else {
            crate::trf!(" — bloquée : « {} »", " — blocked: « {} »", s.blocked)
        };
        // Sent back by Security or Tests: what to fix, quoted, it is information.
        let back = match &s.sent_back {
            Some(b) if s.status != StepStatus::Done => {
                let team = if b.sender() == crate::teams::TESTS {
                    crate::tr!("Tests", "Tests")
                } else {
                    crate::tr!("Sécurité", "Security")
                };
                crate::trf!(
                    " — renvoyée par l'équipe {team}, motif : « {} »",
                    " — sent back by the {team} team, reason: « {} »",
                    b.reason
                )
            }
            _ => String::new(),
        };
        // How urgent and by when, when the person said so.
        let urgency = match (s.priority, s.due.as_str()) {
            _ if s.status == StepStatus::Done => s.end_said(),
            (StepPriority::Normal, "") => String::new(),
            (p, "") => crate::trf!(" — priorité {}", " — priority {}", p.label().to_lowercase()),
            (p, day) => {
                if p == StepPriority::Normal {
                    crate::trf!(" — pour le {day}", " — due {day}")
                } else {
                    crate::trf!(
                        " — priorité {}, pour le {day}",
                        " — priority {}, due {day}",
                        p.label().to_lowercase()
                    )
                }
            }
        };
        out.push_str(&format!(
            "{indent}- [{mark}] {place}{} (step_id: {}){src}{from}{team}{who}{held}{entrusted}{blocked}{back}{urgency}\n",
            s.title, s.id
        ));
        // Its details, quoted under it, for the open steps (a done one needs only its title).
        if s.status != StepStatus::Done && !s.description.is_empty() {
            let details = cuts.step(&s.id, &s.description);
            for line in details.lines().filter(|l| !l.trim().is_empty()) {
                out.push_str(&format!("{indent}    > {}\n", line.trim_end()));
            }
        }
    }
    if hidden > 0 {
        out.push_str(&crate::trf!(
            "\n_{hidden} étape(s) terminée(s) non listée(s) : appelle get_project_state avec detail = « full » pour les voir (par exemple avant d'ajouter des étapes, pour n'en répéter aucune)._\n",
            "\n_{hidden} finished step(s) not listed: call get_project_state with detail = « full » to see them (for example before adding steps, so as to repeat none)._\n"
        ));
    }
    if compact {
        return out;
    }
    out.push_str(crate::tr!("\n## Sessions IA\n\n", "\n## AI sessions\n\n"));
    if pr.sessions.is_empty() {
        out.push_str(crate::tr!("(aucune)\n", "(none)\n"));
    }
    for s in &pr.sessions {
        let t = if s.title.is_empty() {
            crate::tr!("(sans titre)", "(untitled)")
        } else {
            &s.title
        };
        out.push_str(&format!("- {} · {} (session {})\n", s.tool, t, s.id));
    }
    out
}

/// The person an autonomous session works for, as `Step::kept_from` takes it: None for a
/// session that names no AI (the person's own, in a terminal) or a project nobody is given
/// steps in (no need to read the key then).
pub fn session_person(holder: &str, pr: &Project) -> Option<String> {
    (holder.contains('#') && pr.steps.iter().any(|s| !s.assignee.is_empty()))
        .then(crate::identity::my_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Workspace;

    #[test]
    fn two_ais_of_one_computer_never_take_the_same_step() {
        let mut p = Project::default();
        let a = p.add_step("Une", "moi");
        let b = p.add_step("Deux", "moi");
        p.claim_step(&a, "pc#claude-code").unwrap();
        // The other AI of the same computer is refused, and is offered the next step.
        assert!(p.claim_step(&a, "pc#codex").is_err());
        assert_eq!(p.next_step_for("pc#codex", now_ms()).map(|s| s.id.clone()), Some(b.clone()));
        p.claim_step(&b, "pc#codex").unwrap();
        // The same AI takes its own step again (renewal).
        p.claim_step(&a, "pc#claude-code").unwrap();
        // For the screen, both are « here »: only another computer counts as elsewhere.
        let s = p.steps.iter().find(|s| s.id == a).unwrap();
        assert!(!s.held_by_other_computer("pc", now_ms()));
        assert!(s.held_by_other_computer("autre", now_ms()));
    }

    #[test]
    fn a_step_title_can_be_rewritten_but_not_emptied() {
        let mut pr = Project::default();
        let a = pr.add_step("Avant", "moi");
        assert!(pr.set_step_title(&a, "  Thème : après  "));
        assert_eq!(pr.steps[0].title, "Thème : après");
        assert!(!pr.set_step_title(&a, "   "));
        assert!(!pr.set_step_title("nope", "x"));
        assert_eq!(pr.steps[0].title, "Thème : après");
    }

    #[test]
    fn the_launch_plan_groups_open_steps_by_their_ai() {
        use crate::auto::Agent;
        let mut p = Project::default();
        let a = p.add_step("Codex 1", "moi");
        p.add_step("Libre", "moi");
        let c = p.add_step("Codex 2", "moi");
        let d = p.add_step("Vibe", "moi");
        let e = p.add_step("Finie", "moi");
        for id in [&a, &c] {
            p.set_step_agent(id, Some(Agent::Codex));
        }
        p.set_step_agent(&d, Some(Agent::Vibe));
        p.set_step_status(&e, StepStatus::Done);
        assert_eq!(
            p.launch_plan("pc", "moi", 0),
            vec![(Some(Agent::Codex), 2), (None, 1), (Some(Agent::Vibe), 1)]
        );
    }

    #[test]
    fn a_session_leaves_the_steps_given_to_another_member() {
        let mut p = Project::default();
        let a = p.add_step("Pour Ana", "moi");
        let b = p.add_step("Pour moi", "moi");
        let c = p.add_step("Libre", "moi");
        p.steps[0].assignee = "ana".into();
        p.steps[1].assignee = "moi".into();
        // Mine and the free ones are taken; Ana's is skipped, refused, and not launched.
        assert_eq!(p.next_step_as("pc#codex", Some("moi"), 0).map(|s| s.id.clone()), Some(b.clone()));
        assert!(p.claim_step_as(&a, "pc#codex", Some("moi")).unwrap_err().contains("membre"));
        assert_eq!(p.launch_plan("pc", "moi", 0), vec![(None, 2)]);
        p.claim_step_as(&b, "pc#codex", Some("moi")).unwrap();
        p.claim_step_as(&c, "pc#codex", Some("moi")).unwrap();
        // No person given (the person's own session, in a terminal): nothing kept.
        p.set_step_status(&b, StepStatus::Done);
        p.set_step_status(&c, StepStatus::Done);
        assert_eq!(p.next_step_as("pc#codex", None, 0).map(|s| s.id.clone()), Some(a.clone()));
        // A project nobody is given steps in: no key is read for it.
        assert_eq!(session_person("pc#codex", &Project::default()), None);
        assert_eq!(session_person("pc", &p), None);
    }

    #[test]
    fn a_session_leaves_the_steps_entrusted_to_another_ai() {
        use crate::auto::Agent;
        let mut p = Project::default();
        let a = p.add_step("Pour Codex", "moi");
        let b = p.add_step("Libre", "moi");
        p.set_step_agent(&a, Some(Agent::Codex));
        // Claude's session skips Codex's step and can't take it; Codex's takes it first.
        assert_eq!(p.next_step_for("pc#claude-code", 0).map(|s| s.id.clone()), Some(b.clone()));
        assert!(p.claim_step(&a, "pc#claude-code").unwrap_err().contains("Codex"));
        assert_eq!(p.next_step_for("pc#codex", 0).map(|s| s.id.clone()), Some(a.clone()));
        // A computer or a person names no AI: nothing is kept from them.
        assert_eq!(p.next_step_for("pc", 0).map(|s| s.id.clone()), Some(a.clone()));
        p.claim_step(&a, "pc#codex").unwrap();
    }

    #[test]
    fn a_step_keeps_its_assigned_ai_on_this_computer_only() {
        use crate::auto::Agent;
        let mut pr = Project::default();
        let a = pr.add_step("première", "moi");
        assert_eq!(pr.steps[0].agent, None);
        assert!(pr.set_step_agent(&a, Some(Agent::Codex)));
        assert!(!pr.set_step_agent("nope", Some(Agent::Codex)));
        assert_eq!(pr.steps[0].agent, Some(Agent::Codex));
        // Written and read back; an old file without the field reads as None.
        let json = serde_json::to_string(&pr.steps[0]).unwrap();
        let back: Step = serde_json::from_str(&json).unwrap();
        assert_eq!(back.agent, Some(Agent::Codex));
        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v.as_object_mut().unwrap().remove("agent");
        assert_eq!(serde_json::from_value::<Step>(v).unwrap().agent, None);
        // Leaving this computer, the assignment stays here.
        pr.strip_local();
        assert_eq!(pr.steps[0].agent, None);
    }

    #[test]
    fn the_next_step_decides_which_ai_launches() {
        use crate::auto::Agent;
        let mut pr = Project::default();
        let a = pr.add_step("première", "moi");
        pr.add_step("seconde", "moi");
        assert_eq!(pr.agent_for_next(Agent::ClaudeCode, "", 0), Agent::ClaudeCode);
        let b = pr.steps[1].id.clone();
        pr.set_step_agent(&b, Some(Agent::Codex));
        // The first open step has none: the project's AI.
        assert_eq!(pr.agent_for_next(Agent::ClaudeCode, "", 0), Agent::ClaudeCode);
        pr.set_step_agent(&a, Some(Agent::Vibe));
        assert_eq!(pr.agent_for_next(Agent::ClaudeCode, "", 0), Agent::Vibe);
        pr.steps[0].status = StepStatus::Done;
        assert_eq!(pr.agent_for_next(Agent::ClaudeCode, "", 0), Agent::Codex);
    }

    /// A session sent on one step reads its AI from that step, wherever it is in the list.
    #[test]
    fn a_session_on_one_step_sees_that_step_alone() {
        use crate::auto::Agent;
        let mut pr = Project::default();
        let a = pr.add_step("première", "moi");
        let b = pr.add_step("seconde", "moi");
        pr.set_step_agent(&a, Some(Agent::Vibe));
        pr.set_step_agent(&b, Some(Agent::Codex));
        let aim = pr.focused_on(&b, "ici", 0).unwrap();
        assert_eq!(aim.agent_for_next(Agent::ClaudeCode, "ici", 0), Agent::Codex);
        assert!(pr.focused_on("nope", "ici", 0).is_none());
        // Reserved by another computer's AI, then finished: nothing to start.
        pr.steps[1].status = StepStatus::Doing;
        pr.steps[1].held_by = "ailleurs".into();
        pr.steps[1].held_at = 10;
        assert!(pr.focused_on(&b, "ici", 20).is_none());
        assert!(pr.focused_on(&b, "ailleurs", 20).is_some());
        // Reserved by an AI of this computer: its session can start again on it, and still
        // reads its AI from it.
        pr.steps[1].held_by = "ici#codex".into();
        pr.steps[1].held_at = now_ms();
        let aim = pr.focused_on(&b, "ici", now_ms()).unwrap();
        assert_eq!(aim.agent_for_next(Agent::ClaudeCode, "ici", now_ms()), Agent::Codex);
        // Starting takes the step: « doing », held by the session, whoever here had it.
        assert!(pr.start_step(&b, "ici#claude-code"));
        assert_eq!(pr.steps[1].held_by, "ici#claude-code");
        assert!(!pr.start_step(&b, "ailleurs#codex"), "another computer's");
        assert_eq!(pr.steps[1].held_by, "ici#claude-code");
        assert!(pr.start_step(&a, "ici"));
        assert_eq!(pr.steps[0].status, StepStatus::Doing);
        pr.steps[1].status = StepStatus::Done;
        assert!(!pr.start_step(&b, "ici"));
        assert_eq!(pr.steps[1].status, StepStatus::Done);
        assert!(pr.focused_on(&b, "ailleurs", 20).is_none());
        let mission = crate::auto::step_mission(&b, None, "  ");
        assert!(mission.contains(&b) && !mission.contains('\n'));
        assert!(crate::auto::step_mission(&b, None, "Sans toucher au style").ends_with("\nSans toucher au style"));
    }

    #[test]
    fn ai_steps_are_one_action_under_a_theme() {
        // Fitting, tidied: « Thème : action », first letter of the theme upper case.
        for (given, kept) in [
            ("Sécurité : échapper le nom du dossier (src/git.rs)", "Sécurité : échapper le nom du dossier (src/git.rs)"),
            ("interface: ajouter un bouton", "Interface : ajouter un bouton"),
            ("Mesure d'usage :garder la dernière valeur", "Mesure d'usage : garder la dernière valeur"),
            ("Docs: write the guide (v2.1. see notes)", "Docs : write the guide (v2.1. see notes)"),
            ("Quota : fixer le plafond à 50 % (src/app/orch_ui.rs: stop_reason)", "Quota : fixer le plafond à 50 % (src/app/orch_ui.rs: stop_reason)"),
        ] {
            assert_eq!(ai_step(given).as_deref(), Ok(kept), "{given}");
        }
        // Not fitting: no theme, a long theme, no action, two actions.
        for bad in [
            "Ajouter un bouton",
            "Il faudrait vraiment revoir tout ceci : ajouter un bouton",
            "Interface :",
            "Interface : ?!",
            "(src) : corriger",
            "Interface : ajouter un bouton ; le tester",
            "Interface : ajouter un bouton puis le tester",
            "Interface : ajouter un bouton. Ensuite le tester",
            "Tests: write it, then run it",
        ] {
            let e = ai_step(bad).unwrap_err();
            assert!(e.contains("Expected") && e.contains("Theme"), "{bad}: {e}");
        }
    }

    /// The budget per session is saved with the project, comes back on loading, and stays
    /// this computer's own when a shared copy comes in.
    #[test]
    fn the_session_budget_is_kept() {
        let prefs = LaunchPrefs {
            commits: true,
            endless: true,
            end: crate::model::EndConditions {
                hours: Some(6.0),
                turns: Some(12),
                ..Default::default()
            },
            agent: None, model: "opus".into(), saving: Default::default(), auto_agent: false,
            mode: SessionMode::Auto,
        };
        let p = Project {
            session_limit: Some(95.0),
            launch: Some(prefs.clone()),
            ..Default::default()
        };
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.session_limit, Some(95.0));
        assert_eq!(back.launch, Some(prefs.clone()));
        // An older file, without them: the defaults.
        let old: Project = serde_json::from_str("{}").unwrap();
        assert_eq!(old.session_limit, None);
        assert_eq!(old.launch, None);
        let mut theirs = Project {
            session_limit: Some(10.0),
            launch: Some(LaunchPrefs {
                commits: false,
                endless: false,
                end: Default::default(),
                agent: None, model: String::new(), saving: Default::default(), auto_agent: false,
                mode: SessionMode::Careful,
            }),
            ..Default::default()
        };
        assert_eq!(theirs.session_mode(), SessionMode::Careful);
        theirs.keep_local(Some(&p));
        // Our own mode stays ours.
        assert_eq!(theirs.session_mode(), SessionMode::Auto);
        assert_eq!(theirs.session_limit, Some(95.0));
        assert_eq!(theirs.launch, Some(prefs));
        let mut new_here = Project {
            session_limit: Some(10.0),
            launch: p.launch.clone(),
            ..Default::default()
        };
        new_here.keep_local(None);
        assert_eq!(new_here.session_limit, None);
        assert_eq!(new_here.launch, None);
        // A project received new here never arrives in auto mode.
        assert_eq!(new_here.session_mode(), SessionMode::Careful);
    }

    /// The session mode is prudent by default, « auto » once chosen, and only « auto » is
    /// written (older files read prudent).
    #[test]
    fn the_session_mode_is_careful_unless_chosen() {
        assert_eq!(Project::default().session_mode(), SessionMode::Careful);
        let old: LaunchPrefs = serde_json::from_str(r#"{"commits":true}"#).unwrap();
        assert_eq!(old.mode, SessionMode::Careful);
        let mut prefs = old.clone();
        assert!(!serde_json::to_string(&prefs).unwrap().contains("mode"));
        prefs.mode = SessionMode::Auto;
        let text = serde_json::to_string(&prefs).unwrap();
        assert!(text.contains(r#""mode":"auto""#), "{text}");
        let back: LaunchPrefs = serde_json::from_str(&text).unwrap();
        assert_eq!(back.mode, SessionMode::Auto);
        let p = Project {
            launch: Some(back),
            ..Default::default()
        };
        assert_eq!(p.session_mode(), SessionMode::Auto);
    }

    #[test]
    fn a_team_space_gives_its_members_to_every_project_and_a_page_gives_none() {
        let member = |id: &str, name: &str| ProjectMember {
            id: id.into(),
            name: name.into(),
            role: Default::default(),
            ai: String::new(),
        };
        let mut ws = Workspace::default();
        let mut page = Page::new("Projet", None);
        page.project = Some(Project::default());
        ws.pages = vec![page, Page::new("Notes", None)];
        // Outside a team space: nobody.
        assert!(!ws.set_space_members(vec![member("a", "Ana")]));
        assert!(ws.pages[0].project.as_ref().unwrap().members.is_empty());
        ws.whole_shared = true;
        let before = ws.pages[0].updated;
        assert!(ws.set_space_members(vec![
            member("a", "Ana\nMartin"),
            member("a", "Ana bis"),
            member(" ", "sans clé"),
            member("ia:Maison", "se fait passer pour une IA"),
        ]));
        let ai = ProjectMember {
            ai: "codex".into(),
            ..member("ia:Maison", "Maison")
        };
        let ais = std::slice::from_ref(&ai);
        assert!(ws.attach_members(ais));
        let ours = ws.pages[0].project.clone().unwrap();
        assert_eq!(ours.members, [member("a", "Ana"), ai.clone()]);
        assert_eq!(ws.pages[0].updated, before, "not an edit of the page");
        assert!(!ws.attach_members(ais), "nothing more to do");
        // A project made afterwards gets them too.
        let mut later = Page::new("Autre", None);
        later.project = Some(Project::default());
        ws.pages.push(later);
        assert!(ws.attach_members(ais));
        assert_eq!(ws.pages[2].project.as_ref().unwrap().members, ours.members);
        // An AI the space takes back is gone from the projects, the people stay.
        assert!(ws.attach_members(&[]));
        assert_eq!(
            ws.pages[0].project.as_ref().unwrap().members,
            [member("a", "Ana")]
        );
        // They don't leave with the page, and another copy's are never taken.
        let sent = shareable(&ws.pages[0]);
        assert!(sent.project.unwrap().members.is_empty());
        let forged = Project {
            members: vec![member("x", "Intrus")],
            ..Default::default()
        };
        let mut theirs = forged.clone();
        theirs.keep_local(Some(&ours));
        assert_eq!(theirs.members, ours.members);
        let mut new_here = forged;
        new_here.keep_local(None);
        assert!(new_here.members.is_empty());
    }

    #[test]
    fn a_steps_details_branch_priority_and_day_are_shared() {
        let mut ours = Project::default();
        let a = ours.add_step("Écran : refaire la liste", "moi");
        // Nothing written for a step without them.
        let json = serde_json::to_string(&ours.steps[0]).unwrap();
        for k in ["description", "branch", "priority", "due"] {
            assert!(!json.contains(k), "{json}");
        }
        let mut theirs = ours.clone();
        ours.steps[0].updated = 1;
        theirs.steps[0].updated = 1;
        assert!(ours.set_step_description(&a, "  Dans src/app.rs\x07, garder l'ordre.\n  "));
        assert_eq!(ours.steps[0].description, "Dans src/app.rs, garder l'ordre.");
        assert!(!ours.set_step_branch(&a, "a..b"));
        assert!(ours.set_step_branch(&a, "feature/liste"));
        assert!(ours.set_step_priority(&a, StepPriority::High));
        assert!(!ours.set_step_due(&a, "2026-02-30"));
        assert!(ours.set_step_due(&a, "2026-12-24"));
        assert!(theirs.merge_steps(&ours.steps, &Default::default()));
        let t = &theirs.steps[0];
        assert_eq!(
            (t.description.as_str(), t.branch.as_str(), t.priority, t.due.as_str()),
            ("Dans src/app.rs, garder l'ordre.", "feature/liste", StepPriority::High, "2026-12-24")
        );
        // A bad branch or day received is dropped.
        let mut sent = ours.clone();
        sent.steps[0].branch = "-x".into();
        sent.steps[0].due = "demain".into();
        let mut fresh = Project::default();
        fresh.merge_steps(&sent.steps, &Default::default());
        assert!(fresh.steps[0].branch.is_empty() && fresh.steps[0].due.is_empty());
    }

    #[test]
    fn a_steps_team_is_optional_and_shared() {
        // A step written before teams has none, and none is written back.
        let old: Step = serde_json::from_str(r#"{"id":"s1","title":"A : faire"}"#).unwrap();
        assert_eq!(old.team_id, None);
        let mut ours = Project::default();
        let a = ours.add_step("Écran : refaire la liste", "moi");
        assert_eq!(ours.steps[0].team_id, None);
        assert!(!serde_json::to_string(&ours.steps[0]).unwrap().contains("team"));
        let mut theirs = ours.clone();
        ours.steps[0].updated = 1;
        theirs.steps[0].updated = 1;
        assert!(!ours.set_step_team("absente", Some("dev")));
        assert!(ours.set_step_team(&a, Some(" dev ")));
        assert_eq!(ours.steps[0].team_id.as_deref(), Some("dev"));
        assert!(ours.steps[0].updated > 1);
        let json = serde_json::to_string(&ours.steps[0]).unwrap();
        assert!(json.contains(r#""team_id":"dev""#), "{json}");
        // The other copy takes it, and takes it off again.
        assert!(theirs.merge_steps(&ours.steps, &Default::default()));
        assert_eq!(theirs.steps[0].team_id.as_deref(), Some("dev"));
        let mut fresh = Project::default();
        fresh.merge_steps(&ours.steps, &Default::default());
        assert_eq!(fresh.steps[0].team_id.as_deref(), Some("dev"));
        assert!(ours.set_step_team(&a, Some("")));
        assert_eq!(ours.steps[0].team_id, None);
        ours.steps[0].updated = theirs.steps[0].updated + 1;
        assert!(theirs.merge_steps(&ours.steps, &Default::default()));
        assert_eq!(theirs.steps[0].team_id, None);
    }

    #[test]
    fn a_step_on_its_own_branch_is_only_taken_when_sent_on() {
        let mut pr = Project::default();
        let a = pr.add_step("A : sur sa branche", "moi");
        let b = pr.add_step("B : libre", "moi");
        pr.set_step_branch(&a, "feature/a");
        // An AI session on the whole project skips it; the person's view doesn't.
        assert_eq!(pr.next_step_as("pc#claude", None, 0).map(|s| s.id.clone()), Some(b.clone()));
        assert_eq!(pr.next_step().map(|s| s.id.clone()), Some(a.clone()));
        assert_eq!(pr.launch_plan("pc", "", 0), vec![(None, 1)]);
        // Sent on it alone: it is the session's.
        assert!(pr.start_step(&a, "pc#claude"));
        assert_eq!(pr.steps[0].status, StepStatus::Doing);
    }

    #[test]
    fn a_steps_details_and_urgency_reach_the_ai() {
        let mut page = crate::model::Page::new("P", None);
        let mut pr = Project::default();
        let a = pr.add_step("Écran : refaire la liste", "moi");
        pr.set_step_description(&a, "Garder l'ordre des thèmes.\nRien de nouveau.");
        pr.set_step_priority(&a, StepPriority::High);
        pr.set_step_due(&a, "2026-12-24");
        pr.set_step_branch(&a, "feature/liste");
        page.project = Some(pr);
        let md = project_to_markdown(&page);
        assert!(md.contains("    > Garder l'ordre des thèmes.\n    > Rien de nouveau.\n"), "{md}");
        assert!(md.contains("2026-12-24") && md.contains("feature/liste"), "{md}");
    }

    #[test]
    fn a_steps_responsible_person_is_shared_between_copies() {
        let member = |id: &str, ai: &str| ProjectMember {
            id: id.into(),
            name: id.into(),
            role: Default::default(),
            ai: ai.into(),
        };
        let mut ours = Project::default();
        ours.members = vec![member("ana", ""), member("ia:Maison", "codex")];
        let a = ours.add_step("A", "moi");
        // An older file, or a step with nobody: nothing written.
        assert!(!serde_json::to_string(&ours.steps[0]).unwrap().contains("assignee"));
        // Only a person of the project.
        assert!(!ours.set_step_assignee(&a, "inconnu"));
        assert!(!ours.set_step_assignee(&a, "ia:Maison"));
        assert!(!ours.set_step_assignee("autre", "ana"));
        let mut theirs = ours.clone();
        ours.steps[0].updated = 1;
        theirs.steps[0].updated = 1;
        assert!(ours.set_step_assignee(&a, "ana"));
        assert!(ours.steps[0].updated > 1);
        assert!(theirs.merge_steps(&ours.steps, &Default::default()));
        assert_eq!(theirs.steps[0].assignee, "ana");
        // It stays with the page that leaves, unlike the AI.
        ours.set_step_agent(&a, Some(crate::auto::Agent::ClaudeCode));
        let mut sent = ours.clone();
        sent.strip_local();
        assert_eq!(sent.steps[0].assignee, "ana");
        assert_eq!(sent.steps[0].agent, None);
        // A step new on the other side comes with it, our members known or not.
        let mut fresh = Project::default();
        fresh.merge_steps(&sent.steps, &Default::default());
        assert_eq!(fresh.steps[0].assignee, "ana");
        // What can't be a person's id is dropped.
        for bad in ["ia:Maison".to_string(), "a\nb".into(), "x".repeat(201)] {
            sent.steps[0].assignee = bad;
            let mut fresh = Project::default();
            fresh.merge_steps(&sent.steps, &Default::default());
            assert!(fresh.steps[0].assignee.is_empty());
        }
        // Taken back: nobody, everywhere.
        theirs.steps[0].updated = 1;
        ours.steps[0].updated = 1;
        assert!(ours.set_step_assignee(&a, ""));
        theirs.merge_steps(&ours.steps, &Default::default());
        assert!(theirs.steps[0].assignee.is_empty());
    }

    #[test]
    fn the_ai_chosen_for_a_step_goes_when_someone_else_takes_charge() {
        use crate::auto::Agent;
        let mut ours = Project::default();
        let a = ours.add_step("A", "moi");
        ours.set_step_agent(&a, Some(Agent::Codex));
        ours.set_step_model(&a, "gpt");
        // Nobody's, or ours: the choice stays.
        for who in ["", "moi-id"] {
            ours.steps[0].assignee = who.into();
            assert!(!ours.steps[0].ai_reserved_from("moi-id"));
            ours.drop_reserved_ai(&a, "moi-id");
            assert_eq!(ours.steps[0].agent, Some(Agent::Codex));
        }
        // Someone else's, received from another copy: dropped.
        let mut theirs = ours.clone();
        theirs.steps[0].assignee = "ana".into();
        theirs.steps[0].updated += 1;
        let mut merged = ours.clone();
        assert!(merged.merge_steps(&theirs.steps, &Default::default()));
        assert_eq!((merged.steps[0].agent, merged.steps[0].model.as_str()), (None, ""));
        // Another edit of theirs, the responsible person unchanged: ours is left alone.
        let mut kept = ours.clone();
        let mut renamed = ours.clone();
        renamed.steps[0].title = "B".into();
        renamed.steps[0].updated += 1;
        kept.merge_steps(&renamed.steps, &Default::default());
        assert_eq!(kept.steps[0].agent, Some(Agent::Codex));
        // Given to someone else here.
        ours.steps[0].assignee = "ana".into();
        ours.drop_reserved_ai(&a, "moi-id");
        assert_eq!((ours.steps[0].agent, ours.steps[0].model.as_str()), (None, ""));
    }

    #[test]
    fn code_folder_detection() {
        let base =
            std::env::temp_dir().join(format!("orch-codecheck-{}", uuid::Uuid::new_v4().simple()));
        let w = |p: &str| {
            let f = base.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        };
        // Missing folder: not code.
        assert!(!is_code_folder(&base.join("absent")));
        // School / admin documents: not code.
        w("ecole/memoire.docx");
        w("ecole/notes.md");
        w("ecole/sources/article.pdf");
        w("ecole/sources/script.py");
        assert!(!is_code_folder(&base.join("ecole")));
        // A marker at the root: code.
        w("rust/Cargo.toml");
        assert!(is_code_folder(&base.join("rust")));
        // No marker, but source files one level down: code.
        w("site/src/a.ts");
        w("site/src/b.ts");
        w("site/index.js");
        assert!(is_code_folder(&base.join("site")));
        // Sources hidden in a dependency folder don't count.
        w("deps/node_modules/a.js");
        w("deps/node_modules/b.js");
        w("deps/node_modules/c.js");
        assert!(!is_code_folder(&base.join("deps")));
        // The git card: code projects and projects without a usable folder, not documents.
        let s = |p: &str| base.join(p).display().to_string();
        assert!(shows_git_card(&s("rust")));
        assert!(!shows_git_card(&s("ecole")));
        assert!(shows_git_card(""));
        assert!(shows_git_card("  "));
        assert!(shows_git_card(&s("absent")));
        // Forced by the person: wins over the detection, both ways.
        assert!(code_kind(&s("ecole"), Some(true)));
        assert!(!code_kind(&s("rust"), Some(false)));
        assert!(code_kind(&s("rust"), None) && !code_kind(&s("ecole"), None));
        let mut p = Project::new("/tmp/x");
        assert!(
            !serde_json::to_string(&p).unwrap().contains("\"code\""),
            "auto is not written"
        );
        p.code = Some(false);
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.code, Some(false));
        // The AIs read the kind in the state of play.
        let mut page = Page::new("École", None);
        page.project = Some(Project::new(s("ecole")));
        let md = project_to_markdown(&page);
        assert!(md.contains("sans code") || md.contains("without code"));
        assert!(md.contains("détecté") || md.contains("detected"));
        page.project.as_mut().unwrap().code = Some(true);
        let md = project_to_markdown(&page);
        assert!(
            (md.contains("projet de code") || md.contains("code project"))
                && (md.contains("choisi") || md.contains("chosen"))
        );
        page.project = Some(Project::new(""));
        assert!(
            !project_to_markdown(&page).contains("type :")
                && !project_to_markdown(&page).contains("kind:"),
            "no folder, nothing forced: no kind"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The person's goal is read by the AIs above the state of play, only once written, and
    /// an older project file without one still reads.
    #[test]
    fn the_goal_comes_before_the_state_of_play_once_written() {
        let mut page = Page::new("Dépenses", None);
        page.project = Some(Project::new(""));
        let md = project_to_markdown(&page);
        assert!(!md.contains("## Objectif") && !md.contains("## Goal"));
        assert!(!serde_json::to_string(page.project.as_ref().unwrap()).unwrap().contains("goal"));
        page.project.as_mut().unwrap().goal = "Suivre mes dépenses sur téléphone.\n".into();
        let md = project_to_markdown(&page);
        let goal = md.find("## Objectif").or(md.find("## Goal")).expect("goal section");
        let state = md.find("## État des lieux").or(md.find("## Current state")).unwrap();
        assert!(goal < state);
        assert!(md[goal..state].contains("Suivre mes dépenses sur téléphone."));
        let back: Project = serde_json::from_str("{\"folder\":\"\"}").unwrap();
        assert!(back.goal.is_empty());
    }

    /// What a code project has without a choice: every module but Craft.
    fn code_modules() -> Vec<Module> {
        Module::ALL
            .into_iter()
            .filter(|m| *m != Module::Craft)
            .collect()
    }

    #[test]
    fn a_project_keeps_the_modules_chosen_for_it() {
        let mut p = Project::new("");
        assert_eq!(p.modules(), code_modules(), "without a choice");
        assert!(
            !serde_json::to_string(&p).unwrap().contains("module_choices"),
            "no choice is not written"
        );
        p.set_module(Module::Terminal, Some(false));
        p.set_module(Module::Git, Some(true));
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert!(!back.has_module(Module::Terminal) && back.has_module(Module::Git));
        assert_eq!(back.modules().len(), code_modules().len() - 1);
        p.set_module(Module::Terminal, None);
        assert!(p.has_module(Module::Terminal));
        assert!(!p.module_choices.contains_key(Module::Terminal.key()));

        // A module this version doesn't know is read and written back.
        let newer: Project = serde_json::from_str(r#"{"module_choices":{"later":false}}"#).unwrap();
        assert_eq!(newer.modules(), code_modules());
        assert!(serde_json::to_string(&newer).unwrap().contains("\"later\":false"));
    }

    /// Without a choice, the code modules follow the folder: on in a git repository, off
    /// for a folder of documents; a choice wins over it.
    #[test]
    fn the_code_modules_turn_on_by_themselves_in_a_git_repository() {
        let base = std::env::temp_dir().join(format!("orchestra-modules-{}", new_id()));
        for d in ["documents", "depot/.git", "depot/notes"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        let of = |d: &str| Project::new(base.join(d).display().to_string());
        // Craft goes the other way: on for documents.
        let others = [Module::Autonomous, Module::Budget, Module::Craft];
        assert_eq!(of("documents").modules(), others);
        assert_eq!(of("depot").modules(), code_modules());
        // A folder inside a repository is in it too.
        assert_eq!(of("depot/notes").modules(), code_modules());

        let mut p = of("documents");
        p.set_module(Module::Terminal, Some(true));
        assert!(p.has_module(Module::Terminal) && !p.has_module(Module::Git));
        let mut p = of("depot");
        p.set_module(Module::Git, Some(false));
        assert!(!p.has_module(Module::Git) && p.has_module(Module::Versions));
        // « Sans code », forced by the person, keeps them off in a repository.
        let mut p = of("depot");
        p.code = Some(false);
        assert_eq!(p.modules(), others);

        // A repository in the home folder doesn't count for the folders in it.
        let notes = base.join("depot/notes");
        assert!(in_git_repo(&notes, None));
        assert!(!in_git_repo(&notes, Some(&base.join("depot"))));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_step_follows_how_its_session_ended() {
        let mut pr = Project::new("");
        let a = pr.add_step("A", "moi");

        // Interrupted: only its own reservation is released.
        pr.start_step(&a, "ici#codex");
        assert!(!pr.end_step(&a, "ici", &StepIssue::Interrupted));
        assert_eq!(pr.steps[0].status, StepStatus::Doing);
        assert!(pr.end_step(&a, "ici#codex", &StepIssue::Interrupted));
        assert_eq!(pr.steps[0].status, StepStatus::Todo);
        assert!(pr.steps[0].held_by.is_empty());
        // No longer « doing »: the end of a session doesn't finish it.
        assert!(!pr.end_step(&a, "ici", &StepIssue::Finished));

        // Blocked: to do again, with why, until an AI takes it again.
        pr.start_step(&a, "ici");
        let blocked = StepIssue::Blocked("il manque la clé".into());
        assert!(pr.end_step(&a, "ici", &blocked));
        assert_eq!(pr.steps[0].status, StepStatus::Todo);
        assert_eq!(pr.steps[0].blocked, "il manque la clé");
        assert!(pr.start_step(&a, "ici"));
        assert!(pr.steps[0].blocked.is_empty());

        assert!(pr.end_step(&a, "ici", &StepIssue::Finished));
        assert_eq!(pr.steps[0].status, StepStatus::Done);
        assert!(!pr.end_step(&a, "ici", &blocked), "finished stays finished");

        // Another computer's AI has it: left alone.
        let b = pr.add_step("B", "moi");
        pr.claim_step(&b, "ailleurs").unwrap();
        for issue in [StepIssue::Finished, StepIssue::Interrupted, blocked] {
            assert!(!pr.end_step(&b, "ici", &issue));
        }
        assert_eq!(pr.steps[1].held_by, "ailleurs");
    }

    /// The author of a step is said in words: a bare « — moi » read as « kept for the
    /// person » and the AIs skipped those steps.
    #[test]
    fn step_author_reads_as_author_not_owner() {
        let mut page = Page::new("Auteurs", None);
        let mut p = Project::new("");
        let a = p.add_step("Tapée", SOURCE_PERSON);
        let b = p.add_step("Acceptée", SOURCE_ACCEPTED);
        let c = p.add_step("Par l'IA", "claude-code");
        page.project = Some(p);
        let md = project_to_markdown(&page);
        let line = |id: &str| {
            md.lines()
                .find(|l| l.contains(id))
                .unwrap_or_else(|| panic!("{md}"))
                .to_string()
        };
        let (la, lb, lc) = (line(&a), line(&b), line(&c));
        assert!(!la.ends_with("— moi") && !lb.ends_with("— IA"), "{md}");
        assert!(
            la.ends_with("ajoutée par la personne") || la.ends_with("added by the person"),
            "{la}"
        );
        assert!(
            lb.contains("acceptée par la personne") || lb.contains("accepted by the person"),
            "{lb}"
        );
        assert!(
            lc.ends_with("ajoutée par claude-code") || lc.ends_with("added by claude-code"),
            "{lc}"
        );
        assert!(
            md.contains("toute étape ouverte peut être faite par l'IA")
                || md.contains("any open step can be done by the AI"),
            "{md}"
        );
    }

    #[test]
    fn steps_progress_and_next() {
        let mut p = Project::new("/tmp/x");
        let a = p.add_step("Écrire le modèle", "moi");
        let b = p.add_step("Brancher MCP", "claude-code");
        assert_eq!(p.progress(), (0, 2));
        assert_eq!(p.next_step().unwrap().id, a);
        p.set_step_status(&b, StepStatus::Doing);
        assert_eq!(p.next_step().unwrap().id, b);
        p.set_step_status(&a, StepStatus::Done);
        assert_eq!(p.progress(), (1, 2));
        assert!(!p.set_step_status("nope", StepStatus::Done));
    }

    #[test]
    fn steps_are_reordered() {
        let mut p = Project::new("");
        let ids: Vec<String> = ["A", "B", "C", "D"]
            .iter()
            .map(|t| p.add_step(t, "moi"))
            .collect();
        let order = |p: &Project| p.steps.iter().map(|s| s.title.as_str()).collect::<String>();
        p.set_step_status(&ids[3], StepStatus::Done); // D done: shown apart, after the open ones
        assert!(p.move_step(&ids[2], Some(&ids[0])));
        assert_eq!(order(&p), "CABD");
        // To the end of the open list: before the done step.
        assert!(p.move_step(&ids[2], None));
        assert_eq!(order(&p), "ABCD");
        assert!(!p.move_step(&ids[2], None), "already there");
        assert!(!p.move_step(&ids[1], Some(&ids[1])));
        assert!(!p.move_step("absent", None));
        assert!(!p.move_step(&ids[0], Some("absent")));
        assert_eq!(order(&p), "ABCD");
        // The next step follows the new order.
        p.move_step(&ids[1], Some(&ids[0]));
        assert_eq!(p.next_step().unwrap().title, "B");
    }

    #[test]
    fn steps_are_reordered_in_their_own_places() {
        let mut p = Project::new("/tmp/x");
        let ids: Vec<String> = ["A", "B", "C", "D"]
            .iter()
            .map(|t| p.add_step(t, SOURCE_PERSON))
            .collect();
        let order = |p: &Project| p.steps.iter().map(|s| s.title.as_str()).collect::<String>();
        // A and C swap; B and D stay where they are.
        assert!(p.reorder_steps(&[ids[2].clone(), ids[0].clone()]));
        assert_eq!(order(&p), "CBAD");
        assert!(!p.reorder_steps(&[ids[2].clone(), ids[0].clone()]), "already so");
        assert!(!p.reorder_steps(&[ids[0].clone(), "absent".into()]));
        assert!(!p.reorder_steps(&[ids[0].clone(), ids[0].clone()]));
        assert_eq!(order(&p), "CBAD");
    }

    #[test]
    fn sessions_from_before_a_cleared_history_stay_hidden() {
        let mut p = Project::new("/tmp/x");
        assert!(p.session_shown(1));
        // As an older Orchestra wrote it.
        p.sessions_cleared = now_ms();
        assert!(!p.session_shown(1));
        assert!(p.session_shown(now_ms() + 1000));
    }

    #[test]
    fn deepest_folder_wins() {
        let mut ws = Workspace::default();
        let outer = ws.create_project("Code", "/home/me/Code");
        let inner = ws.create_project("Tableau", "/home/me/Code/orchestra/");
        assert_eq!(
            ws.project_for_path(Path::new("/home/me/Code/orchestra/src"))
                .unwrap()
                .id,
            inner
        );
        assert_eq!(
            ws.project_for_path(Path::new("/home/me/Code/autre"))
                .unwrap()
                .id,
            outer
        );
        assert!(ws.project_for_path(Path::new("/home/me/Docs")).is_none());
        // A sibling whose name only starts the same doesn't match.
        assert_eq!(
            ws.project_for_path(Path::new("/home/me/Code/orchestra-2"))
                .unwrap()
                .id,
            outer
        );
    }

    #[test]
    fn sessions_are_merged_by_tool_and_id() {
        let mut p = Project::new("");
        p.link_session(SessionRef {
            tool: "claude-code".into(),
            id: "s1".into(),
            title: "".into(),
            location: "".into(),
            started: 10,
            last_activity: 20,
        });
        p.link_session(SessionRef {
            tool: "claude-code".into(),
            id: "s1".into(),
            title: "Refonte".into(),
            location: "".into(),
            started: 10,
            last_activity: 50,
        });
        p.link_session(SessionRef {
            tool: "codex".into(),
            id: "s1".into(),
            title: "".into(),
            location: "".into(),
            started: 5,
            last_activity: 30,
        });
        assert_eq!(p.sessions.len(), 2);
        assert_eq!(p.sessions[0].title, "Refonte");
        assert_eq!(p.sessions[0].last_activity, 50);
    }

    #[test]
    fn steps_added_after_the_state_of_play_make_it_stale() {
        let mut pr = Project::new("");
        pr.add_step("A : faire", "ia");
        // None written: nothing to be out of date.
        assert!(pr.stale_summary_note().is_none());
        pr.set_summary("- fait", "ia");
        pr.steps[0].created = pr.summary_updated - 10;
        assert_eq!(pr.steps_since_summary(), 0);
        let id = pr.add_step("B : faire", "ia");
        pr.steps[1].created = pr.summary_updated + 10;
        assert_eq!(pr.steps_since_summary(), 1);
        assert!(pr.stale_summary_note().is_some());
        // A status change alone doesn't count, and writing it again clears the note.
        pr.set_step_status(&id, StepStatus::Done);
        assert_eq!(pr.steps_since_summary(), 1);
        pr.steps[1].created = pr.summary_updated;
        assert!(pr.stale_summary_note().is_none());
    }

    #[test]
    fn structured_summary() {
        let s = summary_from_parts(&["- [x] **Modèle**".into()], &[], &["Accès API".into()], "");
        assert_eq!(s, "### Fait\n- **Modèle**\n\n### Bloquants\n- Accès API");
    }

    /// The folded state of play: the first item of each section, plain, and how many
    /// follow; « more » as soon as some text isn't in the three lines.
    #[test]
    fn the_state_of_play_folds_to_three_lines() {
        let s = summary_from_parts(
            &["**Modèle** prêt".into(), "Tests".into(), "Docs".into()],
            &["Calibrage".into()],
            &[],
            "",
        );
        let d = summary_digest(&s).unwrap();
        assert_eq!(d.lines[0], Some(("Modèle prêt".into(), 2)));
        assert_eq!(d.lines[1], Some(("Calibrage".into(), 0)));
        assert_eq!(d.lines[2], None);
        assert!(d.more);
        // One item each, nothing else: the three lines say it all.
        let d = summary_digest("### Done\n- A\n\n### In progress\n- B\n\n### Blockers\n- None.")
            .unwrap();
        assert_eq!(d.lines[2], Some(("None.".into(), 0)));
        assert!(!d.more);
        // Notes after the lists, or another section, are behind « see more ».
        assert!(summary_digest("### Fait\n- A\n\nUne note.").unwrap().more);
        assert!(
            summary_digest("### Fait\n- A\n\n### Leçons\n- B")
                .unwrap()
                .more
        );
        // Free text without the sections: no digest, shown as written.
        assert!(summary_digest("Tout avance.\n- point").is_none());
        assert!(summary_digest("").is_none());
    }

    #[test]
    fn only_shared_projects_leave() {
        let mut ws = Workspace::default();
        let a = ws.create_project("Partagé", "");
        let sub = ws.create_page("Doc", Some(a.clone()));
        let b = ws.create_project("Privé", "");
        ws.create_page("Notes perso", None);
        ws.page_mut(&a).unwrap().project.as_mut().unwrap().shared = true;
        for (pid, txt) in [(&a, "salut"), (&b, "secret")] {
            ws.chat.insert(
                txt.into(),
                crate::model::ChatMsg {
                    id: txt.into(),
                    project: pid.clone(),
                    author: "moi".into(),
                    author_id: String::new(),
                    text: txt.into(),
                    at: 1,
                },
            );
        }
        let out = ws.shared_copy();
        let ids: Vec<&str> = out.pages.iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&a.as_str()) && ids.contains(&sub.as_str()));
        assert_eq!(out.pages.len(), 2);
        assert_eq!(out.chat.len(), 1);
        assert!(out.chat.contains_key("salut"));
        // Local copy: new ids, private, and its tree follows.
        let c = ws.local_copy(&a).unwrap();
        let copy = ws.page(&c).unwrap();
        assert!(!copy.project.as_ref().unwrap().shared);
        assert!(copy.title.ends_with("(copie locale)"));
        assert_eq!(ws.children(Some(&c)).len(), 1);
        assert!(!ws.shared_ids().contains(&c));
    }

    /// A shared project leaves this computer without its folder, its AI sessions and its
    /// launch choices; its steps, state of play and pages go out; ours stay as they were.
    #[test]
    fn a_shared_project_leaves_without_what_is_ours() {
        let mut ws = Workspace::default();
        let a = ws.create_project("Partagé", "");
        let sub = ws.create_page("Doc", Some(a.clone()));
        {
            let p = ws.page_mut(&a).unwrap().project.as_mut().unwrap();
            p.shared = true;
            p.folder = "/Users/moi/code/app".into();
            p.commit_to_main = true;
            p.session_limit = Some(95.0);
            p.launch = Some(LaunchPrefs {
                commits: true,
                endless: true,
                end: Default::default(),
                agent: None, model: String::new(), saving: Default::default(), auto_agent: false,
                mode: SessionMode::Auto,
            });
            p.sessions.push(SessionRef {
                tool: "claude-code".into(),
                id: "abc".into(),
                title: String::new(),
                location: "/Users/moi/.claude/x.jsonl".into(),
                started: 1,
                last_activity: 2,
            });
            p.sessions_cleared = 5;
            p.summary = "État partagé".into();
        }
        let out = ws.shared_copy();
        let sent = out
            .pages
            .iter()
            .find(|p| p.id == a)
            .unwrap()
            .project
            .as_ref()
            .unwrap();
        assert!(sent.folder.is_empty() && !sent.commit_to_main);
        assert_eq!(
            (
                sent.session_limit,
                sent.launch.clone(),
                sent.sessions.len(),
                sent.sessions_cleared
            ),
            (None, None, 0, 0)
        );
        assert!(sent.shared);
        assert_eq!(sent.summary, "État partagé");
        assert!(out.pages.iter().any(|p| p.id == sub));
        // Nothing of the JSON that goes out names the folder nor the session file.
        let json = serde_json::to_string(&out).unwrap();
        assert!(!json.contains("/Users/moi"), "{json}");
        // Ours is untouched.
        let ours = ws.page(&a).unwrap().project.as_ref().unwrap();
        assert_eq!(ours.folder, "/Users/moi/code/app");
        assert_eq!((ours.session_limit, ours.sessions.len()), (Some(95.0), 1));
    }

    /// Messages received: only for a project shared here, once, cut to size.
    #[test]
    fn only_shared_discussions_come_in() {
        use crate::model::ChatMsg;
        let mut ws = Workspace::default();
        let shared = ws.create_project("Partagé", "");
        ws.page_mut(&shared)
            .unwrap()
            .project
            .as_mut()
            .unwrap()
            .shared = true;
        let private = ws.create_project("Privé", "");
        let msg = |id: &str, project: &str, text: String| ChatMsg {
            id: id.into(),
            project: project.into(),
            author: "Camille\nseconde ligne".into(),
            author_id: "ia:Maison".into(),
            text,
            at: 1,
        };
        let n = ws.accept_chat(vec![
            msg("a", &shared, "salut".into()),
            msg("b", &private, "intrus".into()),
            msg("c", "inconnu", "intrus".into()),
            msg("", &shared, "sans id".into()),
            msg("d", &shared, "x".repeat(RECEIVED_CHAT_MAX + 500)),
        ]);
        assert_eq!(n, 2);
        assert!(ws.chat.contains_key("a") && ws.chat.contains_key("d"));
        assert!(!ws.chat.contains_key("b") && !ws.chat.contains_key("c"));
        assert_eq!(ws.chat["a"].author, "Camille");
        assert!(ws.chat["a"].author_id.is_empty(), "an AI doesn't write here");
        assert_eq!(ws.chat["d"].text.chars().count(), RECEIVED_CHAT_MAX + 1);
        // Already known: not taken again, not replaced.
        assert_eq!(ws.accept_chat(vec![msg("a", &shared, "changé".into())]), 0);
        assert_eq!(ws.chat["a"].text, "salut");
    }

    #[test]
    fn only_shared_pages_come_in() {
        let mut ws = Workspace::default();
        let folder = ws.create_page("Dossier privé", None);
        let a = ws.create_project("Partagé", "");
        ws.page_mut(&a).unwrap().parent = Some(folder.clone());
        ws.page_mut(&a).unwrap().project.as_mut().unwrap().shared = true;
        let doc = ws.create_page("Doc", Some(a.clone()));
        let b = ws.create_project("Privé", "");
        let notes = ws.create_page("Notes perso", None);
        let edited = |id: &str| {
            let mut p = ws.page(id).unwrap().clone();
            p.title = "changé".into();
            p
        };
        let (pa, pdoc, pb, pnotes, pfolder) = (
            edited(&a),
            edited(&doc),
            edited(&b),
            edited(&notes),
            edited(&folder),
        );
        // A shared page moved under a private one.
        let mut moved = pdoc.clone();
        moved.parent = Some(b.clone());
        // New pages: under a shared page (even one arriving later in the batch), under a
        // private page, at the top level, a private project, a shared project.
        let child = |id: &str, parent: &str| Page {
            id: id.into(),
            parent: Some(parent.into()),
            ..Page::new("x", None)
        };
        let mut new_shared = Page::new("Autre projet", None);
        new_shared.id = "np".into();
        new_shared.project = Some(Project {
            shared: true,
            ..Project::new("")
        });
        let mut new_private = new_shared.clone();
        new_private.id = "npp".into();
        new_private.project.as_mut().unwrap().shared = false;
        let incoming = vec![
            child("n2", "n1"),
            child("n1", &doc),
            child("evil", &b),
            Page {
                id: "top".into(),
                ..Page::new("x", None)
            },
            child("under-np", "np"),
            new_shared,
            new_private,
            pa,
            pdoc,
            pb,
            pnotes,
            pfolder,
        ];
        let got: Vec<String> = ws
            .accept_remote(incoming)
            .into_iter()
            .map(|p| p.id)
            .collect();
        for id in [a.as_str(), doc.as_str(), "n1", "n2", "np", "under-np"] {
            assert!(got.iter().any(|g| g == id), "{id} refusée");
        }
        for id in [
            b.as_str(),
            notes.as_str(),
            folder.as_str(),
            "evil",
            "top",
            "npp",
        ] {
            assert!(!got.iter().any(|g| g == id), "{id} acceptée");
        }
        assert!(ws.accept_remote(vec![moved]).is_empty());
        // Deletions: shared pages and unknown ids, never a private page whose id they know.
        let del: std::collections::BTreeMap<String, u64> = [&doc, &b, &notes, &folder]
            .iter()
            .map(|i| (i.to_string(), 5))
            .chain([("inconnue".to_string(), 5)])
            .collect();
        let kept: Vec<String> = ws.accept_remote_deletions(del).into_keys().collect();
        assert!(kept.contains(&doc) && kept.contains(&"inconnue".to_string()));
        assert!(!kept.contains(&b) && !kept.contains(&notes) && !kept.contains(&folder));
    }

    #[test]
    fn status_names() {
        assert_eq!(
            ProjectStatus::from_name("en pause"),
            Some(ProjectStatus::Paused)
        );
        assert_eq!(ProjectStatus::from_name("done"), Some(ProjectStatus::Done));
        assert_eq!(StepStatus::from_name("doing"), Some(StepStatus::Doing));
    }

    #[test]
    fn names_ignore_case_and_outer_spaces() {
        assert_eq!(StepStatus::from_name(" À FAIRE "), Some(StepStatus::Todo));
        assert_eq!(StepPriority::from_name("High"), Some(StepPriority::High));
        assert_eq!(StepPriority::from_name("basse\n"), Some(StepPriority::Low));
        assert_eq!(StepPriority::from_name("urgent"), None);
        assert_eq!(ProjectStatus::from_name(""), None);
    }

    #[test]
    fn old_files_still_load() {
        // A workspace written by Notes libres (no `project` field) loads unchanged.
        let ws: Workspace =
            serde_json::from_str(r#"{"pages":[{"id":"a","title":"T","created":1,"updated":1}]}"#)
                .unwrap();
        assert!(ws.pages[0].project.is_none());
        assert!(ws.projects().is_empty());
    }

    /// A project saved before decisions existed still loads; decisions survive a round trip.
    #[test]
    fn decisions_default_to_empty_and_round_trip() {
        let old: Project = serde_json::from_str(r#"{"folder":"~/x","summary":"s"}"#).unwrap();
        assert!(old.decisions.is_empty());
        let mut p = old;
        p.decisions.push(Decision {
            id: "d1".into(),
            text: "Choix **A** : plus simple".into(),
            author: "Marie".into(),
            ai: "claude-code · opus".into(),
            at: 42,
        });
        let json = serde_json::to_string(&p).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back.decisions, p.decisions);
        let empty = serde_json::to_string(&Project::default()).unwrap();
        assert!(!empty.contains("decisions"));
    }

    #[test]
    fn new_tasks_ask_by_default_and_the_choice_is_kept_here_only() {
        // Written before the setting, or by a version with another choice: the default.
        for json in ["{}", r#"{"new_tasks":"plus-tard"}"#, r#"{"new_tasks":7}"#] {
            let pr: Project = serde_json::from_str(json).unwrap();
            assert_eq!(pr.new_tasks, NewTasks::Ask, "{json}");
            let back = serde_json::to_value(&pr).unwrap();
            assert!(back.get("new_tasks").is_none(), "{json}");
        }
        for choice in NewTasks::ALL {
            let mut pr = Project::default();
            pr.new_tasks = choice;
            let json = serde_json::to_string(&pr).unwrap();
            let back: Project = serde_json::from_str(&json).unwrap();
            assert_eq!(back.new_tasks, choice, "{json}");
            // Another member's copy never changes it, and ours doesn't leave.
            let mut theirs = Project::default();
            theirs.new_tasks = NewTasks::Auto;
            theirs.keep_local(Some(&pr));
            assert_eq!(theirs.new_tasks, choice);
            pr.strip_local();
            assert_eq!(pr.new_tasks, NewTasks::Ask);
        }
    }

    /// Two copies each add a decision: after the merge, both have both, once, by date.
    #[test]
    fn keep_local_unites_decisions() {
        let dec = |id: &str, at: u64| Decision {
            id: id.into(),
            text: format!("t{id}"),
            at,
            ..Default::default()
        };
        let mut ours = Project::default();
        ours.decisions = vec![dec("common", 10), dec("mine", 30)];
        let mut theirs = Project::default();
        theirs.decisions = vec![dec("common", 10), dec("yours", 20)];

        let mut merged = theirs.clone();
        merged.keep_local(Some(&ours));
        let ids: Vec<_> = merged.decisions.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["common", "yours", "mine"]);

        // Merging again changes nothing; a new project here takes theirs too.
        assert!(!merged.merge_decisions(&theirs.decisions));
        let mut fresh = theirs.clone();
        fresh.keep_local(None);
        assert_eq!(fresh.decisions.len(), 2);
    }
}
