//! Data model: a workspace made of nested pages, each page made of blocks,
//! and optionally holding a database (table / board / list views).

pub use crate::project::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// The hybrid clock (ms). Each call steps it by at least one, so asked more than a thousand
/// times a second (each session's row, every frame) it used to run minutes ahead of the
/// real time after a while, and a session suspended until a quota reset started again
/// before the reset. Its lead from these steps is now capped (`LEAD_MAX_MS`).
struct Clock {
    now: std::sync::atomic::AtomicU64,
    /// The latest time seen from another computer.
    seen: std::sync::atomic::AtomicU64,
}

impl Clock {
    const fn new() -> Clock {
        use std::sync::atomic::AtomicU64;
        Clock { now: AtomicU64::new(0), seen: AtomicU64::new(0) }
    }
}

/// The app's clock. In the tests, one per thread: a test that draws many rows takes its clock
/// to the cap, and the tests beside it would get equal stamps.
fn with_clock<T>(f: impl FnOnce(&Clock) -> T) -> T {
    #[cfg(not(test))]
    {
        static CLOCK: Clock = Clock::new();
        f(&CLOCK)
    }
    #[cfg(test)]
    {
        thread_local!(static CLOCK: Clock = const { Clock::new() });
        CLOCK.with(f)
    }
}

/// How far ahead of the real (or seen) time the steps of one per call may take the clock;
/// past it, the clock waits for the real time (equal stamps rather than a drift).
const LEAD_MAX_MS: u64 = 1000;

/// The computer's own time (ms since 1970), whatever was seen from other computers: for
/// what must happen at a real time, such as starting again once a quota has reset.
pub fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Milliseconds since 1970, never going backwards and never behind a time seen from another
/// computer (a hybrid clock), so "most recent edit wins" holds even if clocks differ a little.
pub fn now_ms() -> u64 {
    use std::sync::atomic::Ordering;
    with_clock(|clock| {
        let base = wall_ms().max(clock.seen.load(Ordering::SeqCst));
        let mut cur = clock.now.load(Ordering::SeqCst);
        loop {
            let next = clock_step(cur, base);
            match clock.now.compare_exchange(cur, next, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return next,
                Err(v) => cur = v,
            }
        }
    })
}

/// The clock's next value from `cur`, `base` being the real (or seen) time: one more, up to
/// `LEAD_MAX_MS` ahead of `base`.
fn clock_step(cur: u64, base: u64) -> u64 {
    if cur < base + LEAD_MAX_MS {
        base.max(cur + 1)
    } else {
        cur
    }
}

/// Note a time received from another computer.
pub fn observe_clock(t: u64) {
    use std::sync::atomic::Ordering;
    with_clock(|clock| {
        clock.seen.fetch_max(t, Ordering::SeqCst);
        clock.now.fetch_max(t, Ordering::SeqCst);
    });
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..12].to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Paragraph,
    Heading1,
    Heading2,
    Heading3,
    Todo,
    Bullet,
    Numbered,
    Toggle,
    Quote,
    Callout,
    Code,
    Table,
    Database,
    Divider,
    PageLink,
    /// A live block: its content comes from Orchestra (the project's steps, its versions…),
    /// drawn afresh each time, never from the block's text. `extra` holds its `LiveKind`'s
    /// name. Not in `ALL`: it is not a text kind a line can be turned into.
    Live,
}

/// What a live block (`BlockKind::Live`) shows. Stored by name in the block's `extra`, so
/// a page written by a newer Orchestra keeps a block it doesn't know yet (`Block::live`
/// gives None) instead of losing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LiveKind {
    /// What the person wants to obtain (`Project::goal`), written by them in the block: where
    /// the maestro starts from. Optional, like Watch: never put on the page by Orchestra
    /// itself, but every project template starts with it.
    Goal,
    /// The project's state of play, with its decisions.
    Summary,
    /// The project's steps.
    Steps,
    /// What happens on the project: the AIs' questions, their sessions and reports, and the
    /// team's discussion.
    Activity,
    /// The project's Git versions, with all their actions (commit, push, branches,
    /// releases…). Not in `SEEDED`: it is only put on the page when the folder is a Git
    /// repository (`Page::seed_versions_block`).
    Versions,
    /// Known vulnerabilities of the project's dependencies (the « Veille CVE » card).
    /// Optional, like the two below: never put on the page by Orchestra, only by the person.
    Watch,
    /// An AI's short outside opinion on the project (the « Regard extérieur » card).
    Review,
    /// What the project's « Leçons » page says (`Workspace::lessons`).
    Lessons,
    /// The project's pages (the « Pages » card). Optional, like the three above.
    Pages,
    /// The project's members (the « Membres » card). Put on the page by itself only when
    /// the project has members (`Page::seed_members_block`).
    Members,
}

impl LiveKind {
    pub const ALL: [LiveKind; 10] = [
        LiveKind::Goal,
        LiveKind::Summary,
        LiveKind::Steps,
        LiveKind::Activity,
        LiveKind::Versions,
        LiveKind::Watch,
        LiveKind::Review,
        LiveKind::Lessons,
        LiveKind::Pages,
        LiveKind::Members,
    ];

    /// Those Orchestra puts on a project page by itself (`Page::seed_live_blocks`), in the
    /// order they come at the top of its text.
    pub const SEEDED: [LiveKind; 3] = [LiveKind::Summary, LiveKind::Steps, LiveKind::Activity];

    /// The name stored in the block.
    pub fn name(self) -> &'static str {
        match self {
            LiveKind::Goal => "goal",
            LiveKind::Summary => "summary",
            LiveKind::Steps => "steps",
            LiveKind::Activity => "activity",
            LiveKind::Versions => "versions",
            LiveKind::Watch => "watch",
            LiveKind::Review => "review",
            LiveKind::Lessons => "lessons",
            LiveKind::Pages => "pages",
            LiveKind::Members => "members",
        }
    }

    pub fn from_name(s: &str) -> Option<LiveKind> {
        let s = s.trim();
        LiveKind::ALL.into_iter().find(|k| k.name() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            LiveKind::Goal => crate::tr!("Objectif", "Goal"),
            LiveKind::Summary => crate::tr!("État des lieux", "Current state"),
            LiveKind::Steps => crate::tr!("Étapes", "Steps"),
            LiveKind::Activity => crate::tr!("Activité", "Activity"),
            LiveKind::Versions => crate::tr!("Versions", "Versions"),
            LiveKind::Watch => crate::tr!("Veille CVE", "CVE watch"),
            LiveKind::Review => crate::tr!("Regard extérieur", "Outside view"),
            LiveKind::Lessons => crate::tr!("Leçons", "Lessons"),
            LiveKind::Pages => crate::tr!("Pages", "Pages"),
            LiveKind::Members => crate::tr!("Membres", "Members"),
        }
    }
}

impl BlockKind {
    pub const ALL: [BlockKind; 15] = [
        BlockKind::Paragraph,
        BlockKind::Heading1,
        BlockKind::Heading2,
        BlockKind::Heading3,
        BlockKind::Todo,
        BlockKind::Bullet,
        BlockKind::Numbered,
        BlockKind::Toggle,
        BlockKind::Quote,
        BlockKind::Callout,
        BlockKind::Code,
        BlockKind::Table,
        BlockKind::Database,
        BlockKind::Divider,
        BlockKind::PageLink,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BlockKind::Paragraph => crate::tr!("Texte", "Text"),
            BlockKind::Heading1 => crate::tr!("Titre 1", "Heading 1"),
            BlockKind::Heading2 => crate::tr!("Titre 2", "Heading 2"),
            BlockKind::Heading3 => crate::tr!("Titre 3", "Heading 3"),
            BlockKind::Todo => crate::tr!("Liste de tâches", "To-do list"),
            BlockKind::Bullet => crate::tr!("Liste à puces", "Bulleted list"),
            BlockKind::Numbered => crate::tr!("Liste numérotée", "Numbered list"),
            BlockKind::Toggle => crate::tr!("Menu dépliant", "Toggle list"),
            BlockKind::Quote => crate::tr!("Citation", "Quote"),
            BlockKind::Callout => crate::tr!("Encadré", "Callout"),
            BlockKind::Code => "Code",
            BlockKind::Table => crate::tr!("Tableau", "Table"),
            BlockKind::Database => crate::tr!("Base de données", "Database"),
            BlockKind::Divider => crate::tr!("Séparateur", "Divider"),
            BlockKind::PageLink => "Page",
            BlockKind::Live => crate::tr!("Bloc vivant", "Live block"),
        }
    }

    /// Words accepted after "/" to pick this kind (French and English).
    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            BlockKind::Paragraph => &["texte", "text", "paragraphe"],
            BlockKind::Heading1 => &["titre1", "h1", "heading1", "titre 1"],
            BlockKind::Heading2 => &["titre2", "h2", "heading2", "titre 2"],
            BlockKind::Heading3 => &["titre3", "h3", "heading3", "titre 3"],
            BlockKind::Todo => &["todo", "tache", "tâche", "case"],
            BlockKind::Bullet => &["puce", "bullet", "liste"],
            BlockKind::Numbered => &["numero", "numéro", "numbered", "1."],
            BlockKind::Toggle => &["toggle", "depliant", "dépliant", "menu", "liste dépliante"],
            BlockKind::Quote => &["citation", "quote"],
            BlockKind::Callout => &["encadre", "encadré", "callout"],
            BlockKind::Code => &["code"],
            BlockKind::Table => &["tableau", "table", "grille", "grid"],
            BlockKind::Database => &["base", "database", "bdd"],
            BlockKind::Divider => &["separateur", "séparateur", "divider", "---"],
            BlockKind::PageLink => &["page", "souspage", "sous-page"],
            BlockKind::Live => &[],
        }
    }

    pub fn from_name(s: &str) -> Option<BlockKind> {
        let s = s.trim().to_lowercase();
        BlockKind::ALL.into_iter().find(|k| {
            serde_json::to_value(k)
                .ok()
                .and_then(|v| v.as_str().map(|x| x == s))
                == Some(true)
                || k.keywords().contains(&s.as_str())
                || k.label().to_lowercase() == s
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightColor {
    Yellow,
    Green,
    Blue,
    Pink,
    Purple,
}

impl HighlightColor {
    pub const ALL: [Self; 5] = [
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Pink,
        Self::Purple,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Yellow => crate::tr!("Jaune", "Yellow"),
            Self::Green => crate::tr!("Vert", "Green"),
            Self::Blue => crate::tr!("Bleu", "Blue"),
            Self::Pink => crate::tr!("Rose", "Pink"),
            Self::Purple => crate::tr!("Violet", "Purple"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    pub kind: BlockKind,
    #[serde(default)]
    pub text: String,
    /// Todo: ticked. Toggle: open.
    #[serde(default)]
    pub checked: bool,
    /// Toggle: hidden content. PageLink: target page id.
    #[serde(default)]
    pub extra: String,
    /// Nesting level (Tab / Shift+Tab), drawn 26 px further right per level.
    #[serde(default)]
    pub indent: u8,
    /// The colour of its whole text (a color this version doesn't know: none).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub highlight: Option<HighlightColor>,
    /// The coloured passages of its text (highlight.rs), over `highlight`.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub passages: Vec<crate::highlight::Passage>,
    /// Editable cells for a classic page table.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table: Vec<Vec<String>>,
    /// The width of each column of `table` the person set, 0 for those that share the room
    /// left. Shorter than the row, or empty: the same as 0.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub table_widths: Vec<f32>,
    /// An embedded database shown at this block's position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database: Option<Database>,
    /// Last edit of this block, for merging edits block by block.
    #[serde(default)]
    pub updated: u64,
    /// A team space: the text as a CRDT document (crdt.rs), so edits of the same block by
    /// several people are merged character by character. None elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crdt: Option<String>,
}

impl Block {
    pub fn new(kind: BlockKind, text: impl Into<String>) -> Self {
        Block {
            id: new_id(),
            kind,
            text: text.into(),
            checked: false,
            extra: String::new(),
            indent: 0,
            highlight: None,
            passages: Vec::new(),
            table: Vec::new(),
            table_widths: Vec::new(),
            database: None,
            updated: now_ms(),
            crdt: None,
        }
    }

    pub fn new_table() -> Self {
        let mut block = Self::new(BlockKind::Table, "");
        block.table = vec![vec![String::new(); 2]; 2];
        block
    }

    /// A live block showing `kind`.
    pub fn new_live(kind: LiveKind) -> Self {
        let mut block = Self::new(BlockKind::Live, "");
        block.extra = kind.name().to_string();
        block
    }

    /// What this live block shows: None for any other block, or a live block of a kind
    /// this version of Orchestra doesn't know.
    pub fn live(&self) -> Option<LiveKind> {
        (self.kind == BlockKind::Live)
            .then(|| LiveKind::from_name(&self.extra))
            .flatten()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColumnKind {
    /// Also what a kind of column this version doesn't know reads as: its cells stay text.
    #[default]
    Text,
    Number,
    Select,
    Checkbox,
    Date,
}

impl ColumnKind {
    pub const ALL: [ColumnKind; 5] = [
        ColumnKind::Text,
        ColumnKind::Number,
        ColumnKind::Select,
        ColumnKind::Checkbox,
        ColumnKind::Date,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ColumnKind::Text => crate::tr!("Texte", "Text"),
            ColumnKind::Number => crate::tr!("Nombre", "Number"),
            ColumnKind::Select => crate::tr!("Sélection", "Select"),
            ColumnKind::Checkbox => crate::tr!("Case à cocher", "Checkbox"),
            ColumnKind::Date => "Date",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub id: String,
    pub name: String,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub kind: ColumnKind,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    /// Column id -> value (checkbox: "true"/"false").
    #[serde(default)]
    pub cells: BTreeMap<String, String>,
    /// The page that holds this row's own content, once opened.
    #[serde(default)]
    pub page: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DbView {
    #[default]
    Table,
    Board,
    List,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Database {
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub columns: Vec<Column>,
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub rows: Vec<Row>,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub view: DbView,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub sort: Option<(String, bool)>,
    #[serde(default)]
    pub filter: String,
}

impl Database {
    pub fn new_default() -> Self {
        let name = Column {
            id: new_id(),
            name: crate::tr!("Nom", "Name").into(),
            kind: ColumnKind::Text,
            options: vec![],
        };
        let status = Column {
            id: new_id(),
            name: crate::tr!("Statut", "Status").into(),
            kind: ColumnKind::Select,
            options: vec![
                crate::tr!("À faire", "To do").into(),
                crate::tr!("En cours", "In progress").into(),
                crate::tr!("Terminé", "Done").into(),
            ],
        };
        let date = Column {
            id: new_id(),
            name: "Date".into(),
            kind: ColumnKind::Date,
            options: vec![],
        };
        let mut db = Database {
            columns: vec![name, status, date],
            rows: vec![],
            view: DbView::Table,
            sort: None,
            filter: String::new(),
        };
        db.add_row(crate::tr!("Première ligne", "First row"));
        db
    }

    pub fn title_col(&self) -> Option<&Column> {
        self.columns.first()
    }

    pub fn add_row(&mut self, title: &str) -> String {
        let mut row = Row {
            id: new_id(),
            cells: BTreeMap::new(),
            page: None,
        };
        if let Some(c) = self.columns.first() {
            row.cells.insert(c.id.clone(), title.to_string());
        }
        if let Some(c) = self.columns.iter().find(|c| c.kind == ColumnKind::Select)
            && let Some(o) = c.options.first()
        {
            row.cells.insert(c.id.clone(), o.clone());
        }
        let id = row.id.clone();
        self.rows.push(row);
        id
    }

    pub fn row_title(&self, row: &Row) -> String {
        self.title_col()
            .and_then(|c| row.cells.get(&c.id).cloned())
            .unwrap_or_default()
    }

    pub fn column_by_name(&self, name: &str) -> Option<&Column> {
        let n = name.to_lowercase();
        self.columns
            .iter()
            .find(|c| c.name.to_lowercase() == n || c.id == name)
    }

    /// The column a Kanban groups by: the « Statut » (« Status ») selection, else the first
    /// selection.
    pub fn status_col(&self) -> Option<&Column> {
        let select = |c: &&Column| c.kind == ColumnKind::Select;
        self.columns
            .iter()
            .filter(select)
            .find(|c| ["statut", "status"].contains(&c.name.trim().to_lowercase().as_str()))
            .or_else(|| self.columns.iter().find(select))
    }

    /// What `row` holds in the first column named one of `names` (any case), if not empty.
    pub fn cell_named<'a>(&self, row: &'a Row, names: &[&str]) -> Option<&'a str> {
        let col = self.columns.iter().find(|c| {
            let n = c.name.trim().to_lowercase();
            names.iter().any(|w| n == *w)
        })?;
        row.cells
            .get(&col.id)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
    }

    /// Rows after the filter text and sort setting are applied (indexes into `rows`).
    pub fn visible_rows(&self) -> Vec<usize> {
        let f = self.filter.trim().to_lowercase();
        let mut idx: Vec<usize> = (0..self.rows.len())
            .filter(|&i| {
                f.is_empty()
                    || self.rows[i]
                        .cells
                        .values()
                        .any(|v| v.to_lowercase().contains(&f))
            })
            .collect();
        if let Some((col, asc)) = &self.sort {
            let kind = self.columns.iter().find(|c| &c.id == col).map(|c| c.kind);
            idx.sort_by(|&a, &b| {
                let va = self.rows[a].cells.get(col).cloned().unwrap_or_default();
                let vb = self.rows[b].cells.get(col).cloned().unwrap_or_default();
                let o = if kind == Some(ColumnKind::Number) {
                    let na = va
                        .trim()
                        .replace(',', ".")
                        .parse::<f64>()
                        .unwrap_or(f64::MIN);
                    let nb = vb
                        .trim()
                        .replace(',', ".")
                        .parse::<f64>()
                        .unwrap_or(f64::MIN);
                    na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal)
                } else {
                    va.to_lowercase().cmp(&vb.to_lowercase())
                };
                if *asc { o } else { o.reverse() }
            });
        }
        idx
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub parent: Option<String>,
    /// A block this version can't read (a kind of block added by a newer or another version,
    /// for instance) is left out rather than failing the whole page (`lenient`).
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub database: Option<Database>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub trashed: bool,
    /// When the page went to the trash (0: not there, or put there by an older version),
    /// and who put it there (on the page put there, not its sub-pages). See trash.rs.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub trashed_at: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub trashed_by: String,
    #[serde(default)]
    pub full_width: bool,
    pub created: u64,
    pub updated: u64,
    /// Blocks removed from this page: id -> time, so a merge doesn't bring them back.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub deleted_blocks: BTreeMap<String, u64>,
    /// A team space: the order of the blocks as a CRDT document (crdt.rs), so blocks moved
    /// by several people at once are all moved. None elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_crdt: Option<String>,
    /// The comment threads of the page's blocks (see `Comment`): comment id -> comment,
    /// deleted ones included so a merge doesn't bring them back.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::lenient::map"
    )]
    pub comments: BTreeMap<String, Comment>,
    /// Set when this page is an AI project (see `Project`). Unreadable by this version: the
    /// page still opens, as a plain page.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub project: Option<Project>,
    /// Set when this page mirrors a file of a project (README, docs…), see docs.rs.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub source: Option<crate::docs::PageSource>,
}

impl Page {
    pub fn new(title: impl Into<String>, parent: Option<String>) -> Self {
        let t = now_ms();
        Page {
            id: new_id(),
            title: title.into(),
            icon: String::new(),
            parent,
            blocks: vec![Block::new(BlockKind::Paragraph, "")],
            database: None,
            favorite: false,
            trashed: false,
            trashed_at: 0,
            trashed_by: String::new(),
            full_width: false,
            created: t,
            updated: t,
            deleted_blocks: BTreeMap::new(),
            order_crdt: None,
            comments: BTreeMap::new(),
            project: None,
            source: None,
        }
    }

    pub fn display_title(&self) -> String {
        if self.title.trim().is_empty() {
            "Sans titre".to_string()
        } else {
            self.title.clone()
        }
    }

    pub fn touch(&mut self) {
        self.updated = now_ms();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorKind {
    /// Real time: host on this computer or join another one.
    Live,
    /// Also what the removed connectors (shared folder, own command) of older files read as
    /// (`serde(other)` has to be on the last variant).
    #[default]
    #[serde(other)]
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct CollabSettings {
    #[serde(default)]
    pub connector: ConnectorKind,
    #[serde(default)]
    pub author: String,
    /// Live: true to host here, false to join `live_address`.
    #[serde(default)]
    pub live_host: bool,
    #[serde(default)]
    pub live_address: String,
    #[serde(default)]
    pub live_port: u16,
    /// Hosting: the person invited is away, so the link holds `live_remote_address` rather
    /// than this computer's address on the local network.
    #[serde(default)]
    pub live_remote: bool,
    /// The address that leads here from afar, as typed (see `invite::remote_address`).
    #[serde(default)]
    pub live_remote_address: String,
    /// Kept in the Keychain (secret.rs), never written to workspace.json: read from it only
    /// to move the code of older versions there.
    #[serde(default, skip_serializing)]
    pub live_code: String,
    /// Live was switched on (it starts again with the app).
    #[serde(default)]
    pub live_on: bool,
    /// This computer runs the team space's server from the app (it starts again with it).
    #[serde(default)]
    pub server_on: bool,
    /// That server's port (0: `team::DEFAULT_PORT`).
    #[serde(default)]
    pub server_port: u16,
    /// The space of this computer's list that is a copy of that server's.
    #[serde(default)]
    pub server_space: String,
}

/// What Orchestra did with the skills that would suit a project, in all of them. No longer a
/// setting: each project has its own (`skills::picker`), which this one is turned into when a
/// space is first opened by this version. Read, never changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSuggest {
    /// « Je choisis »: nothing is looked for nor suggested.
    Choose,
    /// « Me proposer »: a message in the inbox when a project is first opened, then when it
    /// changed much.
    #[default]
    Propose,
    /// « Activer seul »: those of a known author whose check found nothing are switched on in
    /// the project, the others proposed.
    Auto,
}

impl SkillSuggest {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Settings {
    #[serde(default)]
    pub dark: bool,
    /// The last version of Orchestra that had the « Screen Recording » permission. When a
    /// later version doesn't, its entry in System Settings is a stale one left by the update:
    /// see `screen::ensure_permission`.
    #[serde(default)]
    pub screen_granted_version: String,
    #[serde(default)]
    pub collab: CollabSettings,
    #[serde(default)]
    pub workspace_name: String,
    /// No longer written: the pages open while there were tabs, and which one was shown. Read
    /// (the first start after it reopens that page) and kept.
    #[serde(default)]
    pub open_tabs: Vec<String>,
    #[serde(default)]
    pub active_tab: usize,
    /// The screen shown last, reopened at start, and its page (names: `app/places.rs`). Empty:
    /// a file older than these fields.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_screen: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_page: String,
    /// Zoom factor; 0 means never set (default 1.0).
    #[serde(default)]
    pub zoom: f32,
    #[serde(default)]
    pub sidebar_hidden: bool,
    /// "system" (default, like Notion's "Use system setting"), "light" or "dark".
    #[serde(default)]
    pub theme: String,
    /// No longer used: the reminder card at the bottom of the former sidebar. Read and kept.
    #[serde(default)]
    pub hide_connect_card: bool,
    /// The tutorial has been offered once (it starts by itself on the first use only).
    #[serde(default)]
    pub tutorial_seen: bool,
    /// Set on the first use until the person answers which AI to use (app/first_run.rs), so
    /// the question comes back if Orchestra is quit before. Never set for older files.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ai_choice_pending: bool,
    /// The person was told, once, that the program of Claude Code's Rust plugin is missing
    /// (rust_analyzer.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rust_analyzer_told: bool,
    /// No longer used: the width of the former sidebar. Read and kept.
    #[serde(default)]
    pub sidebar_width: f32,
    /// Start with no tabs restored (the original's onStartup "default_page").
    #[serde(default)]
    pub start_fresh: bool,
    /// Terminals open in the dock, reopened at start (agents resume their conversation).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub open_terms: Vec<SavedTerm>,
    /// Don't plug the AIs found on this machine into the MCP server at start.
    #[serde(default)]
    pub no_auto_mcp: bool,
    /// AIs the person unplugged in the settings (by key): never plugged back automatically.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai_off: Vec<String>,
    /// The AIs the person added by hand (`own_ai`).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub own_ais: Vec<crate::own_ai::OwnAi>,
    /// AIs (by key) the person runs with an API key instead of their subscription. Absent:
    /// subscription, the default; the key itself is in the Keychain (secret.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai_api: Vec<String>,
    /// Crafting Apps (by `craft::CraftApp::id`) switched on in Settings › AI: their MCP
    /// server is offered to every AI alike. Absent: off, the default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub craft_on: Vec<String>,
    /// Settings › Messaging: the Telegram or Discord bot, off by default (its token is in
    /// the Keychain, see messaging.rs).
    #[serde(default)]
    pub messaging: crate::messaging::MessagingSettings,
    /// Who fills projects in and suggests their steps.
    #[serde(default, skip_serializing_if = "TextModel::is_unset")]
    pub text_model: TextModel,
    /// The AI for small tasks (commit messages, release notes, splitting a text into tasks),
    /// by its `sync::provider::Provider::id`. "": automatic, the default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub small_tasks_ai: String,
    /// Who does « Remplir avec l'IA », « Suggérer des étapes » and a project's conversation,
    /// each on its own (see `TaskAi`): "" automatic, `TaskAi::MODEL` the model of
    /// `text_model`, else an agent by its `sessions::Tool::name`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fill_ai: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub steps_ai: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chat_ai: String,
    #[serde(default)]
    pub orch: OrchSettings,
    /// Settings › AI « Raccourcir l'état du projet » turned off: the autonomous sessions get
    /// every text of `get_project_state` whole (state_cut.rs). Absent: shortened, the default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full_state: bool,
    /// Repository the updates come from (owner/name); empty: the one built in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub update_repo: String,
    #[serde(default)]
    pub no_update_check: bool,
    /// "" or "auto" (the system's language), "fr", "en".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// No longer used: « Nouvelle interface », while the former one could still be chosen.
    /// Read and kept, so that an older version opening the file finds its choice.
    #[serde(default)]
    pub new_ui: bool,
    /// No longer used: « Repli automatique » turned off while it was on by default. Read and
    /// kept, `nav_auto_fold` took its place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nav_keep_unfolded: bool,
    /// Settings › Preferences « Repli automatique »: on, the navigation
    /// column folds to its icons on the second level screens. Off by default: it stays
    /// unfolded on every screen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nav_auto_fold: bool,
    /// Skills « Refaire ce tri chaque mois »: the day (YYYY-MM-DD, local) of the last sort, or
    /// the one it was asked for, from which the next is counted (`skills::monthly`). Empty,
    /// the default: not asked for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub skill_sort_since: String,
    /// No longer a setting, see `SkillSuggest`. Read and kept.
    #[serde(
        default,
        skip_serializing_if = "SkillSuggest::is_default",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub skill_suggest: SkillSuggest,
    /// The person was told, once, that each project now says who chooses its skills
    /// (`skills::picker`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skill_picker_told: bool,
    /// The team discussion (discussion.rs): for each channel, how many messages of the others
    /// the person has seen here (`discussion::unread`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub discussion_read: std::collections::BTreeMap<String, usize>,
}

impl Settings {
    /// Takes from `other` what belongs to a space rather than to the person: the pages and the
    /// screen open in it, its reports and what was summed up of its days.
    pub fn take_place(&mut self, other: &Settings) {
        self.open_tabs = other.open_tabs.clone();
        self.active_tab = other.active_tab;
        self.last_screen = other.last_screen.clone();
        self.last_page = other.last_page.clone();
        self.orch.reports_page = other.orch.reports_page.clone();
        self.orch.last_daily = other.orch.last_daily.clone();
        self.orch.morning_digest = other.orch.morning_digest.clone();
    }

    /// The agent chosen for the small tasks (commit messages, release notes, splitting a
    /// text into tasks); None: automatic, or a choice this version doesn't know.
    pub fn small_tasks_choice(&self) -> Option<crate::sessions::Tool> {
        crate::sessions::Tool::from_name(&self.small_tasks_ai)
    }

    /// The agent to ask for a small task: the person's choice, else `prefer` (the caller's
    /// own, such as the agent that worked on the project last). Not installed: the next one.
    pub fn small_tasks_agent(
        &self,
        prefer: Option<crate::sessions::Tool>,
    ) -> Option<crate::sessions::Tool> {
        self.small_tasks_choice().or(prefer)
    }

    /// The choice kept for `task` (`fill_ai`, `steps_ai`, `chat_ai`).
    pub fn task_ai(&self, task: AiTask) -> TaskAi {
        TaskAi::from_key(match task {
            AiTask::Fill => &self.fill_ai,
            AiTask::Steps => &self.steps_ai,
            AiTask::Chat => &self.chat_ai,
        })
    }

    pub fn set_task_ai(&mut self, task: AiTask, choice: TaskAi) {
        let k = choice.key();
        match task {
            AiTask::Fill => self.fill_ai = k,
            AiTask::Steps => self.steps_ai = k,
            AiTask::Chat => self.chat_ai = k,
        }
    }

    /// Who answers `task`: (the agent to ask first, whether the model of `text_model` answers
    /// in their place). `prefer`: the caller's own agent (the one that worked on the project
    /// last). Automatic keeps the way it always was: the model when one is set, else the
    /// agents, `prefer` first. An agent chosen goes first; absent, another one answers.
    pub fn task_route(
        &self,
        task: AiTask,
        prefer: Option<crate::sessions::Tool>,
    ) -> (Option<crate::sessions::Tool>, bool) {
        match self.task_ai(task) {
            TaskAi::Auto => (prefer, !self.text_model.is_unset()),
            TaskAi::Model => (prefer, true),
            TaskAi::Agent(t) => (Some(t), false),
        }
    }

    /// Who splits a text into tasks, or sorts a request into teams: as `task_route`. It is
    /// proposing steps, and a small task too: the agent chosen for those goes first, and the
    /// model then doesn't answer.
    pub fn split_route(
        &self,
        prefer: Option<crate::sessions::Tool>,
    ) -> (Option<crate::sessions::Tool>, bool) {
        let (prefer, use_model) = self.task_route(AiTask::Steps, prefer);
        (
            self.small_tasks_agent(prefer),
            use_model && self.small_tasks_choice().is_none(),
        )
    }

    /// This AI (its `setup::Ai::key`) runs with an API key rather than the subscription.
    pub fn api_mode(&self, ai_key: &str) -> bool {
        self.ai_api.iter().any(|k| k == ai_key)
    }

    pub fn set_api_mode(&mut self, ai_key: &str, on: bool) {
        self.ai_api.retain(|k| k != ai_key);
        if on {
            self.ai_api.push(ai_key.to_string());
        }
    }

    /// This Crafting App (its `craft::CraftApp::id`) is switched on for all the AIs.
    pub fn craft_enabled(&self, app_id: &str) -> bool {
        self.craft_on.iter().any(|k| k == app_id)
    }

    pub fn set_craft_enabled(&mut self, app_id: &str, on: bool) {
        self.craft_on.retain(|k| k != app_id);
        if on {
            self.craft_on.push(app_id.to_string());
        }
    }
}

/// The three uses of an AI on a project that the person sets one by one (Settings › AI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiTask {
    /// « Remplir avec l'IA » (also when a project is added).
    Fill,
    /// « Suggérer des étapes », from the folder or from a text.
    Steps,
    /// The conversation of a project (right-hand panel).
    Chat,
}

impl AiTask {
    pub const ALL: [AiTask; 3] = [AiTask::Fill, AiTask::Steps, AiTask::Chat];
}

/// Who does an `AiTask`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskAi {
    /// Orchestra chooses: the model of `text_model` when one is set, else the agents found.
    Auto,
    /// The model of `text_model` (Ollama, Mistral's API…).
    Model,
    /// An agent on this computer, run on the person's subscription (no API key).
    Agent(crate::sessions::Tool),
}

impl TaskAi {
    pub const MODEL: &'static str = "model";

    /// The choices offered, in order.
    pub fn all() -> Vec<TaskAi> {
        use crate::sessions::Tool;
        let mut v = vec![TaskAi::Auto];
        v.extend([Tool::ClaudeCode, Tool::Codex, Tool::Vibe, Tool::Copilot].map(TaskAi::Agent));
        v.push(TaskAi::Model);
        v
    }

    /// Read back from the settings; a key this version doesn't know reads as automatic.
    pub fn from_key(k: &str) -> TaskAi {
        match k {
            Self::MODEL => TaskAi::Model,
            k => crate::sessions::Tool::from_name(k).map_or(TaskAi::Auto, TaskAi::Agent),
        }
    }

    pub fn key(self) -> String {
        match self {
            TaskAi::Auto => String::new(),
            TaskAi::Model => Self::MODEL.into(),
            TaskAi::Agent(t) => t.name().into(),
        }
    }
}

/// The model the person chose for « Fill in with the AI » and « Suggest steps », behind an
/// OpenAI-compatible address (`sync::openai`); its key, if any, is in the Keychain.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct TextModel {
    /// `openai::Service::id`; "": Claude Code or Codex do this work, the default.
    #[serde(default)]
    pub service: String,
    /// "": the service's usual address.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
}

impl TextModel {
    pub fn is_unset(&self) -> bool {
        self.service.is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct SavedTerm {
    pub title: String,
    pub cwd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmd: Option<String>,
    /// The added account `cmd` runs on (`accounts::Account::id`); empty: the usual one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
}

/// Values read from the original Notion 7.44.0 desktop code (app.asar, .webpack/main/index.js;
/// offsets are byte positions in that file). See MECHANICS.md.
pub mod original {
    /// DEFAULT_WINDOW_WIDTH / HEIGHT, module 772, offset 0xde480.
    pub const DEFAULT_WINDOW_WIDTH: f32 = 1320.0;
    pub const DEFAULT_WINDOW_HEIGHT: f32 = 860.0;
    /// MIN_WINDOW_WIDTH / HEIGHT (gt, mt), offset 0x9c8c.
    pub const MIN_WINDOW_WIDTH: f32 = 640.0;
    pub const MIN_WINDOW_HEIGHT: f32 = 480.0;
    /// ELECTRON_ZOOM_MINIMUM / MAXIMUM / INCREMENT / DEFAULT, offset 0x1be424.
    pub const ZOOM_MIN: f32 = 0.5;
    pub const ZOOM_MAX: f32 = 4.9;
    pub const ZOOM_STEP: f32 = 0.1;
    pub const ZOOM_DEFAULT: f32 = 1.0;
    /// TAB_BAR_HEIGHT_PX, offset 0x2c73: the strip over the screens, without tabs here.
    pub const TOP_STRIP_HEIGHT: f32 = 36.0;

    /// Clamp a zoom factor the way setZoom does, rounding to one decimal.
    pub fn clamp_zoom(z: f32) -> f32 {
        ((z.clamp(ZOOM_MIN, ZOOM_MAX)) * 10.0).round() / 10.0
    }

    /// Colour tokens (rgba) from the design tokens table, offsets 0x1a332e (text),
    /// 0x1a3a2e (light background), 0x1a3bf2 (dark background).
    pub mod light {
        pub const BACKGROUND: [u8; 3] = [255, 255, 255];
        pub const SIDEBAR: [u8; 3] = [249, 248, 247]; // background.secondary
        pub const TERTIARY: [u8; 3] = [240, 239, 237]; // background.tertiary
        pub const INTERACTIVE: [u8; 3] = [244, 243, 243];
        pub const TEXT: [u8; 3] = [44, 44, 43];
        pub const TEXT_SECONDARY: [u8; 3] = [125, 122, 117];
        pub const TEXT_TERTIARY: [u8; 3] = [161, 158, 153];
        pub const BORDER: [u8; 3] = [230, 229, 227];
    }
    pub mod dark {
        pub const SIDEBAR: [u8; 3] = [32, 32, 32];
        pub const TERTIARY: [u8; 3] = [56, 56, 54];
        pub const INTERACTIVE: [u8; 3] = [38, 38, 38];
        pub const TEXT: [u8; 3] = [240, 239, 237];
        pub const TEXT_SECONDARY: [u8; 3] = [173, 169, 163];
        pub const TEXT_TERTIARY: [u8; 3] = [125, 122, 117];
        pub const BORDER: [u8; 3] = [56, 56, 54]; // border.dark.primary, offset 0x1a3bf2-0x1c4
    }
}

/// The version of the data format: bumped when a change to `Workspace` (or to what it holds)
/// would be misread by an older Orchestra.
pub const DATA_FORMAT: u32 = 1;

/// Always writes the current `DATA_FORMAT`, whatever was read: whoever writes the file
/// writes it in this version's format.
fn write_data_format<S: serde::Serializer>(_: &u32, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_u32(DATA_FORMAT)
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Workspace {
    /// The data format the file was written in (`DATA_FORMAT` of the Orchestra that wrote
    /// it); 0 for a file from before it was recorded, or a workspace not read from a file.
    /// Written as the current `DATA_FORMAT`.
    #[serde(default, serialize_with = "write_data_format")]
    pub data_format: u32,
    /// A page this version can't read is left out (`lenient`), the others still open.
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub pages: Vec<Page>,
    /// Pages deleted for good: id -> time, so a sync doesn't bring them back.
    #[serde(default)]
    pub deleted: BTreeMap<String, u64>,
    /// Database rows and project steps in the trash (trash.rs), this computer's only. One
    /// this version can't read is left out.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub trash: Vec<crate::trash::TrashedItem>,
    /// Rows and steps that left the trash here (restored or deleted for good), so that a
    /// file written meanwhile by an AI doesn't bring them back (`merge_trash`). Never written.
    #[serde(skip)]
    pub trash_gone: std::collections::HashSet<String>,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub settings: Settings,
    #[serde(default)]
    pub order_version: u32,
    /// The projects were given what the former setting of the skills meant
    /// (`skills::picker::take_over`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skill_pickers_set: bool,
    /// The messages from before « À traiter » were sorted (`sort_former_inbox`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inbox_sorted: bool,
    /// Team discussion of the shared projects: message id -> message (merged by union).
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::lenient::map"
    )]
    pub chat: BTreeMap<String, ChatMsg>,
    /// Inbox: questions from the AIs, end of their work sessions, reports, mentions.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub inbox: Vec<InboxMsg>,
    /// Autonomous work sessions (see auto.rs), finished or not.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub runs: Vec<RunRecord>,
    /// What became of each step the autonomous sessions worked on, with the AI, the model and
    /// the difficulty (calib.rs). This computer's only, like `runs`. A result of an AI this
    /// version doesn't know is left out.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub step_results: Vec<crate::calib::StepResult>,
    /// The calibration exercises done by each AI and model (« Calibrer mes IA », calib.rs),
    /// checked by Orchestra's own tests. This computer's only, like `runs`.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub calibration: Vec<crate::calib::Measure>,
    /// A team space (team.rs): every page is shared with its members, not only shared
    /// projects. Set when such a space is opened, never written.
    #[serde(skip)]
    pub whole_shared: bool,
    /// A starter put in place of a workspace file that is there but couldn't be read
    /// (store.rs): it must never be saved over that file. Never written.
    #[serde(skip)]
    pub stand_in: bool,
    /// A team space: its members, as its server last gave them (kept to be known offline).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub space_members: Vec<crate::project::ProjectMember>,
    /// A team space: the number of the last change of its server received here (team.rs).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub server_seq: u64,
    /// A team space: everything edited here before this time was taken by its server.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub server_pushed: u64,
    /// The space's teams (teams.rs), in their order. A space that never had any gets the
    /// four of `teams::defaults` when it is read (`Workspace::ensure_teams`). A team this
    /// version can't read is left out.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub teams: Vec<Team>,
    /// The teams' Loro document (base64, teams.rs): what joins the copies of the teams of
    /// two computers, or of the window and an AI. None: the teams were never recorded in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teams_crdt: Option<String>,
    /// The space's team discussion (discussion.rs), oldest message first: a channel for
    /// everybody and one per team. A message this version can't read is left out.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub discussion: Vec<crate::discussion::TeamMsg>,
    /// The discussion's Loro document (base64, discussion.rs), which joins its copies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discussion_crdt: Option<String>,
    /// The debates on feature proposals (debate.rs), oldest first. One this version can't read
    /// is left out.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub debates: Vec<crate::debate::Debate>,
    /// The person's comments on the lines of the sessions' diffs (changes/comments.rs), in
    /// the order they were written. This computer's only, like `runs`. One this version
    /// can't read is left out.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub diff_comments: Vec<crate::changes::comments::DiffComment>,
    /// Those removed here, so that a file written meanwhile by an AI doesn't bring them back.
    /// Never written.
    #[serde(skip)]
    pub diff_comments_gone: std::collections::HashSet<String>,
    /// The messages of the inbox Orchestra deleted here (activity.rs), for the same reason.
    /// Never written.
    #[serde(skip)]
    pub inbox_gone: std::collections::HashSet<String>,
    /// The session what is put in the inbox comes from, while it is the one writing
    /// (`in_session`). Never written.
    #[serde(skip)]
    pub writing_session: String,
}

/// A team of the space: people and AIs who take the steps of one domain (design,
/// development…), with the skills its AIs use.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Team {
    pub id: String,
    pub name: String,
    /// « #RRGGBB ».
    #[serde(default)]
    pub color: String,
    /// The people and the AIs in it. One this version can't read is left out.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub members: Vec<TeamMember>,
    /// The names of the skills its AIs use.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// Its place among the teams (smaller first; same place: by id).
    #[serde(default)]
    pub rank: u32,
    /// The Design team: how many mockups it prepares for a task (`Team::mockups`). None: never
    /// chosen, not written, so that the default teams stay the same text on every computer.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub mockups: Option<u8>,
    /// Which of its AIs takes a task is chosen from the task, what each can do and what is left
    /// of its subscription (`team_ai::pick`). Off: the project's AI when it is in the team, else
    /// the team's first. Not written while off, for the same reason.
    #[serde(
        default,
        skip_serializing_if = "std::ops::Not::not",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub auto_ai: bool,
}

/// A person or an AI in a team.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct TeamMember {
    /// A person: the public half of their key (`ProjectMember::id`). Empty for an AI.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person: String,
    /// An AI: the agent it runs (`Ai::key`). Empty for a person.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ai: String,
    /// An AI: the account it works on (empty: the AI's default one).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// OpenCode: the model it works with, `provider/model` (empty: the one set in OpenCode).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
}


/// One message of the inbox.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct InboxMsg {
    pub id: String,
    pub at: u64,
    /// "question", "fin", "rapport", "info", "erreur", "mention" (mentions.rs),
    /// "assignation" (assignments.rs), "skills" (skills/monthly.rs), "securite"
    /// (preflight/known.rs).
    pub kind: String,
    /// Project page id, when it is about one.
    #[serde(default)]
    pub project: String,
    pub title: String,
    #[serde(default)]
    pub text: String,
    /// A page to open (a report).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(default)]
    pub read: bool,
    /// When what it asked was done, for what nothing else in the workspace tells: an error, a
    /// skill to allow, security points (`attention`). 0: not yet, or not a message of these.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub settled_at: u64,
    /// An error seen settled without the person (`Workspace::settle_failures`): « Réglé tout
    /// seul », at `settled_at`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settled_alone: bool,
    /// An error: what will show that it is settled (`attention::ABOUT_FOLDER` and the like).
    /// Empty, or not known by this version: only the person says so.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// The session it comes from (`RunRecord::session`): « Activité » puts its messages on one
    /// line. Empty: of no session, or written before this was kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// The person's answer to a question, typed in the inbox (empty: not answered yet).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub answered_at: u64,
    /// When an AI last received the answer (get_project_state). Older than `answered_at`:
    /// the answer, or its last edit, has not reached an AI yet.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub seen_at: u64,
    /// A question's sorting by the responder (`crate::triage`): `TRIAGE_RUNNING` while it
    /// looks for the answer in the project (not shown to the person yet), `TRIAGE_ANSWERED`
    /// when it answered, `TRIAGE_CHOICE` / `TRIAGE_ACTION` when the person must decide or
    /// act. Empty: never sorted (asked before, or the responder couldn't run).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub triage: String,
    /// With `TRIAGE_CHOICE`: the options the responder found, each whole enough to be the
    /// answer by itself, its recommendation first. The person picks one or writes their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Sent to the person through the messaging bot (messaging.rs): never sent twice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sent_to_bot: bool,
    /// The id of the bot's message on Telegram or Discord: a reply to it answers this
    /// question (messaging.rs).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bot_msg: String,
    /// With the kind "skills": those proposed for the project, or switched on in it
    /// (skills/auto.rs). None: a message in words only.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub skills: Option<crate::skills::auto::News>,
    /// With the kind "securite": its points (preflight/points.rs). None: a message in words
    /// only, written before they were kept.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub security: Option<crate::preflight::points::Points>,
    /// What a session's start asks the person, with its buttons (start_asks.rs). None: a
    /// message in words only.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub asks: Option<crate::start_asks::Ask>,
}

pub const TRIAGE_RUNNING: &str = "en_cours";
pub const TRIAGE_ANSWERED: &str = "repondu";
pub const TRIAGE_CHOICE: &str = "choix";
pub const TRIAGE_ACTION: &str = "action";

/// What `triage` puts between a question and the responder's analysis appended to it.
pub const ANALYSIS_MARK: &str = "— Analyse du répondeur :";

/// A question's text split from the responder's analysis appended to it by `triage`.
pub fn split_analysis(text: &str) -> (&str, Option<&str>) {
    match text.find(ANALYSIS_MARK) {
        Some(i) => (
            text[..i].trim_end(),
            Some(text[i + ANALYSIS_MARK.len()..].trim()),
        ),
        None => (text, None),
    }
}

impl InboxMsg {
    /// An unread message of now, about `project` (empty: none).
    pub fn new(kind: &str, project: &str, title: &str, text: &str) -> InboxMsg {
        InboxMsg {
            id: new_id(),
            at: now_ms(),
            kind: kind.into(),
            project: project.into(),
            title: title.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    /// A question the person has to answer: unanswered, and not with the responder.
    pub fn waits_for_person(&self) -> bool {
        self.kind == "question" && self.answer.trim().is_empty() && self.triage != TRIAGE_RUNNING
    }

    /// Still with the responder: kept out of the person's sight until it is sorted.
    pub fn being_sorted(&self) -> bool {
        self.kind == "question" && self.triage == TRIAGE_RUNNING
    }

    /// An answer was given and an AI has received it since its last edit.
    pub fn answer_seen(&self) -> bool {
        !self.answer.trim().is_empty() && self.seen_at > 0 && self.seen_at >= self.answered_at
    }
}

pub(crate) fn is_zero(x: &u64) -> bool {
    *x == 0
}

fn is_zero_f32(x: &f32) -> bool {
    *x == 0.0
}

/// An autonomous work session of an AI on a project, in its own copy of the repository.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct RunRecord {
    pub id: String,
    pub project: String,
    pub title: String,
    pub tool: String,
    /// The account it worked on (`accounts::Account::id`); empty: the AI's usual one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// The repository of the project, the copy (git worktree) and its branch.
    pub root: String,
    pub worktree: String,
    pub branch: String,
    /// The branch the work goes back into: the step's own (`Step::branch`), where the copy
    /// started from. Empty: the one checked out in the project's folder when merging.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub into: String,
    pub started: u64,
    #[serde(default)]
    pub ended: u64,
    /// Why it stopped; empty while it runs.
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub turns: u32,
    /// Share of the 5-hour window it used, in points of percentage.
    #[serde(default)]
    pub pct: f32,
    #[serde(default)]
    pub tokens: u64,
    #[serde(default)]
    pub steps_done: Vec<String>,
    /// How the build and tests Orchestra ran after the finished steps went, one line each
    /// (see verify.rs), with the end of a failed command's output.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<String>,
    #[serde(default)]
    pub commits_allowed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
    /// "fusionné" or "abandonné" once dealt with.
    #[serde(default)]
    pub closed: String,
    /// The mission and the project's share it was given, to start it again.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mission: String,
    /// The id of the only step the session was sent on (« Lancer » on its line); empty: a
    /// session on the project. `mission` then only completes `auto::step_mission`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub step: String,
    #[serde(default)]
    pub limit: f32,
    /// Where it stopped, in absolute % of the 5-hour window (0: not known, older records).
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub ceiling: f32,
    /// Stopped by a quota: starts again by itself at this time (ms); 0 = no.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub resume_at: u64,
    /// Endless mode: the session doesn't stop at the turn limit nor when the steps run out,
    /// only on one of these conditions (and always on the budgets and quotas).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub endless: Option<EndConditions>,
    /// The model the AI works with (`--model`); empty: its own default. Kept to start the
    /// session again with the same one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// How hard the work looked before the session started (`catalog::estimate_session`):
    /// the tier label and its reason, e.g. « léger · travail court (« commit ») ».
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub difficulty: String,
    /// Why that model (`model`, or the AI's default when empty), e.g. « le moins cher des
    /// modèles léger ou plus » or « imposé pour l'étape ».
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model_reason: String,
    /// The AI said it runs another model than the one set, as of its latest turn (Mistral
    /// Vibe only). `model` stays the one chosen, to start the session again with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_swap: Option<ModelSwap>,
    /// The permission mode the AI actually started with: « auto » only for Claude Code in a
    /// project in auto mode (the other AIs keep their prudent command). Older records read
    /// prudent.
    #[serde(
        default,
        skip_serializing_if = "crate::project::SessionMode::is_careful",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub mode: crate::project::SessionMode,
    /// Started from the maestro's plan (« Valider et lancer »): merging into main, sending to
    /// GitHub and publishing a version are left to the person. The work stays on the shared
    /// dev branch, which Orchestra neither merges into main nor pushes (`auto::ships_rule`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub person_ships: bool,
    /// Started again by itself after a limit: the first session it goes on from. Empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub goes_on: String,
}

impl RunRecord {
    /// What its messages are put together by: a session started again by itself after a limit
    /// is still the same one for the person.
    pub fn session(&self) -> &str {
        if self.goes_on.is_empty() { &self.id } else { &self.goes_on }
    }
}

/// A model an AI found unavailable, and the one it ran in its place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelSwap {
    /// The name set (in the session's settings or the person's).
    pub missing: String,
    /// The model really used, as the AI names it.
    pub running: String,
}

/// Days of reports kept as they are in "Rapports des IA"; the older ones are too many.
pub const REPORT_DAYS_KEPT: usize = 14;

/// A page titled with a day (YYYY-MM-DD): a day of reports.
pub fn is_report_day(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// The folder of "Rapports des IA" that holds the daily summaries.
pub fn daily_shelf_title() -> &'static str {
    crate::tr!("Bilans de la journée", "Daily summaries")
}

/// The title of a daily summary page, in either language.
fn is_daily_title(t: &str) -> bool {
    t == "Bilan de la journée" || t == "Daily summary"
}

/// The title a project's lessons page is given.
fn lessons_title() -> &'static str {
    crate::tr!("Leçons", "Lessons")
}

/// The title of a lessons page, in either language.
fn is_lessons_title(t: &str) -> bool {
    t == "Leçons" || t == "Lessons"
}

/// The title of a project's objectives page, in either language: what an endless session
/// aims its new steps at (`Workspace::objectives`).
fn is_objectives_title(t: &str) -> bool {
    matches!(t.trim(), "Objectifs" | "Goals")
}

/// A lesson's words, without case, punctuation or styles: what tells two lessons apart.
fn lesson_key(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A block of a « Leçons » page that is a lesson: headings, dividers, links to pages and
/// empty lines aren't.
pub fn is_lesson(b: &Block) -> bool {
    use BlockKind::*;
    !matches!(b.kind, Heading1 | Heading2 | Heading3 | Divider | PageLink)
        && !b.text.trim().is_empty()
}

/// A lesson's meaningful words, cut to their first 5 letters (« lancer » and « lancez »
/// are one): what tells that two lessons say the same thing in other words.
fn lesson_stems(text: &str) -> std::collections::BTreeSet<String> {
    const SKIP: &[&str] = &[
        "les", "des", "une", "est", "pas", "que", "qui", "pour", "dans", "avec", "sans", "sur",
        "par", "plus", "mais", "donc", "ont", "peut", "faut", "aux", "ces", "cette", "son", "ses",
        "leur", "leurs", "tout", "toute", "tous", "elle", "elles", "ils", "comme", "être", "sont",
        "fait", "faire", "avant", "après", "quand", "alors", "aussi", "même", "encore", "très",
        "puis", "lui", "nous", "vous", "car", "ici", "doit", "dont", "entre", "the", "and", "for",
        "with", "not", "are", "its", "this", "that", "from", "into", "only", "when", "then", "can",
        "must", "use", "was", "has", "have", "you", "your",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && !SKIP.contains(w))
        .map(|w| w.chars().take(5).collect())
        .collect()
}

/// Two lessons say the same thing: at least 3 meaningful words in common, and those make
/// 40 % of the shorter one's.
fn similar_lessons(
    a: &std::collections::BTreeSet<String>,
    b: &std::collections::BTreeSet<String>,
) -> bool {
    let shared = a.intersection(b).count();
    shared >= 3 && shared * 5 >= a.len().min(b.len()) * 2
}

/// The sessions a lesson must come back in to be recurring (`Workspace::recurring_lessons`).
pub const RECURRING_SESSIONS: usize = 3;

/// A lesson of the « Leçons » page that came back in several sessions, in the same words or
/// in others.
#[derive(Debug, Clone, PartialEq)]
pub struct RecurringLesson {
    /// Its latest wording on the page.
    pub text: String,
    /// Its other wordings, in the page's order.
    pub others: Vec<String>,
    /// How many sessions gave it (a lesson the person wrote counts as one).
    pub sessions: usize,
    /// The ids of its blocks on the page, its latest wording last: what the person's answer
    /// to « En faire un skill ? » is kept by (`Project::lesson_skill`).
    pub blocks: Vec<String>,
}

/// The steps a session report lists under « Étapes terminées » (« aucune » left out).
fn finished_steps(report: &Page) -> Vec<String> {
    let heading = |k: BlockKind| {
        matches!(
            k,
            BlockKind::Heading1 | BlockKind::Heading2 | BlockKind::Heading3
        )
    };
    let mut out = vec![];
    let mut inside = false;
    for b in &report.blocks {
        if heading(b.kind) {
            let t = b.text.trim().to_lowercase();
            inside = t == "étapes terminées" || t == "steps finished";
        } else if inside && matches!(b.kind, BlockKind::Bullet | BlockKind::Numbered) {
            let t = b.text.trim();
            if !t.is_empty() && t != "aucune" && t != "none" {
                out.push(t.to_string());
            }
        }
    }
    out
}

/// The economy slider of a project: how much the sessions favour a low consumption over
/// quality (lighter model and less thinking, or the opposite).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Saving {
    /// Lighter models, little thinking.
    Economical,
    /// Today's behaviour.
    #[default]
    Balanced,
    /// Stronger models, more thinking.
    Quality,
}

impl Saving {
    pub const ALL: [Saving; 3] = [Saving::Economical, Saving::Balanced, Saving::Quality];

    pub fn label(self) -> &'static str {
        match self {
            Saving::Economical => crate::tr!("Économe", "Economical"),
            Saving::Balanced => crate::tr!("Équilibré", "Balanced"),
            Saving::Quality => crate::tr!("Qualité", "Quality"),
        }
    }

    /// The thinking level this setting asks of an AI that takes one (`catalog::accepts_effort`):
    /// little for Économe, more for Qualité; Équilibré leaves the AI's own default.
    pub fn effort(self) -> Option<&'static str> {
        match self {
            Saving::Economical => Some("low"),
            Saving::Balanced => None,
            Saving::Quality => Some("high"),
        }
    }

    /// Shift of the model tier chosen automatically: -1 lighter, +1 higher.
    pub fn tier_shift(self) -> i8 {
        match self {
            Saving::Economical => -1,
            Saving::Balanced => 0,
            Saving::Quality => 1,
        }
    }
}

/// When an endless session stops. Each one is optional; the first reached stops it. The
/// budget of the session, the global limit and the week's reserve always apply on top.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct EndConditions {
    /// After this many hours of work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours: Option<f32>,
    /// Once this many steps are done during the session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    /// After this many turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<u32>,
    /// As soon as the AI says there is nothing left to do ([[FINI]]).
    #[serde(default)]
    pub when_done: bool,
}

impl EndConditions {
    /// Why an endless session stops now, if it does. `elapsed_ms`: since it started;
    /// `done_streak`: how many turns in a row the AI said it had nothing left — twice
    /// stops it anyway, so it never spends the budget going round in circles.
    pub fn reached(
        &self,
        elapsed_ms: u64,
        steps_done: u32,
        turns: u32,
        done_streak: u32,
    ) -> Option<String> {
        if let Some(h) = self.hours.filter(|h| *h > 0.0)
            && elapsed_ms as f64 >= h as f64 * 3_600_000.0
        {
            return Some(crate::trf!(
                "durée atteinte ({h} h)",
                "time reached ({h} h)"
            ));
        }
        if let Some(n) = self.steps.filter(|n| *n > 0)
            && steps_done >= n
        {
            return Some(crate::trf!("{n} étape(s) terminée(s)", "{n} step(s) done"));
        }
        if let Some(n) = self.turns.filter(|n| *n > 0)
            && turns >= n
        {
            return Some(crate::trf!(
                "nombre maximum d'échanges atteint ({n})",
                "maximum number of exchanges reached ({n})"
            ));
        }
        if done_streak >= 1 && self.when_done {
            return Some(crate::tr!("mission terminée", "mission complete").into());
        }
        if done_streak >= 2 {
            return Some(
                crate::tr!(
                    "plus rien à faire, a-t-elle répondu deux fois de suite",
                    "nothing left to do, it said so twice in a row"
                )
                .into(),
            );
        }
        None
    }
}

/// When a session stopped by a quota may start again: one minute after the window
/// resets (Claude Code's figures need a moment to follow).
pub fn resume_time(resets_at: u64) -> u64 {
    resets_at + 60_000
}

/// The sessions due to start again at `now`: the latest per project, none whose project
/// already has a session running.
pub fn due_resumes(runs: &[RunRecord], now: u64, running: &[&str]) -> Vec<usize> {
    let mut out: Vec<usize> = vec![];
    for (i, r) in runs.iter().enumerate().rev() {
        if r.resume_at == 0 || r.resume_at > now || running.contains(&r.project.as_str()) {
            continue;
        }
        if !out.iter().any(|&j| runs[j].project == r.project) {
            out.push(i);
        }
    }
    out
}

/// The sessions suspended until a quota resets (they start again by themselves later):
/// the latest per project, none whose project has a session running, soonest first.
pub fn suspended_runs(runs: &[RunRecord], now: u64, running: &[&str]) -> Vec<usize> {
    let mut out: Vec<usize> = vec![];
    for (i, r) in runs.iter().enumerate().rev() {
        if r.resume_at <= now
            || running.contains(&r.project.as_str())
            || out.iter().any(|&j| runs[j].project == r.project)
        {
            continue;
        }
        out.push(i);
    }
    out.sort_by_key(|&i| runs[i].resume_at);
    out
}

/// Whether a question asked (ask_human) about `project` since `since` still waits for the
/// person's answer.
pub fn question_pending(inbox: &[InboxMsg], project: &str, since: u64) -> bool {
    inbox.iter().any(|m| {
        m.kind == "question" && m.project == project && m.answer.trim().is_empty() && m.at >= since
    })
}

/// Whether one of those questions waits for the person themselves, not for the responder.
pub fn question_for_person(inbox: &[InboxMsg], project: &str, since: u64) -> bool {
    inbox.iter().any(|m| m.project == project && m.at >= since && m.waits_for_person())
}

/// The open question of `project` (unanswered, sorted or not) that `text` repeats, if any:
/// most of its words are the same. Sessions often ask again what they already asked.
pub fn same_open_question<'a>(
    inbox: &'a [InboxMsg],
    project: &str,
    text: &str,
) -> Option<&'a InboxMsg> {
    fn words(t: &str) -> std::collections::HashSet<String> {
        t.split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() > 2)
            .map(str::to_lowercase)
            .collect()
    }
    let new = words(text);
    if new.is_empty() {
        return None;
    }
    inbox.iter().rev().find(|m| {
        if m.kind != "question" || m.project != project || !m.answer.trim().is_empty() {
            return false;
        }
        let old = words(&m.text);
        let common = new.intersection(&old).count();
        let all = new.union(&old).count();
        all > 0 && common * 10 >= all * 6
    })
}

/// How many of a project's latest questions its state of play shows the AIs.
const QUESTIONS_SHOWN: usize = 15;

impl Workspace {
    /// The file was written by a newer Orchestra, whose data format this one doesn't know:
    /// what it added may be misread or left out here.
    pub fn newer_format(&self) -> bool {
        self.data_format > DATA_FORMAT
    }

    #[cfg(test)]
    pub fn unread(&self) -> usize {
        self.inbox.iter().filter(|m| !m.read).count()
    }

    /// Takes in what others wrote in the inbox on disk (the MCP server, the responder) while
    /// changes waited to be saved here. `removed`: the messages the person deleted.
    pub fn merge_inbox(&mut self, disk: &[InboxMsg], removed: &std::collections::HashSet<String>) {
        for m in disk {
            match self.inbox.iter_mut().find(|x| x.id == m.id) {
                Some(x) => {
                    let seen_at = x.seen_at.max(m.seen_at);
                    // The responder is done with it; an answer the person gave stands.
                    if x.being_sorted() && !m.being_sorted() {
                        if x.answer.trim().is_empty() {
                            *x = m.clone();
                        } else {
                            x.triage.clear();
                        }
                    }
                    // An AI received the answer.
                    x.seen_at = seen_at;
                }
                None if removed.contains(&m.id) || self.inbox_gone.contains(&m.id) => {}
                None => self.inbox.push(m.clone()),
            }
        }
        self.inbox.sort_by_key(|m| m.at);
    }

    /// The person stayed long enough in the inbox to see its messages: those shown are
    /// read (a question still with the responder is not shown yet). Returns how many changed.
    pub fn mark_inbox_seen(&mut self) -> usize {
        let mut n = 0;
        for m in self.inbox.iter_mut().filter(|m| !m.read && !m.being_sorted()) {
            m.read = true;
            n += 1;
        }
        n
    }

    /// The questions the AIs asked about a project and the person's answers, as Markdown
    /// for the AIs (MCP `get_project_state`). Newest first; None when there are none.
    /// The answers `questions_markdown` hands an AI and that no AI had received since their
    /// last edit: marked received at `now`. Returns their questions, for a notice.
    pub fn mark_answers_seen(&mut self, project: &str, now: u64) -> Vec<String> {
        let mut out = vec![];
        for m in self
            .inbox
            .iter_mut()
            .rev()
            .filter(|m| m.kind == "question" && m.project == project)
            .take(QUESTIONS_SHOWN)
        {
            if !m.answer.trim().is_empty() && !m.answer_seen() {
                m.seen_at = now.max(m.answered_at);
                out.push(crate::richtext::one_line(
                    split_analysis(&m.text).0.trim(),
                    120,
                ));
            }
        }
        out
    }

    pub fn questions_markdown(&self, project: &str) -> Option<String> {
        let qs: Vec<&InboxMsg> = self
            .inbox
            .iter()
            .rev()
            .filter(|m| m.kind == "question" && m.project == project)
            .take(QUESTIONS_SHOWN)
            .collect();
        if qs.is_empty() {
            return None;
        }
        let mut out = String::new();
        for m in qs {
            let (q, analysis) = split_analysis(&m.text);
            let q = q.trim().replace('\n', "\n  ");
            out.push_str(&format!("- Question : {q}\n"));
            // The person answered after reading this: an answer like « B », « oui » or « ok »
            // refers to its options or its recommendation, not to the question's own wording.
            if let Some(a) = analysis.filter(|a| !a.is_empty()) {
                let a = a.replace('\n', "\n    ");
                out.push_str(&format!(
                    "  Analyse d'une autre IA (le répondeur), montrée à la personne avec ta question ; \
                     sa réponse s'y réfère peut-être (une lettre ou un numéro = une option ci-dessous, \
                     « ok » ou « oui » = la recommandation) :\n    {a}\n"
                ));
            }
            if m.answer.trim().is_empty() {
                let wait = if m.triage == TRIAGE_RUNNING {
                    "(une autre IA la cherche dans le projet ; passe à autre chose)"
                } else {
                    "(pas encore de réponse)"
                };
                out.push_str(&format!("  Réponse : {wait}\n"));
            } else {
                let a = m.answer.trim().replace('\n', "\n  ");
                let who = if m.triage == TRIAGE_ANSWERED {
                    "Réponse d'une IA qui a lu le projet (vérifie-la avant de t'appuyer dessus)"
                } else {
                    "Réponse de la personne"
                };
                out.push_str(&format!("  {who} : {a}\n"));
            }
        }
        Some(out)
    }

    pub fn notify(
        &mut self,
        kind: &str,
        project: &str,
        title: &str,
        text: &str,
        page: Option<String>,
    ) {
        self.push_inbox(InboxMsg {
            page,
            ..InboxMsg::new(kind, project, title, text)
        });
    }

    /// Writes `msg` in the inbox. Past `activity::INBOX_MAX` messages, the oldest activity goes.
    pub(crate) fn push_inbox(&mut self, mut msg: InboxMsg) {
        if msg.session.is_empty() {
            msg.session = self.writing_session.clone();
        }
        self.inbox.push(msg);
        self.limit_inbox();
    }

    /// What `write` puts in the inbox comes from the session `id`.
    pub fn in_session<R>(&mut self, id: &str, write: impl FnOnce(&mut Workspace) -> R) -> R {
        let former = std::mem::replace(&mut self.writing_session, id.to_string());
        let done = write(self);
        self.writing_session = former;
        done
    }

    /// The session (`RunRecord::session`) of the run `id`.
    pub fn session_of(&self, id: &str) -> String {
        let run = self.runs.iter().find(|r| r.id == id);
        run.map_or(id, |r| r.session()).to_string()
    }
}

/// Autonomous work: limits and habits (page Orchestration).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OrchSettings {
    /// Never go past this share of the 5-hour window (all projects together).
    pub global_limit: f32,
    /// No session starts or goes on once the week's use reaches this. Shown as the reserve
    /// to keep (100 − this): see `reserve`.
    pub week_limit: f32,
    /// The person chose the reserve (until then, Settings › AI asks for it).
    pub reserve_asked: bool,
    /// Default share one project may use.
    pub default_limit: f32,
    /// The AI may commit on its own branch.
    pub allow_commits: bool,
    /// Local hour of the day's overall report (once a session ended that day).
    pub report_hour: u8,
    /// Most turns in one session.
    pub max_turns: u32,
    /// Commands allowed beyond the defaults (Claude Code's syntax, comma separated).
    pub extra_tools: String,
    /// Last day an overall report was written (YYYY-MM-DD).
    pub last_daily: String,
    /// The "Rapports des IA" page.
    pub reports_page: String,
    /// A session stopped by the 5-hour or weekly limit starts again by itself once that
    /// window resets.
    pub auto_resume: bool,
    /// When the AI waits for an answer (a permission, « trust this folder », a question
    /// asked with ask_human), the session pauses for the person instead of refusing or
    /// stopping.
    pub pause_for_answer: bool,
    /// Most an AI run with an API key may spend in one session, in dollars (estimate at API
    /// prices); 0: no limit. Doesn't apply to AIs run on their subscription.
    pub budget_usd: f32,
    /// Each AI's own limits on its own subscription (key: `agent_key`); what isn't set
    /// there falls back on `global_limit` and `week_limit`.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub per_agent: std::collections::BTreeMap<String, AgentLimits>,
    /// The summary of the day before an AI wrote for « Tableau du matin », kept with its day
    /// so as not to write it again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub morning_digest: Option<MorningDigest>,
    /// Several tasks were already started at once: « Mes tâches » no longer explains, before
    /// the first time, that the AIs will work alone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub group_started: bool,
    /// The alerts « Orchestra can no longer read Claude's use » hidden for a day: account id
    /// (empty: the usual one) → that day (YYYY-MM-DD, local).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub measure_hidden: std::collections::BTreeMap<String, String>,
}

/// « Hier en résumé » in words: at most one sentence per team that moved on `day`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MorningDigest {
    /// The day summed up (YYYY-MM-DD, local).
    pub day: String,
    /// (team id, its sentence), in the order the AI wrote them; empty: no team moved.
    pub lines: Vec<(String, String)>,
    /// The AI that wrote it; empty when there was nothing to write.
    pub by: String,
}

/// One AI's limits on its subscription, each unset (None) until chosen for it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AgentLimits {
    /// Never go past this share of its 5-hour window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub five: Option<f32>,
    /// No session of it starts or goes on once its week (or month) reaches this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub week: Option<f32>,
}

/// The name an AI's limits are kept under in the settings.
pub fn agent_key(agent: crate::auto::Agent) -> &'static str {
    use crate::auto::Agent;
    match agent {
        Agent::ClaudeCode => "claude_code",
        Agent::Codex => "codex",
        Agent::Antigravity => "antigravity",
        Agent::Vibe => "vibe",
        Agent::Copilot => "copilot",
        Agent::OpenCode => "opencode",
        Agent::Kimi => "kimi",
        Agent::Qwen => "qwen",
        Agent::Kiro => "kiro",
    }
}

impl Default for OrchSettings {
    fn default() -> Self {
        OrchSettings {
            global_limit: 60.0,
            week_limit: 95.0,
            reserve_asked: false,
            default_limit: 20.0,
            allow_commits: false,
            report_hour: 19,
            max_turns: 50,
            extra_tools: String::new(),
            last_daily: String::new(),
            reports_page: String::new(),
            auto_resume: true,
            pause_for_answer: false,
            budget_usd: 5.0,
            per_agent: Default::default(),
            morning_digest: None,
            group_started: false,
            measure_hidden: Default::default(),
        }
    }
}

impl OrchSettings {
    /// The dollar budget of a session in micro-dollars, if it has one (API mode, a limit set).
    pub fn budget_micro(&self, api_mode: bool) -> Option<u64> {
        (api_mode && self.budget_usd > 0.0).then(|| (self.budget_usd as f64 * 1e6) as u64)
    }

    /// Share of the week's subscription kept for the person, never used by the AIs.
    pub fn reserve(&self) -> f32 {
        (100.0 - self.week_limit).clamp(0.0, 95.0)
    }

    pub fn set_reserve(&mut self, reserve: f32) {
        self.week_limit = 100.0 - reserve.clamp(0.0, 95.0);
    }

    /// Where `agent`'s sessions stop on its 5-hour window: its own limit, else the common one.
    pub fn five_limit(&self, agent: crate::auto::Agent) -> f32 {
        self.per_agent
            .get(agent_key(agent))
            .and_then(|l| l.five)
            .unwrap_or(self.global_limit)
    }

    /// The share of `agent`'s week (or month) its sessions may use: its own, else the common one.
    pub fn week_limit_of(&self, agent: crate::auto::Agent) -> f32 {
        self.per_agent
            .get(agent_key(agent))
            .and_then(|l| l.week)
            .unwrap_or(self.week_limit)
    }

    /// The share of `agent`'s week (or month) kept for the person.
    pub fn reserve_of(&self, agent: crate::auto::Agent) -> f32 {
        (100.0 - self.week_limit_of(agent)).clamp(0.0, 95.0)
    }

    pub fn set_five_limit(&mut self, agent: crate::auto::Agent, v: f32) {
        self.per_agent.entry(agent_key(agent).into()).or_default().five =
            Some(v.clamp(5.0, 100.0));
    }

    pub fn set_reserve_of(&mut self, agent: crate::auto::Agent, reserve: f32) {
        self.per_agent.entry(agent_key(agent).into()).or_default().week =
            Some(100.0 - reserve.clamp(0.0, 95.0));
    }
}

#[cfg(test)]
mod agent_limit_tests {
    use super::OrchSettings;
    use crate::auto::Agent;

    /// An AI without limits of its own follows the common ones; one set for an AI changes
    /// that AI only, and comes back after a save.
    #[test]
    fn each_ai_has_its_own_limits_over_the_common_ones() {
        let mut o = OrchSettings::default();
        assert_eq!(o.five_limit(Agent::Codex), o.global_limit);
        assert_eq!(o.reserve_of(Agent::Codex), o.reserve());
        o.set_five_limit(Agent::Codex, 40.0);
        o.set_reserve_of(Agent::Codex, 20.0);
        assert_eq!(o.five_limit(Agent::Codex), 40.0);
        assert_eq!(o.week_limit_of(Agent::Codex), 80.0);
        assert_eq!(o.five_limit(Agent::ClaudeCode), o.global_limit);
        assert_eq!(o.week_limit_of(Agent::ClaudeCode), o.week_limit);
        let back: OrchSettings = serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert_eq!(back, o);
        // Settings written before: no per-AI limits.
        let old: OrchSettings = serde_json::from_str(r#"{"global_limit": 50.0}"#).unwrap();
        assert!(old.per_agent.is_empty());
        assert_eq!(old.five_limit(Agent::Vibe), 50.0);
    }
}

/// One comment on a block of a page. A thread is a first comment, anchored on the block, and
/// its replies; resolving or deleting the first one is about the whole thread. A thread
/// whose block is gone is kept (the block may come back with a merge).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Comment {
    pub id: String,
    /// First comment: the id of the block it is anchored on. Reply: empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub block: String,
    /// Reply: the id of the thread's first comment. First comment: empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reply_to: String,
    /// The author's name when it was written, and their member id in a team space: as on a
    /// message of the discussion (`ChatMsg`).
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author_id: String,
    pub text: String,
    pub at: u64,
    /// Its last change (written, text edited, resolved, reopened, deleted): when two copies
    /// differ, the latest one wins.
    pub updated: u64,
    /// First comment: the thread is resolved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resolved: bool,
    /// Deleted, for good: what is left (without its text) keeps it from coming back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
}

impl Comment {
    /// Whether another copy of this comment replaces this one. A deletion always wins; then
    /// the latest change; two changes of the same time are settled alike on every computer.
    fn gives_way_to(&self, other: &Comment) -> bool {
        (other.deleted, other.updated, other.resolved, &other.text)
            > (self.deleted, self.updated, self.resolved, &self.text)
    }

    /// As received from another computer: cut to the size of a discussion message, the
    /// author on one short line.
    fn received(&self) -> Comment {
        use crate::project::{RECEIVED_AUTHOR_MAX, RECEIVED_CHAT_MAX};
        let mut c = self.clone();
        if c.text.chars().count() > RECEIVED_CHAT_MAX {
            c.text = c.text.chars().take(RECEIVED_CHAT_MAX).collect::<String>() + "…";
        }
        c.author = crate::richtext::one_line(&c.author, RECEIVED_AUTHOR_MAX);
        c.author_id = crate::project::received_person(&c.author_id);
        c
    }

    fn change(&mut self) {
        self.updated = now_ms().max(self.updated + 1);
    }

    /// The name to show, as for a message of the discussion (`ChatMsg::author_name`).
    pub fn author_name<'a>(&'a self, members: &'a [crate::project::ProjectMember]) -> &'a str {
        members
            .iter()
            .find(|m| !self.author_id.is_empty() && m.id == self.author_id && m.ai.is_empty())
            .map_or(&self.author, |m| &m.name)
    }

    /// Written by this person: by id when both are known, else by name.
    pub fn is_by(&self, my_id: &str, my_name: &str) -> bool {
        if self.author_id.is_empty() || my_id.is_empty() {
            self.author == my_name
        } else {
            self.author_id == my_id
        }
    }
}

/// A thread as it is shown: its first comment and the replies, oldest first.
#[derive(Debug)]
pub struct CommentThread<'a> {
    pub first: &'a Comment,
    pub replies: Vec<&'a Comment>,
}

impl Page {
    /// The id of the live block showing `kind` that Orchestra puts on a project page by
    /// itself (`steps-<page>`, `summary-<page>`): the same on every computer, so two copies
    /// that both put it there end up with one block, and its deletion (`deleted_blocks`) is
    /// known everywhere.
    pub fn live_block_id(&self, kind: LiveKind) -> String {
        format!("{}-{}", kind.name(), self.id)
    }

    /// Whether the page holds a live block showing `kind`.
    pub fn has_live(&self, kind: LiveKind) -> bool {
        self.blocks.iter().any(|b| b.live() == Some(kind))
    }

    /// A project page shows its state of play and its steps in live blocks, at the top of
    /// its text (`LiveKind::SEEDED`, in that order): put each there when the page has none,
    /// unless the person deleted it. One that comes after another already there goes right
    /// under it. Returns whether one was added.
    pub fn seed_live_blocks(&mut self) -> bool {
        if self.project.is_none() {
            return false;
        }
        let mut added = false;
        // Where the next one goes: under the last seeded one met so far.
        let mut at = 0;
        for kind in LiveKind::SEEDED {
            if let Some(i) = self.blocks.iter().position(|b| b.live() == Some(kind)) {
                at = at.max(i + 1);
                continue;
            }
            let id = self.live_block_id(kind);
            if self.deleted_blocks.contains_key(&id) {
                continue;
            }
            let mut b = Block::new_live(kind);
            b.id = id;
            self.blocks.insert(at, b);
            at += 1;
            added = true;
        }
        added
    }

    /// Whether the project's versions block may be put on the page: a project page without
    /// one, from which the person didn't delete it. Whether its folder is a Git repository
    /// is asked by the caller, only then (`seed_versions_block`).
    pub fn wants_versions_block(&self) -> bool {
        self.wants_live_block(LiveKind::Versions)
    }

    /// Whether the live block `kind` may be put on the project page by itself: none there
    /// yet, and the person didn't delete it.
    fn wants_live_block(&self, kind: LiveKind) -> bool {
        self.project.is_some()
            && !self.has_live(kind)
            && !self.deleted_blocks.contains_key(&self.live_block_id(kind))
    }

    /// Put the live block of the project's versions on the page, when its folder is a Git
    /// repository (the caller knows): right under the blocks put there by themselves
    /// (`seed_live_blocks`), or at the top of the text when there are none. Returns whether
    /// it was added.
    pub fn seed_versions_block(&mut self) -> bool {
        self.seed_under_seeded(LiveKind::Versions, &[])
    }

    /// Put the live block of the project's members on the page, when the project has some:
    /// under the blocks put there by themselves and the versions'. Returns whether it was
    /// added.
    pub fn seed_members_block(&mut self) -> bool {
        if !self.project.as_ref().is_some_and(|p| !p.members.is_empty()) {
            return false;
        }
        self.seed_under_seeded(LiveKind::Members, &[LiveKind::Versions])
    }

    /// Put the live block `kind` (with its fixed id) right under the last of the blocks put
    /// there by themselves (`LiveKind::SEEDED`, and `also`), or at the top of the text.
    fn seed_under_seeded(&mut self, kind: LiveKind, also: &[LiveKind]) -> bool {
        if !self.wants_live_block(kind) {
            return false;
        }
        let at = self
            .blocks
            .iter()
            .rposition(|b| {
                b.live()
                    .is_some_and(|k| LiveKind::SEEDED.contains(&k) || also.contains(&k))
            })
            .map_or(0, |i| i + 1);
        let mut b = Block::new_live(kind);
        b.id = self.live_block_id(kind);
        self.blocks.insert(at, b);
        true
    }

    /// The comment threads of the page, oldest first, without what was deleted. Those of a
    /// block that is gone are there too (`first.block` names no block of the page).
    pub fn threads(&self) -> Vec<CommentThread<'_>> {
        let mut replies: BTreeMap<&str, Vec<&Comment>> = BTreeMap::new();
        let mut firsts: Vec<&Comment> = vec![];
        for c in self.comments.values().filter(|c| !c.deleted) {
            if c.reply_to.is_empty() {
                firsts.push(c);
            } else {
                replies.entry(c.reply_to.as_str()).or_default().push(c);
            }
        }
        firsts.sort_by_key(|c| (c.at, &c.id));
        firsts
            .into_iter()
            .map(|first| {
                let mut replies = replies.remove(first.id.as_str()).unwrap_or_default();
                replies.sort_by_key(|c| (c.at, &c.id));
                CommentThread { first, replies }
            })
            .collect()
    }

    /// Start a thread on a block of the page. Returns the comment's id; None for a block the
    /// page doesn't have or an empty text.
    pub fn add_comment(
        &mut self,
        block: &str,
        text: &str,
        author: &str,
        author_id: &str,
    ) -> Option<String> {
        if !self.blocks.iter().any(|b| b.id == block) {
            return None;
        }
        self.push_comment(block, "", text, author, author_id)
    }

    /// Answer a thread (`first`: the id of its first comment). A resolved thread stays so.
    pub fn reply_comment(
        &mut self,
        first: &str,
        text: &str,
        author: &str,
        author_id: &str,
    ) -> Option<String> {
        self.thread_start(first)?;
        self.push_comment("", first, text, author, author_id)
    }

    /// Resolve a thread, or reopen it. Returns true when it changed.
    pub fn set_thread_resolved(&mut self, first: &str, resolved: bool) -> bool {
        if self.thread_start(first).is_none_or(|c| c.resolved == resolved) {
            return false;
        }
        if let Some(c) = self.comments.get_mut(first) {
            c.resolved = resolved;
            c.change();
        }
        self.touch();
        true
    }

    /// Change a comment's text. Returns true when it changed.
    #[allow(dead_code)] // The page doesn't offer to edit a comment yet.
    pub fn edit_comment(&mut self, id: &str, text: &str) -> bool {
        let text = text.trim();
        let Some(c) = self.comments.get_mut(id) else {
            return false;
        };
        if c.deleted || text.is_empty() || c.text == text {
            return false;
        }
        c.text = text.to_string();
        c.change();
        self.touch();
        true
    }

    /// Delete a comment; the first one of a thread takes its replies with it. Returns true
    /// when something was deleted.
    pub fn delete_comment(&mut self, id: &str) -> bool {
        let mut any = false;
        if self.comments.get(id).is_none_or(|c| c.deleted) {
            return any;
        }
        for c in self
            .comments
            .values_mut()
            .filter(|c| !c.deleted && (c.id == id || c.reply_to == id))
        {
            c.deleted = true;
            c.text.clear();
            c.change();
            any = true;
        }
        if any {
            self.touch();
        }
        any
    }

    /// Bring another copy's comments into ours, comment by comment: new ones come in, each
    /// keeps its latest change, deleted ones stay deleted. What comes in is cleaned.
    pub fn merge_comments(&mut self, theirs: &BTreeMap<String, Comment>) {
        for (id, c) in theirs {
            if id.is_empty() || *id != c.id {
                continue;
            }
            match self.comments.get_mut(id) {
                Some(ours) => {
                    if *ours != *c && ours.gives_way_to(c) {
                        *ours = c.received();
                    }
                }
                None => {
                    self.comments.insert(id.clone(), c.received());
                }
            }
        }
    }

    /// The first comment of a thread that still exists.
    fn thread_start(&self, id: &str) -> Option<&Comment> {
        self.comments
            .get(id)
            .filter(|c| !c.deleted && c.reply_to.is_empty())
    }

    fn push_comment(
        &mut self,
        block: &str,
        reply_to: &str,
        text: &str,
        author: &str,
        author_id: &str,
    ) -> Option<String> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let at = now_ms();
        let id = new_id();
        self.comments.insert(
            id.clone(),
            Comment {
                id: id.clone(),
                block: block.into(),
                reply_to: reply_to.into(),
                author: author.into(),
                author_id: author_id.into(),
                text: text.into(),
                at,
                updated: at,
                resolved: false,
                deleted: false,
            },
        );
        self.touch();
        Some(id)
    }
}

#[cfg(test)]
mod lenient_block_tests {
    use super::{BlockKind, Workspace};

    /// A block of a kind this version doesn't know (written by another version) is left
    /// out: the rest of the page and of the workspace still opens.
    #[test]
    fn an_unknown_kind_of_block_leaves_the_workspace_readable() {
        let json = r#"{"pages": [{"id": "p1", "title": "Projet", "created": 1, "updated": 1,
            "blocks": [
                {"id": "a", "kind": "paragraph", "text": "gardé"},
                {"id": "b", "kind": "bloc_d_une_version_future", "extra": "x"},
                {"id": "c", "kind": "todo", "text": "gardé aussi", "checked": true}
            ]}]}"#;
        let ws: Workspace = serde_json::from_str(json).unwrap();
        let blocks = &ws.pages[0].blocks;
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text, "gardé");
        assert_eq!(blocks[1].kind, BlockKind::Todo);
        assert!(blocks[1].checked);
    }

    /// A workspace.json written by a newer version, with fields and values this one doesn't
    /// know (a step status, an AI, a kind of column, a color…), still opens: an unknown field
    /// is ignored, an unknown value takes its default and an unreadable item is left out.
    #[test]
    fn unknown_fields_and_values_leave_the_workspace_readable() {
        use super::{ColumnKind, DbView};
        use crate::project::{ProjectStatus, SessionMode, StepPriority, StepStatus};
        let json = r#"{"data_format": 9, "champ_futur": {"a": 1},
            "settings": {"dark": true, "réglage_futur": 3},
            "pages": [
              {"id": "p1", "title": "Projet", "created": 1, "updated": 1, "attribut_futur": true,
               "blocks": [{"id": "a", "kind": "paragraph", "text": "gardé", "highlight": "orange"}],
               "project": {"folder": "/tmp/x", "status": "archived", "goal": "but",
                 "steps": [
                   {"id": "s1", "title": "une", "status": "blocked", "agent": "gemini_cli",
                    "priority": "urgent", "tier": "extreme"},
                   {"id": "s2", "title": "deux", "status": "done", "agent": "codex"},
                   {"title": "sans id"}
                 ],
                 "launch": {"commits": true, "agent": "gemini_cli", "saving": "ultra",
                            "mode": "yolo"},
                 "members": [{"id": "m", "name": "Ana", "role": "owner_futur"}]}},
              {"id": "p2", "title": "Base", "created": 1, "updated": 1,
               "database": {"columns": [{"id": "c1", "name": "Note", "kind": "rating"},
                                        {"id": "c2", "name": "Nom", "kind": "text"}],
                            "rows": [{"id": "r1", "cells": {"c1": "4"}}],
                            "view": "gallery"}},
              {"title": "page sans id ni date"}
            ],
            "step_results": [{"at": 1, "run": "r", "project": "p1", "step": "s1", "title": "t",
                              "agent": "gemini_cli", "tier": "light", "outcome": "done"}],
            "inbox": [{"id": "i1", "at": 1, "kind": "question", "title": "Q", "nouveau": 1}, 3]
        }"#;
        let ws: Workspace = serde_json::from_str(json).unwrap();
        assert!(ws.settings.dark);
        assert_eq!(ws.pages.len(), 2);
        assert_eq!(ws.pages[0].blocks[0].text, "gardé");
        assert_eq!(ws.pages[0].blocks[0].highlight, None);
        let p = ws.pages[0].project.as_ref().unwrap();
        assert_eq!((p.folder.as_str(), p.goal.as_str()), ("/tmp/x", "but"));
        assert_eq!(p.status, ProjectStatus::Idea);
        assert_eq!(p.steps.len(), 2);
        let s = &p.steps[0];
        assert_eq!(s.status, StepStatus::Todo);
        assert_eq!((s.agent, s.priority, s.tier), (None, StepPriority::Normal, None));
        assert_eq!(p.steps[1].status, StepStatus::Done);
        assert_eq!(p.steps[1].agent, Some(crate::auto::Agent::Codex));
        let launch = p.launch.as_ref().unwrap();
        assert!(launch.commits);
        assert_eq!((launch.agent, launch.mode), (None, SessionMode::Careful));
        assert_eq!(launch.saving, super::Saving::Balanced);
        assert_eq!(p.members.len(), 1);
        let db = ws.pages[1].database.as_ref().unwrap();
        assert_eq!(db.columns[0].kind, ColumnKind::Text);
        assert_eq!(db.rows[0].cells["c1"], "4");
        assert_eq!(db.view, DbView::Table);
        assert!(ws.step_results.is_empty());
        assert_eq!(ws.inbox.len(), 1);
    }
}

#[cfg(test)]
mod comment_tests {
    use super::{Page, Workspace};

    fn texts(p: &Page) -> Vec<(String, Vec<String>, bool)> {
        p.threads()
            .iter()
            .map(|t| {
                (
                    t.first.text.clone(),
                    t.replies.iter().map(|r| r.text.clone()).collect(),
                    t.first.resolved,
                )
            })
            .collect()
    }

    #[test]
    fn a_thread_is_anchored_answered_resolved_and_saved() {
        let mut p = Page::new("P", None);
        let block = p.blocks[0].id.clone();
        assert!(p.add_comment("ailleurs", "non", "Moi", "").is_none());
        assert!(p.add_comment(&block, "  ", "Moi", "").is_none());
        p.updated = 0;
        let first = p.add_comment(&block, " Question ? ", "Moi", "m1").unwrap();
        assert!(p.updated > 0, "a comment is an edit of its page");
        let reply = p.reply_comment(&first, "Réponse", "Camille", "").unwrap();
        // Only a first comment is answered or resolved.
        assert!(p.reply_comment(&reply, "non", "Moi", "").is_none());
        assert!(!p.set_thread_resolved(&reply, true));
        assert!(p.set_thread_resolved(&first, true));
        assert!(!p.set_thread_resolved(&first, true));
        assert_eq!(
            texts(&p),
            [("Question ?".into(), vec!["Réponse".to_string()], true)]
        );
        assert_eq!(p.threads()[0].first.block, block);
        assert!(p.edit_comment(&reply, "Réponse précisée"));
        let back: Page = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.comments, p.comments);
        // The thread outlives its block.
        p.blocks.clear();
        assert_eq!(p.threads().len(), 1);
        // A page written before comments has none, and writes none.
        let plain = serde_json::to_string(&Page::new("Vieille", None)).unwrap();
        assert!(!plain.contains("comments"));
        assert!(serde_json::from_str::<Page>(&plain).unwrap().comments.is_empty());
    }

    #[test]
    fn deleting_the_first_comment_deletes_the_thread() {
        let mut p = Page::new("P", None);
        let block = p.blocks[0].id.clone();
        let first = p.add_comment(&block, "un", "Moi", "").unwrap();
        let reply = p.reply_comment(&first, "deux", "Moi", "").unwrap();
        p.reply_comment(&first, "trois", "Moi", "").unwrap();
        assert!(p.delete_comment(&reply));
        assert_eq!(texts(&p), [("un".into(), vec!["trois".to_string()], false)]);
        assert!(p.delete_comment(&first));
        assert!(!p.delete_comment(&first));
        assert!(p.threads().is_empty());
        assert!(p.comments.values().all(|c| c.deleted && c.text.is_empty()));
        assert!(!p.edit_comment(&first, "de retour"));
    }

    /// Two people comment the same page before seeing each other's changes: both copies end
    /// up the same, whichever page was edited last.
    #[test]
    fn two_copies_merge_comment_by_comment() {
        let mut base = Page::new("P", None);
        let block = base.blocks[0].id.clone();
        let first = base.add_comment(&block, "Question", "Moi", "").unwrap();
        let old = base.reply_comment(&first, "à effacer", "Moi", "").unwrap();
        let (mut a, mut b) = (base.clone(), base.clone());
        a.reply_comment(&first, "de A", "A", "").unwrap();
        a.set_thread_resolved(&first, true);
        b.reply_comment(&first, "de B", "B", "").unwrap();
        b.delete_comment(&old);
        // A's later edit of what B deleted doesn't bring it back.
        a.comments.get_mut(&old).unwrap().updated = u64::MAX - 1;
        let (a0, b0) = (a.clone(), b.clone());
        assert!(crate::collab::merge_page(&mut a, &b0));
        assert!(crate::collab::merge_page(&mut b, &a0));
        let want = [(
            "Question".to_string(),
            vec!["de A".to_string(), "de B".to_string()],
            true,
        )];
        assert_eq!(texts(&a), want);
        assert_eq!(texts(&b), want);
        assert_eq!(a.comments, b.comments);
        assert!(!crate::collab::merge_page(&mut a, &b));
    }

    #[test]
    fn received_comments_are_cleaned() {
        let mut theirs = Page::new("P", None);
        let block = theirs.blocks[0].id.clone();
        let long = "x".repeat(crate::project::RECEIVED_CHAT_MAX + 50);
        let id = theirs
            .add_comment(&block, &long, "Nom\nsur deux lignes", "pas\nun id")
            .unwrap();
        let mut stray = theirs.comments[&id].clone();
        stray.id = "autre".into();
        theirs.comments.insert("clé".into(), stray);
        let mut merged = theirs.clone();
        merged.comments.clear();
        crate::collab::merge_page(&mut merged, &theirs);
        let new = crate::collab::received_new(theirs);
        for p in [&merged, &new] {
            assert_eq!(p.comments.len(), 1);
            let c = &p.comments[&id];
            assert_eq!(c.text.chars().count(), crate::project::RECEIVED_CHAT_MAX + 1);
            assert!(!c.author.contains('\n') && c.author_id.is_empty());
        }
    }

    #[test]
    fn copies_of_pages_and_projects() {
        let mut ws = Workspace::default();
        let id = ws.create_project("Projet", "");
        let p = ws.page_mut(&id).unwrap();
        let block = p.blocks[0].id.clone();
        p.add_comment(&block, "ici", "Moi", "").unwrap();
        // A duplicate starts without the discussion…
        let twin = ws.duplicate(&id).unwrap();
        assert!(ws.page(&twin).unwrap().comments.is_empty());
        // …a local copy of a project keeps it, on the copied block.
        let copy = ws.local_copy(&id).unwrap();
        let c = ws.page(&copy).unwrap();
        let t = c.threads();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].first.block, c.blocks[0].id);
        assert_ne!(t[0].first.block, block);
    }
}

/// One message of a project's team discussion.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ChatMsg {
    pub id: String,
    /// The project page it belongs to.
    pub project: String,
    /// The author's name when the message was written: shown when `author_id` names nobody.
    /// Copies made before `author_id` read it alone.
    pub author: String,
    /// The author's member id (`ProjectMember::id`) in a team space; empty elsewhere and on
    /// messages written before.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author_id: String,
    pub text: String,
    pub at: u64,
}

impl ChatMsg {
    /// The name to show: the member's current one, else the one written on the message
    /// (an old message, a member gone from the space or not received yet).
    pub fn author_name<'a>(&'a self, members: &'a [crate::project::ProjectMember]) -> &'a str {
        members
            .iter()
            .find(|m| !self.author_id.is_empty() && m.id == self.author_id && m.ai.is_empty())
            .map_or(&self.author, |m| &m.name)
    }

    /// Written by this person: by id when both are known, else by name.
    pub fn is_by(&self, my_id: &str, my_name: &str) -> bool {
        if self.author_id.is_empty() || my_id.is_empty() {
            self.author == my_name
        } else {
            self.author_id == my_id
        }
    }

    /// Both written by the same person (two members may bear the same name).
    pub fn same_author(&self, other: &ChatMsg) -> bool {
        self.author_id == other.author_id
            && (!self.author_id.is_empty() || self.author == other.author)
    }
}

impl Workspace {
    pub fn starter() -> Self {
        let mut ws = Workspace::default();
        ws.settings.workspace_name = crate::tr!("Mon espace", "My workspace").into();
        // Fixed ids and times: two people who start fresh and then sync share these pages
        // instead of getting two copies of each.
        let mut welcome = Page::new(
            crate::tr!("Bienvenue dans Orchestra !", "Welcome to Orchestra!"),
            None,
        );
        welcome.id = "start-bienvenue".into();
        welcome.created = 1;
        welcome.updated = 1;
        welcome.icon = "👋".into();
        welcome.blocks = vec![
            Block::new(
                BlockKind::Callout,
                crate::tr!(
                    "Orchestra réunit vos **projets**, les **IA** qui travaillent dessus (Claude Code, Codex, Gemini CLI…) et vos **notes**. Tout reste sur votre ordinateur : pas de compte, pas de serveur.",
                    "Orchestra brings together your **projects**, the **AIs** working on them (Claude Code, Codex, Gemini CLI…) and your **notes**. Everything stays on your computer: no account, no server."
                ),
            ),
            Block::new(
                BlockKind::Heading2,
                crate::tr!("Comment ça marche", "How it works"),
            ),
            Block::new(
                BlockKind::Numbered,
                crate::tr!(
                    "**Branchez une IA** : Paramètres › IA. Orchestra s'ajoute de lui-même (par MCP) aux IA installées ; elles peuvent alors lire et écrire ici.",
                    "**Plug in an AI**: Settings › AI. Orchestra adds itself (through MCP) to the installed AIs; they can then read and write here."
                ),
            ),
            Block::new(
                BlockKind::Numbered,
                crate::tr!(
                    "**Créez un projet** : Projets › Nouveau projet, avec son dossier. L'IA remplit l'état des lieux et propose des étapes.",
                    "**Create a project**: Projects › New project, with its folder. The AI fills in the state of play and proposes steps."
                ),
            ),
            Block::new(
                BlockKind::Numbered,
                crate::tr!(
                    "**Écrivez vos étapes** dans le cadre « Étapes » du projet : une étape par ligne, ce que vous voulez voir fait.",
                    "**Write your steps** in the project's « Steps » box: one step per line, what you want done."
                ),
            ),
            Block::new(
                BlockKind::Numbered,
                crate::tr!(
                    "**Lancez une IA en autonomie** : Orchestration. Elle prend les étapes une à une, dans une copie à part du dossier, sans dépasser le budget fixé.",
                    "**Start an AI on its own**: Orchestration. It takes the steps one by one, in a separate copy of the folder, within the budget you set."
                ),
            ),
            Block::new(
                BlockKind::Numbered,
                crate::tr!(
                    "**Répondez à ses questions** : Boîte de réception. Votre réponse lui parvient à l'étape suivante.",
                    "**Answer its questions**: Inbox. Your answer reaches it at the next step."
                ),
            ),
            Block::new(
                BlockKind::Numbered,
                crate::tr!(
                    "**Gardez son travail** : à la fin de la session, Fusionner ramène la copie dans votre projet, Abandonner la jette.",
                    "**Keep its work**: when the session ends, Merge brings the copy back into your project, Discard throws it away."
                ),
            ),
            Block::new(
                BlockKind::Heading2,
                crate::tr!("Dans la barre de gauche 👈", "In the left sidebar 👈"),
            ),
            Block::new(
                BlockKind::Bullet,
                crate::tr!(
                    "**Accueil** : ce qui demande votre attention et les pages récentes.",
                    "**Home**: what needs your attention and recent pages."
                ),
            ),
            Block::new(
                BlockKind::Bullet,
                crate::tr!(
                    "**Projets** : chaque projet, son état des lieux, ses étapes, ses sessions IA et ses versions (git).",
                    "**Projects**: each project, its state of play, steps, AI sessions and versions (git)."
                ),
            ),
            Block::new(
                BlockKind::Bullet,
                crate::tr!(
                    "**Orchestration** : lancer, suivre et arrêter les IA autonomes, et régler leurs limites.",
                    "**Orchestration**: start, follow and stop autonomous AIs, and set their limits."
                ),
            ),
            Block::new(
                BlockKind::Bullet,
                crate::tr!(
                    "**Boîte de réception** : « À traiter », ce qui attend une action de votre part, et « Activité », tout le reste.",
                    "**Inbox**: « To deal with », what waits for something you do, and « Activity », everything else."
                ),
            ),
            Block::new(
                BlockKind::Bullet,
                crate::tr!(
                    "**Projets** puis **Pages** : vos projets (un point vert quand une IA y travaille, orange quand elle attend votre réponse), puis vos notes, comme celle-ci ; elles ne quittent jamais votre ordinateur.",
                    "**Projects** then **Pages**: your projects (a green dot while an AI works on one, orange when it waits for your answer), then your notes, like this one; they never leave your computer."
                ),
            ),
            Block::new(
                BlockKind::Heading2,
                crate::tr!("Écrire dans une page", "Writing in a page"),
            ),
            Block::new(
                BlockKind::Todo,
                crate::tr!(
                    "Cliquez n'importe où et **tapez** `/` pour choisir un bloc : titres, tableaux, cases à cocher…",
                    "Click anywhere and **type** `/` to choose a block: headings, tables, checkboxes…"
                ),
            ),
            Block::new(
                BlockKind::Todo,
                crate::tr!(
                    "Tapez `/page` pour créer une **sous-page** et y ranger ce que vous voulez",
                    "Type `/page` to create a **subpage** and keep whatever you like in it"
                ),
            ),
            {
                let mut b = Block::new(
                    BlockKind::Toggle,
                    crate::tr!(
                        "Raccourcis utiles (cliquez sur le triangle)",
                        "Handy shortcuts (click the triangle)"
                    ),
                );
                b.extra = crate::tr!("Entrée crée un bloc, Maj+Entrée va à la ligne, Tab décale un bloc vers la droite.\n\
Glissez la poignée ⋯ à gauche d'un bloc pour le déplacer.\n\
Cmd/Ctrl+P ou K pour chercher dans toutes les pages.", "Enter creates a block, Shift+Enter breaks the line, Tab indents a block.\n\
Drag the ⋯ handle left of a block to move it.\n\
Cmd/Ctrl+P or K to search all pages.").into();
                b
            },
            Block::new(
                BlockKind::Heading2,
                crate::tr!("Travailler à plusieurs", "Working together"),
            ),
            Block::new(
                BlockKind::Paragraph,
                crate::tr!(
                    "Un projet partagé part chez votre équipe avec ses pages et sa discussion ; le reste reste privé. Le bouton « Inviter », en haut d'une page du projet, donne le lien à envoyer.",
                    "A shared project goes to your team with its pages and its discussion; everything else stays private. The “Invite” button, at the top of a page of the project, gives the link to send."
                ),
            ),
            Block::new(BlockKind::Divider, ""),
        ];
        let welcome_id = welcome.id.clone();
        ws.pages.push(welcome);
        let mut tasks = Page::new(crate::tr!("Tâches", "Tasks"), None);
        tasks.id = "start-taches".into();
        tasks.created = 1;
        tasks.updated = 1;
        tasks.icon = "✅".into();
        tasks.blocks.clear();
        tasks.database = Some(Database::new_default());
        ws.pages.push(tasks);
        let mut child = Page::new(crate::tr!("Notes", "Notes"), Some(welcome_id));
        child.id = "start-notes".into();
        child.created = 1;
        child.updated = 1;
        child.icon = "📄".into();
        ws.pages.push(child);
        // The welcome page links to its sub-page, like any parent page.
        if let Some(w) = ws.pages.iter_mut().find(|p| p.id == "start-bienvenue") {
            let mut link = Block::new(BlockKind::PageLink, "");
            link.id = "start-lien-notes".into();
            link.extra = "start-notes".into();
            w.blocks.push(link);
            for (i, b) in w.blocks.iter_mut().enumerate() {
                b.id = format!("start-b{i}");
            }
        }
        if let Some(t) = ws.pages.iter_mut().find(|p| p.id == "start-taches")
            && let Some(db) = t.database.as_mut()
        {
            for (i, c) in db.columns.iter_mut().enumerate() {
                let old = std::mem::replace(&mut c.id, format!("start-col{i}"));
                for r in db.rows.iter_mut() {
                    if let Some(v) = r.cells.remove(&old) {
                        r.cells.insert(c.id.clone(), v);
                    }
                }
            }
            for (i, r) in db.rows.iter_mut().enumerate() {
                r.id = format!("start-row{i}");
            }
        }
        ws
    }

    pub fn page(&self, id: &str) -> Option<&Page> {
        self.pages.iter().find(|p| p.id == id)
    }

    pub fn page_mut(&mut self, id: &str) -> Option<&mut Page> {
        self.pages.iter_mut().find(|p| p.id == id)
    }

    /// Find a page by id, or by exact (then partial) title, ignoring case.
    pub fn find_page(&self, key: &str) -> Option<&Page> {
        if let Some(p) = self.page(key) {
            return Some(p);
        }
        let k = key.trim().to_lowercase();
        self.pages
            .iter()
            .filter(|p| !p.trashed)
            .find(|p| p.title.to_lowercase() == k)
            .or_else(|| {
                self.pages
                    .iter()
                    .filter(|p| !p.trashed)
                    .find(|p| p.title.to_lowercase().contains(&k))
            })
    }

    /// The pages of "Rapports des IA" that hold days: the reports page itself (where older
    /// Orchestras put every day) and each folder in it (one per project, one for the daily
    /// summaries).
    fn report_shelves(&self) -> Vec<String> {
        let root = self.settings.orch.reports_page.as_str();
        if root.is_empty() || self.page(root).is_none_or(|p| p.trashed) {
            return vec![];
        }
        let mut out = vec![root.to_string()];
        out.extend(
            self.children(Some(root))
                .into_iter()
                .filter(|p| !is_report_day(&p.title))
                .map(|p| p.id.clone()),
        );
        out
    }

    /// Each shelf of "Rapports des IA" grows a page a day: in each, the day pages beyond the
    /// `REPORT_DAYS_KEPT` most recent ones are too many (to condense), oldest first. Only
    /// pages titled with a day (YYYY-MM-DD) count, so a summary page put there is left alone.
    pub fn old_report_days(&self) -> Vec<String> {
        let mut out = vec![];
        for shelf in self.report_shelves() {
            let mut days: Vec<&Page> = self
                .children(Some(&shelf))
                .into_iter()
                .filter(|p| is_report_day(&p.title))
                .collect();
            days.sort_by(|a, b| a.title.cmp(&b.title));
            let over = days.len().saturating_sub(REPORT_DAYS_KEPT);
            out.extend(days.into_iter().take(over).map(|p| p.id.clone()));
        }
        out
    }

    /// Condense the report days that are too many (`old_report_days`) into one summary page
    /// per shelf (the project's folder, or "Rapports des IA" itself): per day, each report's
    /// title and the steps it finished. The day pages then go to the trash (they can be
    /// brought back from there). Returns the first summary page and how many days went into
    /// the summaries; None when there was nothing to do.
    pub fn condense_old_reports(&mut self) -> Option<(String, usize)> {
        let days = self.old_report_days();
        if days.is_empty() {
            return None;
        }
        let mut shelves: Vec<(String, Vec<String>)> = vec![];
        for day in &days {
            let Some(parent) = self.page(day).and_then(|p| p.parent.clone()) else {
                continue;
            };
            match shelves.iter_mut().find(|(s, _)| *s == parent) {
                Some((_, d)) => d.push(day.clone()),
                None => shelves.push((parent, vec![day.clone()])),
            }
        }
        let mut first = None;
        for (shelf, days) in &shelves {
            let mut md = String::new();
            for day in days {
                let Some(d) = self.page(day) else { continue };
                md.push_str(&format!("## {}\n\n", d.title));
                let reports = self.children(Some(day));
                if reports.is_empty() {
                    md.push_str(crate::tr!("- (aucun rapport)\n", "- (no report)\n"));
                }
                for r in reports {
                    let steps = finished_steps(r);
                    if steps.is_empty() {
                        md.push_str(&format!("- {}\n", r.display_title()));
                    } else {
                        md.push_str(&format!(
                            "- **{}** : {}\n",
                            r.display_title(),
                            steps.join(" ; ")
                        ));
                    }
                }
                md.push('\n');
            }
            let blocks = crate::store::page_from_markdown(&md, "").blocks;
            let title = crate::tr!("Synthèse des anciens rapports", "Summary of older reports");
            let existing = self
                .children(Some(shelf))
                .iter()
                .find(|p| p.title == title)
                .map(|p| p.id.clone());
            let id = existing.unwrap_or_else(|| {
                let id = self.create_page(title, Some(shelf.clone()));
                if let Some(p) = self.page_mut(&id) {
                    p.icon = "🗂".into();
                    p.blocks.clear();
                }
                id
            });
            if let Some(p) = self.page_mut(&id) {
                p.blocks.extend(blocks);
                p.touch();
            }
            for day in days {
                self.set_trashed(day, true);
            }
            first.get_or_insert(id);
        }
        first.map(|id| (id, days.len()))
    }

    /// "Rapports des IA", created when missing (or in the trash).
    pub fn reports_root(&mut self) -> String {
        let id = self.settings.orch.reports_page.clone();
        if self.page(&id).is_some_and(|p| !p.trashed) {
            return id;
        }
        let id = self.create_page(crate::tr!("Rapports des IA", "AI reports"), None);
        if let Some(p) = self.page_mut(&id) {
            p.icon = "📒".into();
        }
        self.settings.orch.reports_page = id.clone();
        id
    }

    /// The page titled `title` under `parent`, created (with `icon`) when there is none.
    fn child_titled(&mut self, parent: &str, title: &str, icon: &str) -> String {
        if let Some(p) = self.children(Some(parent)).iter().find(|p| p.title == title) {
            return p.id.clone();
        }
        let id = self.create_page(title, Some(parent.to_string()));
        if let Some(p) = self.page_mut(&id) {
            p.icon = icon.into();
        }
        id
    }

    /// The folder of "Rapports des IA" for the reports of `project` (its title), or for the
    /// daily summaries when None: the reports of one project never mixed with another's.
    /// Not inside the project's own page: a shared project would send its reports to the
    /// other members.
    pub fn report_shelf(&mut self, project: Option<&str>) -> String {
        let root = self.reports_root();
        match project {
            Some(id) => {
                let title = self
                    .page(id)
                    .map(|p| p.display_title())
                    .unwrap_or_else(|| crate::tr!("Autres", "Other").to_string());
                self.child_titled(&root, &title, "📁")
            }
            None => self.child_titled(&root, daily_shelf_title(), "🗓"),
        }
    }

    /// The page of `day` in the folder of `project` (None: the daily summaries), created
    /// when missing: where a report of that day goes.
    pub fn report_day(&mut self, project: Option<&str>, day: &str) -> String {
        let shelf = self.report_shelf(project);
        self.child_titled(&shelf, day, "📅")
    }

    /// The reports that older Orchestras put straight in "Rapports des IA › <day>", all
    /// projects mixed, moved to their project's folder (« Rapports des IA › <project> ›
    /// <day> »); a day page left empty goes to the trash. The project of a report is the
    /// session's that wrote it, else the one its title starts with (« <project> · 14:05 »);
    /// a daily summary goes to the daily summaries. Returns how many reports moved.
    pub fn sort_reports_by_project(&mut self) -> usize {
        let root = self.settings.orch.reports_page.clone();
        if root.is_empty() || self.page(&root).is_none_or(|p| p.trashed) {
            return 0;
        }
        let days: Vec<(String, String)> = self
            .children(Some(&root))
            .into_iter()
            .filter(|p| is_report_day(&p.title))
            .map(|p| (p.id.clone(), p.title.clone()))
            .collect();
        let mut moved = 0;
        for (day_id, day) in days {
            let reports: Vec<(String, String)> = self
                .children(Some(&day_id))
                .into_iter()
                .map(|p| (p.id.clone(), p.title.clone()))
                .collect();
            for (id, title) in reports {
                let project = self.report_project(&id, &title);
                let daily = project.is_none() && is_daily_title(&title);
                let target = if project.is_some() || daily {
                    self.report_day(project.as_deref(), &day)
                } else {
                    // Neither a session's report nor a summary: left where the person put it.
                    continue;
                };
                if let Some(p) = self.page_mut(&id) {
                    p.parent = Some(target);
                    p.touch();
                    moved += 1;
                }
            }
            if self.children(Some(&day_id)).is_empty() {
                self.set_trashed(&day_id, true);
                if let Some(r) = self.page_mut(&root) {
                    r.blocks
                        .retain(|b| !(b.kind == BlockKind::PageLink && b.extra == day_id));
                    r.touch();
                }
            }
        }
        moved
    }

    /// The project a report page belongs to: the session's that wrote it (`RunRecord::report`),
    /// else the project whose title starts the report's (« <project> · 14:05 »).
    fn report_project(&self, report: &str, title: &str) -> Option<String> {
        if let Some(r) = self
            .runs
            .iter()
            .find(|r| r.report.as_deref() == Some(report))
            && self.page(&r.project).is_some_and(|p| !p.trashed)
        {
            return Some(r.project.clone());
        }
        let (name, _) = title.rsplit_once(" · ")?;
        self.pages
            .iter()
            .find(|p| !p.trashed && p.project.is_some() && p.display_title() == name)
            .map(|p| p.id.clone())
    }

    pub fn children(&self, parent: Option<&str>) -> Vec<&Page> {
        self.pages
            .iter()
            .filter(|p| !p.trashed && p.parent.as_deref() == parent)
            .collect()
    }

    pub fn path_of(&self, id: &str) -> Vec<String> {
        let mut out = vec![];
        let mut cur = self.page(id);
        let mut guard = 0;
        while let Some(p) = cur {
            out.push(p.id.clone());
            cur = p.parent.as_deref().and_then(|pid| self.page(pid));
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        out.reverse();
        out
    }

    pub fn descendants(&self, id: &str) -> Vec<String> {
        let mut out = vec![];
        let mut stack = vec![id.to_string()];
        while let Some(cur) = stack.pop() {
            for p in self
                .pages
                .iter()
                .filter(|p| p.parent.as_deref() == Some(cur.as_str()))
            {
                if !out.contains(&p.id) && p.id != id {
                    out.push(p.id.clone());
                    stack.push(p.id.clone());
                }
            }
        }
        out
    }

    pub fn create_page(&mut self, title: &str, parent: Option<String>) -> String {
        let p = Page::new(title, parent.clone());
        let id = p.id.clone();
        self.pages.push(p);
        if let Some(pid) = parent
            && let Some(par) = self.page_mut(&pid)
        {
            // A project lists its pages in its "Pages" card: no link at the bottom of its text.
            if par.database.is_none() && par.project.is_none() {
                let mut b = Block::new(BlockKind::PageLink, "");
                b.extra = id.clone();
                par.blocks.push(b);
            }
            par.touch();
        }
        id
    }

    /// The « Leçons » page of `project`: the one the project remembers (renamed or not), else
    /// its sub-page of that name (one the person made). Only ever a page of the project
    /// itself, whatever a shared copy says: never another of our pages.
    pub fn lessons_page(&self, project: &str) -> Option<String> {
        let kept = &self.page(project)?.project.as_ref()?.lessons_page;
        let pages = self.children(Some(project));
        pages
            .iter()
            .find(|p| p.id == *kept)
            .or_else(|| {
                pages
                    .iter()
                    .find(|p| p.database.is_none() && is_lessons_title(&p.title))
            })
            .map(|p| p.id.clone())
    }

    /// What the « Leçons » page of `project` says, one text per block, in the page's order:
    /// the lessons sessions left and what the person wrote there. Headings, dividers and
    /// links to pages aren't lessons.
    pub fn lessons(&self, project: &str) -> Vec<String> {
        let Some(page) = self.lessons_page(project).and_then(|id| self.page(&id)) else {
            return vec![];
        };
        page.blocks
            .iter()
            .filter(|b| is_lesson(b))
            .map(|b| b.text.clone())
            .collect()
    }

    /// The lessons of the « Leçons » page that came back in at least `RECURRING_SESSIONS`
    /// sessions, the most frequent first. Each block was written by one session (or the
    /// person), plus the sessions that gave it again word for word (`lesson_repeats`); a
    /// lesson in other words is another block, gathered with those it resembles
    /// (`similar_lessons`). A block belongs to one recurring lesson at most.
    pub fn recurring_lessons(&self, project: &str) -> Vec<RecurringLesson> {
        let Some(pr) = self.page(project).and_then(|p| p.project.as_ref()) else {
            return vec![];
        };
        let Some(page) = self.lessons_page(project).and_then(|id| self.page(&id)) else {
            return vec![];
        };
        let lessons: Vec<(&Block, std::collections::BTreeSet<String>, usize)> = page
            .blocks
            .iter()
            .filter(|b| is_lesson(b))
            .map(|b| {
                let again = pr.lesson_repeats.get(&b.id).copied().unwrap_or(0) as usize;
                (b, lesson_stems(&b.text), 1 + again)
            })
            .collect();
        let n = lessons.len();
        let mut alike = vec![vec![false; n]; n];
        for i in 0..n {
            alike[i][i] = true;
            for j in i + 1..n {
                let s = similar_lessons(&lessons[i].1, &lessons[j].1);
                alike[i][j] = s;
                alike[j][i] = s;
            }
        }
        let mut used = vec![false; n];
        let near = |i: usize, j: usize, used: &[bool]| !used[j] && alike[i][j];
        let mut out = vec![];
        loop {
            // The lesson whose look-alikes not taken yet came from the most sessions; on a
            // tie, the latest.
            let mut best: Option<(usize, usize)> = None;
            for i in (0..n).filter(|&i| !used[i]) {
                let w: usize = (0..n)
                    .filter(|&j| near(i, j, &used))
                    .map(|j| lessons[j].2)
                    .sum();
                if best.is_none_or(|(_, bw)| w >= bw) {
                    best = Some((i, w));
                }
            }
            let Some((i, sessions)) = best.filter(|&(_, w)| w >= RECURRING_SESSIONS) else {
                break;
            };
            let mut members: Vec<usize> = (0..n).filter(|&j| near(i, j, &used)).collect();
            for &j in &members {
                used[j] = true;
            }
            let blocks = members.iter().map(|&j| lessons[j].0.id.clone()).collect();
            let latest = members.pop().unwrap_or(i);
            out.push(RecurringLesson {
                text: lessons[latest].0.text.clone(),
                others: members.iter().map(|&j| lessons[j].0.text.clone()).collect(),
                sessions,
                blocks,
            });
        }
        out
    }

    /// What the project's « Objectifs » page says (a page right under the project, written by
    /// the person), one text per block in the page's order; headings kept, dividers and links
    /// to pages left out. Empty without such a page.
    pub fn objectives(&self, project: &str) -> Vec<String> {
        use BlockKind::*;
        let pages = self.children(Some(project));
        let Some(page) = pages
            .iter()
            .find(|p| p.database.is_none() && is_objectives_title(&p.title))
        else {
            return vec![];
        };
        page.blocks
            .iter()
            .filter(|b| !matches!(b.kind, Divider | PageLink) && !b.text.trim().is_empty())
            .map(|b| b.text.clone())
            .collect()
    }

    /// Add a session's lessons to the project's « Leçons » page, created when missing. Those
    /// already written there are left out, and what the person wrote stays as it is; those
    /// are counted as given again (`Project::lesson_repeats`), once per call: one call is one
    /// session. Returns how many were added.
    pub fn keep_lessons(&mut self, project: &str, lessons: &[String]) -> usize {
        if self.page(project).is_none_or(|p| p.project.is_none()) {
            return 0;
        }
        let found = self.lessons_page(project);
        // The page's blocks: their key, and their id (None: added by this call).
        let mut seen: Vec<(String, Option<String>)> = found
            .as_deref()
            .and_then(|id| self.page(id))
            .map(|p| {
                p.blocks
                    .iter()
                    .map(|b| (lesson_key(&b.text), Some(b.id.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let mut new = vec![];
        let mut again = vec![];
        for lesson in lessons {
            let key = lesson_key(lesson);
            if key.is_empty() {
                continue;
            }
            match seen.iter().find(|(k, _)| *k == key) {
                Some((_, Some(id))) if !again.contains(id) => again.push(id.clone()),
                Some(_) => {}
                None => {
                    seen.push((key, None));
                    new.push(Block::new(BlockKind::Bullet, lesson.as_str()));
                }
            }
        }
        if !again.is_empty()
            && let Some(p) = self.page_mut(project)
            && let Some(pr) = p.project.as_mut()
        {
            // Blocks no longer on the page are forgotten.
            let on_page: Vec<&String> = seen.iter().filter_map(|(_, id)| id.as_ref()).collect();
            pr.lesson_repeats.retain(|id, _| on_page.contains(&id));
            for id in again {
                *pr.lesson_repeats.entry(id).or_default() += 1;
            }
            p.touch();
        }
        let added = new.len();
        if added == 0 {
            return 0;
        }
        let id = found.unwrap_or_else(|| {
            let id = self.create_page(lessons_title(), Some(project.to_string()));
            if let Some(p) = self.page_mut(&id) {
                p.icon = "💡".into();
                p.blocks.clear();
            }
            id
        });
        if let Some(p) = self.page_mut(&id) {
            p.blocks.extend(new);
            p.touch();
        }
        if let Some(p) = self.page_mut(project)
            && let Some(pr) = p.project.as_mut()
            && pr.lessons_page != id
        {
            pr.lessons_page = id;
            p.touch();
        }
        added
    }

    /// Move a page and its sub-pages to the trash (or bring them back).
    pub fn set_trashed(&mut self, id: &str, trashed: bool) {
        let mut ids = self.descendants(id);
        ids.push(id.to_string());
        let t = now_ms();
        for p in self.pages.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.trashed = trashed;
            p.trashed_at = if trashed { t } else { 0 };
            p.trashed_by.clear();
            p.updated = t;
        }
        if !trashed {
            // A restored page whose parent is still in the trash goes to the top level.
            let parent = self.page(id).and_then(|p| p.parent.clone());
            if let Some(par) = parent
                && self.page(&par).map(|p| p.trashed).unwrap_or(true)
                && let Some(p) = self.page_mut(id)
            {
                p.parent = None;
            }
        }
    }

    pub fn delete_forever(&mut self, id: &str) {
        let mut ids = self.descendants(id);
        ids.push(id.to_string());
        let t = now_ms();
        self.pages.retain(|p| !ids.contains(&p.id));
        for i in ids {
            self.deleted.insert(i, t);
        }
    }

    pub fn duplicate(&mut self, id: &str) -> Option<String> {
        let mut copy = self.page(id)?.clone();
        copy.id = new_id();
        copy.title = format!("{} (copie)", copy.title);
        for b in copy.blocks.iter_mut() {
            b.id = new_id();
        }
        // The discussion stays on the original.
        copy.comments.clear();
        let t = now_ms();
        copy.created = t;
        copy.updated = t;
        let nid = copy.id.clone();
        self.pages.push(copy);
        Some(nid)
    }

    /// Text search over titles, blocks and database cells. Returns (page id, snippet).
    pub fn search(&self, query: &str) -> Vec<(String, String)> {
        let q = query.trim().to_lowercase();
        let mut out = vec![];
        if q.is_empty() {
            for p in self.pages.iter().filter(|p| !p.trashed) {
                out.push((p.id.clone(), String::new()));
            }
            return out;
        }
        for p in self.pages.iter().filter(|p| !p.trashed) {
            if p.title.to_lowercase().contains(&q) {
                out.push((p.id.clone(), String::new()));
                continue;
            }
            let mut hit = p
                .blocks
                .iter()
                .map(|b| {
                    format!(
                        "{} {}",
                        b.text,
                        if b.kind == BlockKind::Toggle {
                            &b.extra
                        } else {
                            ""
                        }
                    )
                })
                .find(|t| t.to_lowercase().contains(&q));
            if hit.is_none()
                && let Some(db) = &p.database
            {
                hit = db
                    .rows
                    .iter()
                    .flat_map(|r| r.cells.values())
                    .find(|v| v.to_lowercase().contains(&q))
                    .cloned();
            }
            if let Some(h) = hit {
                out.push((p.id.clone(), snippet(&h, &q)));
            }
        }
        out
    }
}

fn snippet(text: &str, q: &str) -> String {
    let lower = text.to_lowercase();
    let chars: Vec<char> = text.chars().collect();
    let pos = lower
        .find(q)
        .map(|b| lower[..b].chars().count())
        .unwrap_or(0);
    let start = pos.saturating_sub(30);
    let end = (pos + q.chars().count() + 50).min(chars.len());
    let mut s: String = chars[start..end].iter().collect();
    s = s.replace('\n', " ");
    if start > 0 {
        s = format!("…{s}");
    }
    if end < chars.len() {
        s.push('…');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::original::*;

    #[test]
    fn block_highlights_survive_page_serialization_and_old_blocks_default_to_none() {
        let old: super::Block = serde_json::from_str(r#"{"id":"old","kind":"paragraph"}"#).unwrap();
        assert_eq!(old.highlight, None);

        let mut page = super::Page::new("Notes", None);
        page.blocks[0].highlight = Some(super::HighlightColor::Yellow);
        let back: super::Page =
            serde_json::from_str(&serde_json::to_string(&page).unwrap()).unwrap();
        assert_eq!(
            back.blocks[0].highlight,
            Some(super::HighlightColor::Yellow)
        );
    }

    /// Seen in the inbox: every shown message is read, but a question still with the
    /// responder stays unread for when the person gets it.
    #[test]
    fn seen_inbox_messages_are_read_except_those_being_sorted() {
        let mut ws = super::Workspace::default();
        ws.notify("fin", "p", "Fin", "", None);
        ws.notify("question", "p", "Question", "", None);
        ws.inbox[1].triage = super::TRIAGE_RUNNING.into();
        ws.notify("rapport", "p", "Rapport", "", None);
        ws.inbox[2].read = true;
        assert_eq!(ws.mark_inbox_seen(), 1);
        assert_eq!(ws.unread(), 1);
        assert!(!ws.inbox[1].read);
        assert_eq!(ws.mark_inbox_seen(), 0);
    }

    /// The responder's verdict, written on disk while the app had changes to save, isn't lost:
    /// its question would never reach the person.
    #[test]
    fn a_question_sorted_on_disk_is_taken_in_by_a_save() {
        let none = std::collections::HashSet::new();
        let mut ws = super::Workspace::default();
        ws.notify("question", "p", "Q", "A ou B ?", None);
        ws.inbox[0].triage = super::TRIAGE_RUNNING.into();
        let running = ws.inbox.clone();
        assert!(!super::question_for_person(&ws.inbox, "p", 0));
        let mut disk = running.clone();
        disk[0].triage = super::TRIAGE_CHOICE.into();
        disk[0].options = vec!["A".into(), "B".into()];
        ws.merge_inbox(&disk, &none);
        assert_eq!(ws.inbox, disk);
        assert!(super::question_for_person(&ws.inbox, "p", 0));
        // A copy from before the verdict takes nothing back.
        ws.merge_inbox(&running, &none);
        assert_eq!(ws.inbox, disk);
        // The person answered meanwhile: theirs stands.
        ws.inbox = running.clone();
        ws.inbox[0].answer = "B".into();
        disk[0].answer = "A".into();
        ws.merge_inbox(&disk, &none);
        assert_eq!((ws.inbox[0].answer.as_str(), ws.inbox[0].being_sorted()), ("B", false));
        // New ones come in, deleted ones don't come back.
        ws.inbox.clear();
        ws.merge_inbox(&disk, &[disk[0].id.clone()].into());
        assert!(ws.inbox.is_empty());
        ws.merge_inbox(&disk, &none);
        assert_eq!(ws.inbox, disk);
    }

    /// A Crafting App is off until switched on, once; switched off, it isn't saved at all.
    #[test]
    fn craft_switches_are_kept() {
        let mut s = super::Settings::default();
        assert!(!s.craft_enabled("wordcraft"), "off by default");
        s.set_craft_enabled("wordcraft", true);
        s.set_craft_enabled("wordcraft", true);
        s.set_craft_enabled("pdfcraft", true);
        assert_eq!(s.craft_on, ["wordcraft", "pdfcraft"], "no duplicate");
        let json = serde_json::to_string(&s).unwrap();
        let back: super::Settings = serde_json::from_str(&json).unwrap();
        assert!(back.craft_enabled("wordcraft") && back.craft_enabled("pdfcraft"));
        s.set_craft_enabled("wordcraft", false);
        s.set_craft_enabled("pdfcraft", false);
        assert!(!s.craft_enabled("wordcraft"));
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("craft_on"), "nothing written when all are off");
    }

    #[test]
    fn the_objectives_are_read_from_the_projects_page() {
        use super::{Block, BlockKind};
        let mut ws = super::Workspace::default();
        let id = ws.create_page("Appli", None);
        ws.page_mut(&id).unwrap().project = Some(Default::default());
        assert!(ws.objectives(&id).is_empty());
        // A page of that name elsewhere is not the project's.
        let elsewhere = ws.create_page("Objectifs", None);
        ws.page_mut(&elsewhere).unwrap().blocks = vec![Block::new(BlockKind::Bullet, "Pas celui-ci")];
        assert!(ws.objectives(&id).is_empty());

        let page = ws.create_page("Objectifs", Some(id.clone()));
        ws.page_mut(&page).unwrap().blocks = vec![
            Block::new(BlockKind::Heading2, "Ce trimestre"),
            Block::new(BlockKind::Bullet, "Synchronisation fiable"),
            Block::new(BlockKind::Divider, ""),
            Block::new(BlockKind::Paragraph, "  "),
        ];
        assert_eq!(ws.objectives(&id), ["Ce trimestre", "Synchronisation fiable"]);
    }

    #[test]
    fn lessons_go_to_the_project_page_the_person_may_edit() {
        let mut ws = super::Workspace::default();
        let id = ws.create_page("Appli", None);
        ws.page_mut(&id).unwrap().project = Some(Default::default());
        assert_eq!(ws.keep_lessons(&id, &[]), 0);
        assert!(ws.lessons_page(&id).is_none(), "no empty page");

        let first = ["Compiler avec `cargo build`.".to_string()];
        assert_eq!(ws.keep_lessons(&id, &first), 1);
        let page = ws.lessons_page(&id).unwrap();
        let p = ws.page(&page).unwrap();
        assert_eq!(p.parent.as_deref(), Some(id.as_str()));
        assert_eq!(p.blocks.len(), 1);
        assert_eq!(p.blocks[0].text, first[0]);

        // The person renames the page and writes in it: it stays the same one, their text
        // too, and a lesson already there is not written twice.
        let p = ws.page_mut(&page).unwrap();
        p.title = "À savoir".into();
        p.blocks.push(super::Block::new(super::BlockKind::Paragraph, "À moi"));
        let more = [
            "compiler avec cargo build".to_string(),
            "Les tests écrivent dans un dossier temporaire.".to_string(),
        ];
        assert_eq!(ws.keep_lessons(&id, &more), 1);
        assert_eq!(ws.lessons_page(&id), Some(page.clone()));
        let blocks = &ws.page(&page).unwrap().blocks;
        let texts: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts, [first[0].as_str(), "À moi", more[1].as_str()]);

        // What the next sessions read: those texts, without headings or empty lines.
        let p = ws.page_mut(&page).unwrap();
        p.blocks.push(super::Block::new(super::BlockKind::Heading2, "Titre"));
        p.blocks.push(super::Block::new(super::BlockKind::Paragraph, "  "));
        assert_eq!(ws.lessons(&id), [first[0].as_str(), "À moi", more[1].as_str()]);
        assert!(ws.lessons(&page).is_empty(), "not a project");

        // In the trash: a new one at the next lessons.
        ws.set_trashed(&page, true);
        assert!(ws.lessons_page(&id).is_none());
        assert_eq!(ws.keep_lessons(&id, &first), 1);
        assert_ne!(ws.lessons_page(&id), Some(page));

        // A shared copy naming a page of ours that isn't the project's: left alone.
        let private = ws.create_page("Journal", None);
        let new = ws.lessons_page(&id).unwrap();
        ws.set_trashed(&new, true);
        ws.page_mut(&id).unwrap().project.as_mut().unwrap().lessons_page = private.clone();
        assert!(ws.lessons_page(&id).is_none());
        // A « Leçons » page the person made themselves is taken.
        let own = ws.create_page("Leçons", Some(id.clone()));
        assert_eq!(ws.lessons_page(&id), Some(own));
        assert_eq!(ws.keep_lessons(&private, &first), 0, "not a project");
    }

    /// A lesson given by three sessions, in the same words or in others, is recurring; two
    /// sessions or lessons on other things are not.
    #[test]
    fn a_lesson_back_in_three_sessions_is_recurring() {
        let mut ws = super::Workspace::default();
        let id = ws.create_page("Appli", None);
        ws.page_mut(&id).unwrap().project = Some(Default::default());
        assert!(ws.recurring_lessons(&id).is_empty(), "no page");

        // Word for word: counted at each session, once per session.
        let same = "Compiler avec `cargo build`.".to_string();
        ws.keep_lessons(&id, &[same.clone()]);
        ws.keep_lessons(&id, &[same.clone(), "compiler avec cargo build".into()]);
        assert!(ws.recurring_lessons(&id).is_empty(), "two sessions");
        assert_eq!(
            ws.keep_lessons(&id, &[same.clone()]),
            0,
            "not written again"
        );
        let r = ws.recurring_lessons(&id);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].text.as_str(), r[0].sessions), (same.as_str(), 3));
        assert!(r[0].others.is_empty());

        // In other words (three sessions of this project said so), among unrelated lessons.
        let calib = "`src/calib.rs` n'est pas rustfmt-propre de base : on peut lancer `rustfmt --edition 2024 src/calib.rs` sur ce seul fichier, mais pas sur toute la crate.";
        let rich = "`src/app/rich.rs` n'est pas rustfmt-propre de base, dans ses tests. Ne lancez pas `rustfmt` dessus pour une petite modification, sinon le diff s'allonge.";
        let settings = "`src/app/settings.rs` n'est pas rustfmt-propre à la base : remettez en forme vos lignes à la main au lieu de lancer `rustfmt` sur le fichier.";
        let other = [
            "Pour vérifier une config `curl -K` sans service extérieur, on peut lancer `nc -l 127.0.0.1` en arrière-plan et regarder la requête reçue.",
            "`curl` passe par `--proto =https`, donc on ne peut pas vérifier les envois avec `nc`. Les requêtes se vérifient avec les tests de `read_config` et `send_config`.",
            "Seuls trois gestes marquent un message comme lu : l'ouvrir, y répondre ou cliquer « Tout marquer comme lu » (`src/app/orch_ui/inbox.rs`).",
        ];
        ws.keep_lessons(&id, &[calib.into(), other[0].into()]);
        ws.keep_lessons(&id, &[rich.into(), other[1].into()]);
        assert_eq!(ws.recurring_lessons(&id).len(), 1, "rustfmt: two sessions");
        ws.keep_lessons(&id, &[settings.into(), other[2].into()]);
        let r = ws.recurring_lessons(&id);
        assert_eq!(r.len(), 2, "{r:#?}");
        assert_eq!(r[0].text, settings, "the latest wording");
        assert_eq!(r[0].others, [calib, rich]);
        assert_eq!(r[0].sessions, 3);
        assert_eq!(r[1].text, same);

        // A shared copy keeps the most sessions either computer counted.
        let page = ws.lessons_page(&id).unwrap();
        let block = ws.page(&page).unwrap().blocks[0].id.clone();
        let ours = ws.page(&id).unwrap().project.clone().unwrap();
        let mut theirs = ours.clone();
        theirs.lesson_repeats.insert(block.clone(), 1);
        theirs.keep_local(Some(&ours));
        assert_eq!(theirs.lesson_repeats[&block], 2);

        // « En faire un skill ? » refused: a new wording of the lesson keeps the answer.
        let rustfmt = ws.recurring_lessons(&id)[0].blocks.clone();
        assert_eq!(rustfmt.len(), 3);
        let pr = ws.page_mut(&id).unwrap().project.as_mut().unwrap();
        assert_eq!(pr.lesson_skill(&rustfmt), None);
        pr.choose_lesson_skill(&rustfmt, Some(false));
        ws.keep_lessons(
            &id,
            &["`src/model.rs` n'est pas rustfmt-propre de base : ne lancez pas `rustfmt` sur tout le fichier.".into()],
        );
        let r = ws.recurring_lessons(&id);
        assert_eq!(r[0].blocks.len(), 4);
        let pr = ws.page(&id).unwrap().project.clone().unwrap();
        assert_eq!(pr.lesson_skill(&r[0].blocks), Some(false));
        assert_eq!(pr.lesson_skill(&r[1].blocks), None, "another lesson");
        // Between two copies, the latest answer wins.
        let mut theirs = pr.clone();
        for c in theirs.lesson_skills.values_mut() {
            c.accepted = Some(true);
            c.at += 1;
        }
        let mine = theirs.clone();
        let mut old = pr.clone();
        old.keep_local(Some(&mine));
        assert_eq!(old.lesson_skill(&r[0].blocks), Some(true), "ours is newer");
        theirs.keep_local(Some(&pr));
        assert_eq!(
            theirs.lesson_skill(&r[0].blocks),
            Some(true),
            "theirs is newer"
        );
    }

    /// Beyond the most recent days kept, the oldest report days are found, and only days.
    #[test]
    fn too_many_report_days_are_found() {
        let mut ws = super::Workspace::default();
        assert!(ws.old_report_days().is_empty(), "no reports page yet");
        let root = ws.create_page("Rapports des IA", None);
        ws.settings.orch.reports_page = root.clone();
        let kept = super::REPORT_DAYS_KEPT;
        let mut ids = vec![];
        for d in 1..=kept {
            ids.push(ws.create_page(&format!("2026-10-{d:02}"), Some(root.clone())));
        }
        ws.create_page("Synthèse", Some(root.clone()));
        assert!(
            ws.old_report_days().is_empty(),
            "exactly the days kept: not too many"
        );
        // Two older days and one newer, created in any order.
        let old2 = ws.create_page("2026-09-02", Some(root.clone()));
        let old1 = ws.create_page("2026-09-01", Some(root.clone()));
        ws.create_page("2026-11-20", Some(root.clone()));
        // The 3 oldest go over: 09-01, 09-02, then 10-01.
        assert_eq!(ws.old_report_days(), vec![old1, old2, ids[0].clone()]);
        // A trashed day doesn't count.
        let i = ws.pages.iter().position(|p| p.id == ids[0]).unwrap();
        ws.pages[i].trashed = true;
        assert_eq!(ws.old_report_days().len(), 2);
    }

    /// Each project's reports go to its own folder of "Rapports des IA", the daily summaries
    /// to theirs; the reports of older versions, all mixed under each day, are sorted the same.
    #[test]
    fn reports_are_kept_by_project() {
        let mut ws = super::Workspace::default();
        let orch = ws.create_page("Orchestra", None);
        ws.page_mut(&orch).unwrap().project = Some(super::Project::new(""));
        let ecole = ws.create_page("École", None);
        ws.page_mut(&ecole).unwrap().project = Some(super::Project::new(""));
        // New reports: root › project › day, one folder per project, made once.
        let d1 = ws.report_day(Some(&orch), "2026-11-21");
        let d2 = ws.report_day(Some(&ecole), "2026-11-21");
        assert_ne!(d1, d2, "two projects, two folders");
        assert_eq!(ws.report_day(Some(&orch), "2026-11-21"), d1, "found again");
        let root = ws.settings.orch.reports_page.clone();
        let folder = |ws: &super::Workspace, day: &str| {
            let f = ws.page(day).unwrap().parent.clone().unwrap();
            let p = ws.page(&f).unwrap();
            assert_eq!(p.parent.as_deref(), Some(root.as_str()));
            p.title.clone()
        };
        assert_eq!(folder(&ws, &d1), "Orchestra");
        assert_eq!(folder(&ws, &d2), "École");
        let daily = ws.report_day(None, "2026-11-21");
        assert_eq!(folder(&ws, &daily), super::daily_shelf_title());
        // Not in the project's own page (a shared project would send them to the others).
        assert!(ws.children(Some(&orch)).is_empty());

        // An older layout: root › day › reports of every project.
        let old_day = ws.create_page("2026-11-20", Some(root.clone()));
        let push =
            |ws: &mut super::Workspace, title: &str| ws.create_page(title, Some(old_day.clone()));
        let by_run = push(&mut ws, "Titre changé · 09:00");
        ws.runs.push(super::RunRecord {
            project: ecole.clone(),
            report: Some(by_run.clone()),
            ..Default::default()
        });
        let by_title = push(&mut ws, "Orchestra · 11:55");
        let summary = push(&mut ws, "Bilan de la journée");
        let mine = push(&mut ws, "Mes notes");
        assert_eq!(ws.sort_reports_by_project(), 3);
        let parent = |ws: &super::Workspace, id: &str| ws.page(id).unwrap().parent.clone().unwrap();
        assert_eq!(folder(&ws, &parent(&ws, &by_run)), "École", "the session's project");
        assert_eq!(folder(&ws, &parent(&ws, &by_title)), "Orchestra", "the title's project");
        assert_eq!(folder(&ws, &parent(&ws, &summary)), super::daily_shelf_title());
        assert_eq!(ws.page(&parent(&ws, &by_title)).unwrap().title, "2026-11-20", "same day");
        // A page the person put there stays, and so does its day.
        assert_eq!(parent(&ws, &mine), old_day);
        assert!(!ws.page(&old_day).unwrap().trashed);
        // Once its last page is gone, an old day goes to the trash; nothing moves twice.
        ws.page_mut(&mine).unwrap().parent = Some(d1.clone());
        assert_eq!(ws.sort_reports_by_project(), 0);
        assert!(ws.page(&old_day).unwrap().trashed);
        assert!(
            !ws.page(&root).unwrap().blocks.iter().any(|b| b.extra == old_day),
            "no link left to it"
        );
    }

    /// Too many days in a project's folder: condensed there, the other folders untouched.
    #[test]
    fn report_days_condense_in_their_project_folder() {
        let mut ws = super::Workspace::default();
        let orch = ws.create_page("Orchestra", None);
        ws.page_mut(&orch).unwrap().project = Some(super::Project::new(""));
        let ecole = ws.create_page("École", None);
        ws.page_mut(&ecole).unwrap().project = Some(super::Project::new(""));
        for d in 1..=super::REPORT_DAYS_KEPT + 1 {
            ws.report_day(Some(&orch), &format!("2026-10-{d:02}"));
        }
        ws.report_day(Some(&ecole), "2026-09-01");
        let old = ws.old_report_days();
        assert_eq!(old.len(), 1, "only the project with too many days");
        let shelf = ws.report_shelf(Some(&orch));
        assert_eq!(ws.page(&old[0]).unwrap().parent.as_deref(), Some(shelf.as_str()));
        let (sum, n) = ws.condense_old_reports().unwrap();
        assert_eq!(n, 1);
        assert_eq!(ws.page(&sum).unwrap().parent.as_deref(), Some(shelf.as_str()));
        assert!(ws.old_report_days().is_empty());
    }

    /// The days over go into one summary page (titles and finished steps), then to the trash;
    /// a second pass adds to the same summary.
    #[test]
    fn old_report_days_condense_into_one_summary() {
        let mut ws = super::Workspace::default();
        assert!(ws.condense_old_reports().is_none(), "nothing to condense");
        let root = ws.create_page("Rapports des IA", None);
        ws.settings.orch.reports_page = root.clone();
        let report = |ws: &mut super::Workspace, day: &str, title: &str, steps: &str| {
            let mut p = crate::store::page_from_markdown(
                &format!(
                    "# x\n\n## Étapes terminées\n\n{steps}\n\n## Commits\n\n- `abc Message`\n"
                ),
                title,
            );
            p.title = title.into();
            p.parent = Some(day.to_string());
            ws.pages.push(p);
        };
        let mut days = vec![];
        for d in 1..=super::REPORT_DAYS_KEPT + 2 {
            days.push(ws.create_page(&format!("2026-10-{d:02}"), Some(root.clone())));
        }
        report(
            &mut ws,
            &days[0],
            "Orchestra · 09:00",
            "- Écrire les tests\n- Corriger le bug",
        );
        report(&mut ws, &days[0], "Site · 14:00", "- aucune");
        let (sum, n) = ws.condense_old_reports().unwrap();
        assert_eq!(n, 2);
        let text: Vec<String> = ws
            .page(&sum)
            .unwrap()
            .blocks
            .iter()
            .map(|b| b.text.clone())
            .collect();
        let all = text.join("\n");
        assert!(all.contains("2026-10-01") && all.contains("2026-10-02"));
        assert!(
            all.contains("Orchestra · 09:00") && all.contains("Écrire les tests ; Corriger le bug")
        );
        assert!(all.contains("Site · 14:00") && !all.contains("aucune ;"));
        assert!(!all.contains("abc Message"), "commits are left out");
        // The two days are in the trash with their reports; the recent ones stay.
        assert!(ws.page(&days[0]).unwrap().trashed && ws.page(&days[1]).unwrap().trashed);
        assert!(
            ws.pages
                .iter()
                .filter(|p| p.parent.as_deref() == Some(days[0].as_str()))
                .all(|p| p.trashed)
        );
        assert!(!ws.page(&days[2]).unwrap().trashed);
        assert!(ws.old_report_days().is_empty());
        // A new day later: the oldest kept one goes into the same summary.
        ws.create_page("2026-11-01", Some(root.clone()));
        let (sum2, n2) = ws.condense_old_reports().unwrap();
        assert_eq!((sum2.as_str(), n2), (sum.as_str(), 1));
        assert!(
            ws.page(&sum)
                .unwrap()
                .blocks
                .iter()
                .any(|b| b.text.contains("2026-10-03"))
        );
        assert_eq!(
            ws.children(Some(&root))
                .iter()
                .filter(|p| p.title.starts_with("Synthèse") || p.title.starts_with("Summary"))
                .count(),
            1
        );
    }

    /// Suspended until a quota resets: latest per project, not running, soonest first.
    #[test]
    fn suspended_sessions_are_listed() {
        let run = |project: &str, resume_at: u64| super::RunRecord {
            project: project.into(),
            resume_at,
            ..Default::default()
        };
        let runs = vec![
            run("a", 500),
            run("b", 300),
            run("a", 900),
            run("c", 0),
            run("d", 50),
        ];
        // Now = 100: d is due (not suspended any more), c never was; a's latest wins.
        assert_eq!(super::suspended_runs(&runs, 100, &[]), vec![1, 2]);
        // A project already running again isn't shown as suspended.
        assert_eq!(super::suspended_runs(&runs, 100, &["b"]), vec![2]);
        assert!(super::suspended_runs(&runs, 1000, &[]).is_empty());
    }

    #[test]
    fn a_question_waits_until_answered() {
        let q = |project: &str, at: u64, answer: &str| super::InboxMsg {
            kind: "question".into(),
            project: project.into(),
            at,
            answer: answer.into(),
            ..Default::default()
        };
        let mut inbox = vec![q("p", 100, "")];
        assert!(super::question_pending(&inbox, "p", 50));
        // Another project's question, or one from before the session, doesn't hold it.
        assert!(!super::question_pending(&inbox, "x", 50));
        assert!(!super::question_pending(&inbox, "p", 200));
        inbox[0].answer = "oui".into();
        assert!(!super::question_pending(&inbox, "p", 50));
        // A blank answer isn't one.
        inbox[0].answer = "  ".into();
        assert!(super::question_pending(&inbox, "p", 50));
    }

    #[test]
    fn endless_sessions_stop_on_their_conditions() {
        let none = super::EndConditions::default();
        // No condition: only the budgets stop it, or nothing left to do twice in a row.
        assert!(none.reached(100 * 3_600_000, 50, 500, 0).is_none());
        assert!(
            none.reached(0, 0, 1, 1).is_none(),
            "one [[FINI]] isn't enough without « when done »"
        );
        assert!(none.reached(0, 0, 2, 2).is_some());
        let c = super::EndConditions {
            hours: Some(2.0),
            steps: Some(3),
            turns: Some(10),
            when_done: false,
        };
        assert!(c.reached(3_600_000, 2, 9, 0).is_none());
        assert!(c.reached(2 * 3_600_000, 0, 0, 0).is_some(), "time");
        assert!(c.reached(0, 3, 0, 0).is_some(), "steps");
        assert!(c.reached(0, 0, 10, 0).is_some(), "turns");
        let d = super::EndConditions {
            when_done: true,
            ..Default::default()
        };
        assert!(d.reached(0, 0, 1, 1).is_some());
        // Zero means « not set ».
        let z = super::EndConditions {
            hours: Some(0.0),
            steps: Some(0),
            turns: Some(0),
            when_done: false,
        };
        assert!(z.reached(10 * 3_600_000, 10, 10, 0).is_none());
    }

    #[test]
    fn zoom_is_clamped_like_the_original() {
        assert_eq!(clamp_zoom(0.3), ZOOM_MIN);
        assert_eq!(clamp_zoom(9.0), ZOOM_MAX);
        assert_eq!(clamp_zoom(ZOOM_DEFAULT + ZOOM_STEP), 1.1);
        assert_eq!(clamp_zoom(1.0 - 5.0 * ZOOM_STEP), 0.5);
    }

    #[test]
    fn stopped_sessions_resume_once_per_project() {
        use super::{RunRecord, due_resumes, resume_time};
        let run = |p: &str, at: u64| RunRecord {
            project: p.into(),
            resume_at: at,
            ..Default::default()
        };
        let runs = vec![
            run("a", resume_time(1_000)),
            run("a", resume_time(2_000)),
            run("b", 0),
            run("c", 999_999_999),
            run("d", 10),
        ];
        // Due: the latest of "a" and "d"; "b" has none, "c" not yet.
        assert_eq!(due_resumes(&runs, 100_000, &[]), vec![4, 1]);
        // A project already at work isn't started twice.
        assert_eq!(due_resumes(&runs, 100_000, &["a"]), vec![4]);
        assert!(due_resumes(&runs, 5, &[]).is_empty());
    }

    #[test]
    fn a_question_asked_again_is_recognised_and_sorting_is_shown() {
        let mut ws = super::Workspace::default();
        ws.notify("question", "p", "Q", "Dans cette copie autonome, vendor/rtk est vide : peux-tu le remplir ou me dire la commande du hook Codex ?", None);
        let again = "Dans cette copie autonome (orchestra-1), vendor/rtk est encore vide : peux-tu le remplir, ou me dire la commande du hook Codex ?";
        assert!(super::same_open_question(&ws.inbox, "p", again).is_some());
        assert!(super::same_open_question(&ws.inbox, "x", again).is_none());
        assert!(super::same_open_question(&ws.inbox, "p", "Quel format a la table commands de RTK ?").is_none());
        let m = &mut ws.inbox[0];
        m.triage = super::TRIAGE_RUNNING.into();
        assert!(m.being_sorted() && !m.waits_for_person());
        assert!(ws.questions_markdown("p").unwrap().contains("une autre IA la cherche"));
        // Still unanswered: the session waits for the responder as for the person.
        assert!(super::question_pending(&ws.inbox, "p", 0));
        let m = &mut ws.inbox[0];
        m.triage = super::TRIAGE_ANSWERED.into();
        m.answer = "rtk init --codex".into();
        assert!(!m.waits_for_person());
        assert!(ws.questions_markdown("p").unwrap().contains("IA qui a lu le projet"));
        assert!(super::same_open_question(&ws.inbox, "p", again).is_none());
    }

    /// « Nouvelle interface », no longer used, is still read and kept: an older version may
    /// open the file.
    #[test]
    fn the_former_choice_of_interface_is_read_and_kept() {
        use super::Settings;
        let old: Settings = serde_json::from_str(r#"{"dark": true}"#).unwrap();
        assert!(!old.new_ui);
        assert!(!Settings::default().new_ui);
        let on = Settings {
            new_ui: true,
            ..Settings::default()
        };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&on).unwrap()).unwrap();
        assert!(back.new_ui);
    }

    /// « Repli automatique » is off in a file written before it, and nothing is written for it
    /// while it is off. The former setting, on by default, is still read and kept.
    #[test]
    fn the_column_stays_unfolded_unless_told_to_fold() {
        use super::Settings;
        let old: Settings = serde_json::from_str(r#"{"dark": true}"#).unwrap();
        assert!(!old.nav_auto_fold);
        assert!(!serde_json::to_string(&old).unwrap().contains("nav_"));
        let on = Settings {
            nav_auto_fold: true,
            ..Settings::default()
        };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&on).unwrap()).unwrap();
        assert!(back.nav_auto_fold);
        let former: Settings = serde_json::from_str(r#"{"nav_keep_unfolded": true}"#).unwrap();
        assert!(!former.nav_auto_fold);
        assert!(serde_json::to_string(&former).unwrap().contains("nav_keep_unfolded"));
    }

    /// « Refaire ce tri chaque mois » is off in a file written before it, and nothing is written
    /// for it while it is off.
    #[test]
    fn the_monthly_sort_of_the_skills_is_off_until_asked_for() {
        use super::Settings;
        let mut s: Settings = serde_json::from_str(r#"{"dark": true}"#).unwrap();
        assert!(s.skill_sort_since.is_empty());
        assert!(!serde_json::to_string(&s).unwrap().contains("skill_sort"));
        s.skill_sort_since = "2026-12-23".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.skill_sort_since, "2026-12-23");
    }

    /// Skills are suggested unless the person said otherwise: in a file written before the
    /// setting, or holding a choice this version doesn't know.
    #[test]
    fn skills_are_suggested_by_default() {
        use super::{Settings, SkillSuggest};
        let read = |json: &str| serde_json::from_str::<Settings>(json).unwrap();
        let mut s = read(r#"{"dark": true}"#);
        assert_eq!(s.skill_suggest, SkillSuggest::Propose);
        assert!(!serde_json::to_string(&s).unwrap().contains("skill_suggest"));
        assert_eq!(
            read(r#"{"skill_suggest": "later"}"#).skill_suggest,
            SkillSuggest::Propose
        );
        for choice in [SkillSuggest::Choose, SkillSuggest::Auto] {
            s.skill_suggest = choice;
            let back = read(&serde_json::to_string(&s).unwrap());
            assert_eq!(back.skill_suggest, choice);
        }
    }

    /// Each use of an AI has its own choice, kept apart; automatic stays as before (the model
    /// when one is set, else the agents with the caller's first), and nothing is written
    /// while nothing is chosen.
    #[test]
    fn each_task_has_its_own_ai() {
        use super::{AiTask, Settings, TaskAi, TextModel};
        use crate::sessions::Tool;
        let mut s = Settings::default();
        for t in AiTask::ALL {
            assert_eq!(s.task_ai(t), TaskAi::Auto);
            assert_eq!(
                s.task_route(t, Some(Tool::Codex)),
                (Some(Tool::Codex), false)
            );
        }
        assert!(!serde_json::to_string(&s).unwrap().contains("fill_ai"));
        s.set_task_ai(AiTask::Chat, TaskAi::Agent(Tool::Copilot));
        s.set_task_ai(AiTask::Steps, TaskAi::Agent(Tool::Vibe));
        s.set_task_ai(AiTask::Fill, TaskAi::Model);
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.task_ai(AiTask::Chat), TaskAi::Agent(Tool::Copilot));
        assert_eq!(back.task_ai(AiTask::Steps), TaskAi::Agent(Tool::Vibe));
        assert_eq!(back.task_ai(AiTask::Fill), TaskAi::Model);
        // An agent chosen goes first, without the model; the model, with or without automatic.
        assert_eq!(
            s.task_route(AiTask::Chat, Some(Tool::Codex)),
            (Some(Tool::Copilot), false)
        );
        assert_eq!(
            s.task_route(AiTask::Fill, Some(Tool::Codex)),
            (Some(Tool::Codex), true)
        );
        s.set_task_ai(AiTask::Fill, TaskAi::Auto);
        s.text_model = TextModel {
            service: "ollama".into(),
            ..Default::default()
        };
        assert_eq!(s.task_route(AiTask::Fill, None), (None, true));
        // Splitting a text: as the steps, but the agent chosen for small tasks goes first and
        // the model then doesn't answer.
        s.set_task_ai(AiTask::Steps, TaskAi::Auto);
        assert_eq!(s.split_route(Some(Tool::Codex)), (Some(Tool::Codex), true));
        s.small_tasks_ai = Tool::Vibe.name().into();
        assert_eq!(s.split_route(Some(Tool::Codex)), (Some(Tool::Vibe), false));
        assert_eq!(TaskAi::from_key("demain"), TaskAi::Auto);
        for o in TaskAi::all() {
            assert_eq!(TaskAi::from_key(&o.key()), o);
        }
    }

    #[test]
    fn answers_reach_the_project_state() {
        let mut ws = super::Workspace::default();
        assert!(ws.questions_markdown("p1").is_none());
        ws.notify(
            "question",
            "p1",
            "Question sur X",
            "Garder l'ancienne API ?",
            None,
        );
        ws.notify("question", "p2", "Question sur Y", "Autre projet", None);
        ws.notify("info", "p1", "Info", "pas une question", None);
        let md = ws.questions_markdown("p1").unwrap();
        assert!(md.contains("Garder l'ancienne API ?") && md.contains("pas encore de réponse"));
        assert!(!md.contains("Autre projet") && !md.contains("pas une question"));
        ws.inbox[0].answer = "Oui, jusqu'à la v1.".into();
        let md = ws.questions_markdown("p1").unwrap();
        assert!(md.contains("Réponse de la personne : Oui, jusqu'à la v1."));
    }

    /// The responder's analysis reaches the AI apart from its question and labelled, so that
    /// an answer naming one of its options is understood.
    #[test]
    fn the_analysis_the_person_read_reaches_the_ai_labelled() {
        let mut ws = super::Workspace::default();
        ws.notify("question", "p", "Q", "Quel cache ?", None);
        ws.inbox[0].text = format!(
            "Quel cache ?\n\n{}\nPrends B.\n- A : mémoire\n- B : disque",
            super::ANALYSIS_MARK
        );
        ws.inbox[0].triage = super::TRIAGE_CHOICE.into();
        ws.inbox[0].answer = "B".into();
        let md = ws.questions_markdown("p").unwrap();
        assert!(
            md.contains("- Question : Quel cache ?\n  Analyse d'une autre IA"),
            "{md}"
        );
        assert!(md.contains("- B : disque") && md.contains("Réponse de la personne : B"));
        assert!(!md.contains(super::ANALYSIS_MARK));
        assert_eq!(
            ws.mark_answers_seen("p", 1),
            vec!["Quel cache ?".to_string()]
        );
    }

    /// An answer is marked received once, when an AI gets it; again after an edit; never
    /// an unanswered question nor another project's.
    #[test]
    fn answers_are_marked_received_once() {
        let mut ws = super::Workspace::default();
        ws.notify("question", "p1", "Q", "Garder l'API ?", None);
        ws.notify("question", "p1", "Q", "Sans réponse", None);
        ws.notify("question", "p2", "Q", "Autre projet", None);
        assert!(
            ws.mark_answers_seen("p1", 10).is_empty(),
            "nothing answered yet"
        );
        for i in [0, 2] {
            ws.inbox[i].answer = "oui".into();
            ws.inbox[i].answered_at = 5;
        }
        assert_eq!(ws.mark_answers_seen("p1", 10), ["Garder l'API ?"]);
        assert!(
            ws.inbox[0].answer_seen() && !ws.inbox[1].answer_seen() && !ws.inbox[2].answer_seen()
        );
        assert!(ws.mark_answers_seen("p1", 20).is_empty(), "only once");
        // Edited after: received again at the next state of play.
        ws.inbox[0].answer = "non".into();
        ws.inbox[0].answered_at = 30;
        assert!(!ws.inbox[0].answer_seen());
        assert_eq!(ws.mark_answers_seen("p1", 40).len(), 1);
        assert_eq!(ws.inbox[0].seen_at, 40);
    }
}

#[cfg(test)]
mod starter_tests {
    use super::*;

    /// Asked the time far more than a thousand times a millisecond, the clock goes at most
    /// `LEAD_MAX_MS` ahead of the real time (it used to add a millisecond per call, without
    /// end), and never backwards.
    #[test]
    fn the_clock_never_runs_far_ahead_of_the_real_time() {
        let base = 1_000_000;
        let mut cur = 0;
        for _ in 0..100_000 {
            let next = clock_step(cur, base);
            assert!(next >= cur);
            cur = next;
        }
        assert_eq!(cur, base + LEAD_MAX_MS);
        // Strictly increasing while within the lead.
        assert_eq!(clock_step(base, base), base + 1);
        // The real time moved on: the clock follows it.
        assert_eq!(clock_step(cur, base + 5_000), base + 5_000);
        assert!(wall_ms() + LEAD_MAX_MS + 100 >= now_ms());
    }

    /// The welcome page explains the app, keeps fixed ids (shared by two fresh installs that
    /// sync) and still ends on the link to its "Notes" sub-page.
    #[test]
    fn welcome_page_explains_the_app() {
        let ws = Workspace::starter();
        let w = ws.page("start-bienvenue").unwrap();
        let text: String = w
            .blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let parts: &[(&str, &str)] = &[
            ("Projets", "Projects"),
            ("Orchestration", "Orchestration"),
            ("Boîte de réception", "Inbox"),
            ("Pages", "Pages"),
            ("Étapes", "Steps"),
            ("Fusionner", "Merge"),
            ("MCP", "MCP"),
        ];
        for (fr, en) in parts {
            assert!(text.contains(fr) || text.contains(en), "{fr}");
        }
        assert!(
            w.blocks
                .iter()
                .filter(|b| b.kind == BlockKind::Numbered)
                .count()
                >= 5
        );
        let ids: std::collections::HashSet<_> = w.blocks.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids.len(), w.blocks.len());
        assert!(w.blocks.iter().all(|b| b.id.starts_with("start-")));
        let last = w.blocks.last().unwrap();
        assert_eq!(
            (last.kind, last.extra.as_str()),
            (BlockKind::PageLink, "start-notes")
        );
        assert_eq!(
            Workspace::starter()
                .page("start-bienvenue")
                .unwrap()
                .blocks
                .len(),
            w.blocks.len()
        );
    }

    #[test]
    fn removed_connectors_of_older_files_read_as_none() {
        for old in ["shared_folder", "command"] {
            let c: CollabSettings = serde_json::from_str(&format!(
                r#"{{"connector":"{old}","folder":"/x","command":"y","auto_sync":true,"author":"Ana"}}"#
            ))
            .unwrap();
            assert_eq!(c.connector, ConnectorKind::None);
            assert_eq!(c.author, "Ana");
        }
        let live: CollabSettings = serde_json::from_str(r#"{"connector":"live"}"#).unwrap();
        assert_eq!(live.connector, ConnectorKind::Live);
    }
}
