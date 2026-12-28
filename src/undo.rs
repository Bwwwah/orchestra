//! Undo and redo on a whole page: one history per page, in the order of the person's gestures
//! (text, title, icon, blocks added, removed, moved, changed, colours, tables).
//!
//! Only what the person changes on the page shown is recorded: `begin` looks at the page before
//! it is drawn, `end` once the frame's gestures are done. What an AI, another member or a file
//! wrote in between is seen by `begin` and never enters the history.
//!
//! A step holds what changed, before and after, not the whole page. Undoing it only takes back
//! that: a text changed elsewhere since keeps those changes, and a step whose own passage was
//! changed since is refused as a whole (`Outcome::Blocked`) rather than undoing someone's work.
//!
//! Left out: the live blocks (their content is Orchestra's, and it puts them on the page), the
//! content of the databases (their cells undo on their own) and whether a toggle list is open.
//! Kept in memory until the app closes; the versions of `history.rs` are something else.

use crate::highlight;
use crate::model::{Block, BlockKind, Database, Page};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::time::{Duration, Instant};

/// Typing goes on in the same step until a pause this long.
const PAUSE: Duration = Duration::from_millis(1000);
/// More letters than this at once is a paste, a step of its own.
const TYPED_AT_ONCE: usize = 4;
/// What the history of a page keeps at most: steps, and bytes of text (its last step stays).
const MAX_STEPS: usize = 300;
const MAX_BYTES: usize = 2 * 1024 * 1024;
/// How many pages keep a history; past it, the one left the longest ago goes.
const MAX_PAGES: usize = 50;

/// Where a change was made: where the caret goes, `at` in characters.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Title { at: usize },
    Block { id: String, at: usize },
    /// What a toggle list holds.
    Inside { id: String, at: usize },
    Cell { id: String, row: usize, column: usize, at: usize },
}

/// What undoing or redoing did.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// There was nothing left.
    Nothing,
    /// Changed since by someone else: left as it is, and out of the history.
    Blocked,
    Done(Place),
}

/// Someone else changed since what a step changed.
struct Changed;

/// A page as last seen, without its live blocks.
#[derive(Clone)]
struct Shot {
    title: String,
    icon: String,
    blocks: Vec<Block>,
}

fn counts(b: &&Block) -> bool {
    b.kind != BlockKind::Live
}

impl Shot {
    fn of(page: &Page) -> Shot {
        Shot {
            title: page.title.clone(),
            icon: page.icon.clone(),
            blocks: page.blocks.iter().filter(counts).cloned().collect(),
        }
    }

    /// Whether the page is still as seen, its databases included.
    fn is(&self, page: &Page) -> bool {
        let mut now = page.blocks.iter().filter(counts);
        self.title == page.title
            && self.icon == page.icon
            && self.blocks.iter().all(|a| {
                now.next().is_some_and(|b| same(a, b) && a.database == b.database)
            })
            && now.next().is_none()
    }

    fn ids(&self) -> Vec<String> {
        self.blocks.iter().map(|b| b.id.clone()).collect()
    }
}

/// Whether two copies of a block hold the same, as far as the history goes.
fn same(a: &Block, b: &Block) -> bool {
    let toggles = a.kind == BlockKind::Toggle && b.kind == BlockKind::Toggle;
    a.id == b.id
        && a.kind == b.kind
        && a.text == b.text
        && a.extra == b.extra
        && (toggles || a.checked == b.checked)
        && a.indent == b.indent
        && a.highlight == b.highlight
        && a.passages == b.passages
        && a.table == b.table
        && a.table_widths == b.table_widths
}

/// A block before and after a step; None: it wasn't there.
#[derive(Clone)]
struct Change {
    before: Option<Block>,
    after: Option<Block>,
}

impl Change {
    fn size(&self) -> usize {
        let of = |b: &Block| {
            let cells: usize = b.table.iter().flatten().map(String::len).sum();
            let data = b.database.as_ref().map_or(0, |d| {
                d.rows.iter().flat_map(|r| r.cells.values()).map(String::len).sum()
            });
            let document = b.crdt.as_ref().map_or(0, String::len);
            200 + b.text.len() + b.extra.len() + cells + data + document
        };
        self.before.iter().chain(&self.after).map(of).sum()
    }
}

/// One gesture: what it changed.
#[derive(Clone)]
struct Step {
    title: Option<(String, String)>,
    icon: Option<(String, String)>,
    blocks: Vec<Change>,
    /// The ids of the blocks before and after, when some were added, removed or moved.
    order: Option<(Vec<String>, Vec<String>)>,
}

/// What changed from `old` to `new`; None: nothing the history keeps.
fn diff(old: &Shot, new: &Shot) -> Option<Step> {
    let pair = |a: &String, b: &String| (a != b).then(|| (a.clone(), b.clone()));
    let before: HashMap<&str, &Block> = old.blocks.iter().map(|b| (b.id.as_str(), b)).collect();
    let after: HashSet<&str> = new.blocks.iter().map(|b| b.id.as_str()).collect();
    // A block that stays: neither its database nor its document is the step's.
    let light = |b: &Block| Block {
        database: None,
        crdt: None,
        ..b.clone()
    };
    let mut blocks = Vec::new();
    for b in &new.blocks {
        match before.get(b.id.as_str()) {
            Some(a) if same(a, b) => {}
            Some(a) => blocks.push(Change {
                before: Some(light(a)),
                after: Some(light(b)),
            }),
            None => blocks.push(Change {
                before: None,
                after: Some(b.clone()),
            }),
        }
    }
    let gone = old.blocks.iter().filter(|b| !after.contains(b.id.as_str()));
    blocks.extend(gone.map(|b| Change {
        before: Some(b.clone()),
        after: None,
    }));
    let (was, now) = (old.ids(), new.ids());
    let step = Step {
        title: pair(&old.title, &new.title),
        icon: pair(&old.icon, &new.icon),
        blocks,
        order: (was != now).then_some((was, now)),
    };
    let nothing = step.title.is_none()
        && step.icon.is_none()
        && step.blocks.is_empty()
        && step.order.is_none();
    (!nothing).then_some(step)
}

/// The one passage that differs from `a` to `b`: these characters of `a` became those of `b`.
fn splice(a: &[char], b: &[char]) -> (Range<usize>, Range<usize>) {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let ends = a[start..].iter().rev().zip(b[start..].iter().rev());
    let end = ends.take_while(|(x, y)| x == y).count();
    (start..a.len() - end, start..b.len() - end)
}

/// `now`, which was `from` when the step was made, with the step's own change taken back
/// (`from` to `to`), and where that is in the result. Someone else's change elsewhere in the
/// text stays; on the same passage, it is refused.
fn take_back(from: &str, to: &str, now: &str) -> Result<(String, Range<usize>), Changed> {
    let chars = |s: &str| s.chars().collect::<Vec<char>>();
    let (from, to, now) = (chars(from), chars(to), chars(now));
    let (cut, put) = splice(&from, &to);
    let (theirs, became) = splice(&from, &now);
    let start = if from == now || cut.end <= theirs.start {
        cut.start
    } else if theirs.end <= cut.start {
        cut.start - theirs.len() + became.len()
    } else {
        return Err(Changed);
    };
    let mut out = now;
    let len = put.len();
    out.splice(start..start + cut.len(), to[put].iter().copied());
    Ok((out.into_iter().collect(), start..start + len))
}

/// Puts `to` in `now`, where the step had put `from`.
fn swap<T: PartialEq + Clone>(from: &T, to: &T, now: &mut T) -> Result<bool, Changed> {
    if from == to || now == to {
        return Ok(false);
    }
    if now != from {
        return Err(Changed);
    }
    *now = to.clone();
    Ok(true)
}

/// Brings the block `b` from what a step made of it (`from`) back to what it was (`to`).
/// Returns where its text changed: the passage, in characters.
fn revert(b: &mut Block, from: &Block, to: &Block) -> Result<Option<(Place, usize)>, Changed> {
    let mut place = None;
    let id = b.id.clone();
    let holds = from.kind == BlockKind::Toggle && to.kind == BlockKind::Toggle;
    if !holds {
        swap(&from.checked, &to.checked, &mut b.checked)?;
    }
    if holds && from.extra != to.extra {
        let (text, at) = take_back(&from.extra, &to.extra, &b.extra)?;
        b.extra = text;
        place = Some((Place::Inside { id: id.clone(), at: at.end }, at.start));
    } else {
        swap(&from.extra, &to.extra, &mut b.extra)?;
    }
    swap(&from.kind, &to.kind, &mut b.kind)?;
    swap(&from.indent, &to.indent, &mut b.indent)?;
    swap(&from.highlight, &to.highlight, &mut b.highlight)?;
    swap(&from.table_widths, &to.table_widths, &mut b.table_widths)?;
    let shape = |b: &Block| b.table.iter().map(Vec::len).collect::<Vec<_>>();
    if shape(from) == shape(to) && shape(from) == shape(b) {
        for (row, cells) in b.table.iter_mut().enumerate() {
            for (column, cell) in cells.iter_mut().enumerate() {
                let (was, back) = (&from.table[row][column], &to.table[row][column]);
                if was != back {
                    let (text, at) = take_back(was, back, cell)?;
                    *cell = text;
                    let id = id.clone();
                    place = Some((Place::Cell { id, row, column, at: at.end }, at.start));
                }
            }
        }
    } else {
        swap(&from.table, &to.table, &mut b.table)?;
    }
    let untouched = b.text == from.text && b.passages == from.passages;
    if from.text != to.text {
        let (text, at) = take_back(&from.text, &to.text, &b.text)?;
        b.passages = if untouched {
            to.passages.clone()
        } else {
            highlight::follow(&b.text, &b.passages, &text, None)
        };
        b.text = text;
        place = Some((Place::Block { id, at: at.end }, at.start));
        crate::crdt::recolour(b);
    } else if from.passages != to.passages {
        if !untouched {
            return Err(Changed);
        }
        b.passages = to.passages.clone();
        crate::crdt::recolour(b);
    }
    Ok(place)
}

/// Whether nobody wrote in the block `now` since a step added it as `added`.
fn untouched(now: &Block, added: &Block) -> bool {
    let filled = |d: &Database| {
        let mut cells = d.rows.iter().flat_map(|r| r.cells.values());
        cells.any(|c| !c.is_empty())
    };
    same(now, added)
        && (now.database == added.database || !now.database.as_ref().is_some_and(filled))
}

fn end_of(b: &Block) -> Place {
    Place::Block {
        id: b.id.clone(),
        at: b.text.chars().count(),
    }
}

/// Where the block `id` goes back among `blocks`: after the nearest that came before it in
/// `was`, else before the nearest that came after it.
fn place_of(id: &str, was: &[String], blocks: &[Block]) -> usize {
    let at = |id: &String| blocks.iter().position(|b| b.id == *id);
    let i = was.iter().position(|x| x == id).unwrap_or(was.len());
    let before = was[..i].iter().rev().find_map(at).map(|k| k + 1);
    let after = || was.iter().skip(i + 1).find_map(at);
    before.or_else(after).unwrap_or(blocks.len())
}

/// Moves the blocks a step moved from the order `was` to `now` back to their places, the
/// others staying at theirs. Returns the one that moved the furthest.
fn move_back(blocks: &mut [Block], was: &[String], now: &[String]) -> Result<Option<usize>, Changed> {
    let there: HashSet<String> = blocks.iter().map(|b| b.id.clone()).collect();
    let both = |a: &[String], b: &[String]| -> Vec<String> {
        let b: HashSet<&String> = b.iter().collect();
        a.iter().filter(|id| b.contains(id) && there.contains(*id)).cloned().collect()
    };
    let (was, now) = (both(was, now), both(now, was));
    if was == now {
        return Ok(None);
    }
    let known: HashSet<&String> = was.iter().collect();
    let slots: Vec<usize> = (0..blocks.len()).filter(|i| known.contains(&blocks[*i].id)).collect();
    if slots.iter().map(|i| &blocks[*i].id).ne(now.iter()) {
        return Err(Changed);
    }
    let mut taken: HashMap<String, Block> =
        slots.iter().map(|i| (blocks[*i].id.clone(), blocks[*i].clone())).collect();
    let mut furthest = (0, None);
    for (k, (slot, id)) in slots.iter().zip(&was).enumerate() {
        if let Some(b) = taken.remove(id) {
            blocks[*slot] = b;
        }
        let far = now.iter().position(|x| x == id).unwrap_or(k).abs_diff(k);
        if far > furthest.0 {
            furthest = (far, Some(*slot));
        }
    }
    Ok(furthest.1)
}

impl Step {
    fn size(&self) -> usize {
        let pairs = self.title.iter().chain(&self.icon);
        let order = self.order.as_ref().map_or(0, |(a, b)| (a.len() + b.len()) * 60);
        pairs.map(|(a, b)| a.len() + b.len()).sum::<usize>()
            + self.blocks.iter().map(Change::size).sum::<usize>()
            + order
    }

    /// Takes the step back on `page`, whole or not at all. Returns where it was.
    fn take_back(&self, page: &mut Page) -> Result<Place, Changed> {
        let (mut title, mut icon) = (page.title.clone(), page.icon.clone());
        let mut blocks = page.blocks.clone();
        // By how well it says where the change was: a text, a block back, one moved, one
        // changed, the one above a block removed.
        let (mut text, mut back, mut other, mut above) = (None, None, None, None);
        if let Some((from, to)) = &self.icon {
            swap(to, from, &mut icon)?;
            other = Some(Place::Title { at: title.chars().count() });
        }
        if let Some((from, to)) = &self.title {
            let (was, at) = take_back(to, from, &title)?;
            title = was;
            text = Some((Place::Title { at: at.end }, at.start));
        }
        let (mut removed, mut came_back) = (false, false);
        for c in &self.blocks {
            let Some(after) = &c.after else { continue };
            let i = blocks.iter().position(|b| b.id == after.id).ok_or(Changed)?;
            match &c.before {
                Some(before) => {
                    let at = revert(&mut blocks[i], after, before)?;
                    other = other.or_else(|| Some(end_of(&blocks[i])));
                    text = text.or(at);
                }
                None if untouched(&blocks[i], after) => {
                    blocks.remove(i);
                    removed = true;
                    let near = blocks[..i].iter().rev().find(counts);
                    above = above.or_else(|| near.or(blocks.get(i)).map(end_of));
                }
                None => return Err(Changed),
            }
        }
        if let Some((was, now)) = &self.order {
            let gone = self.blocks.iter().filter(|c| c.after.is_none());
            let mut gone: Vec<&Block> = gone.filter_map(|c| c.before.as_ref()).collect();
            gone.sort_by_key(|b| was.iter().position(|id| *id == b.id));
            for b in gone {
                if blocks.iter().all(|x| x.id != b.id) {
                    blocks.insert(place_of(&b.id, was, &blocks), b.clone());
                    back = Some(end_of(b));
                    came_back = true;
                }
            }
            if let Some(i) = move_back(&mut blocks, was, now)? {
                back = back.or_else(|| Some(end_of(&blocks[i])));
            }
        }
        // A line cut in two is one again: the caret goes back where it was cut. Cut again: at
        // the start of the second half.
        let text = text.map(|(place, start)| match (place, &back) {
            (Place::Block { id, .. }, _) if removed => Place::Block { id, at: start },
            (Place::Block { .. }, Some(Place::Block { id, .. })) if came_back => {
                Place::Block { id: id.clone(), at: 0 }
            }
            (place, _) => place,
        });
        (page.title, page.icon, page.blocks) = (title, icon, blocks);
        let place = text.or(back).or(other).or(above);
        Ok(place.unwrap_or(Place::Title { at: page.title.chars().count() }))
    }
}

/// What is being typed in or dragged, for what follows to join it.
#[derive(Clone, PartialEq)]
enum Field {
    Title,
    Text(String),
    Inside(String),
    Cell(String, usize, usize),
    /// The widths of a table's columns.
    Widths(String),
}

/// A step made of a few letters typed, or erased, in one place.
#[derive(Clone)]
struct Typing {
    field: Field,
    erased: bool,
    /// How many characters it took the place of.
    over: usize,
    /// Where the letters typed are now; where those erased were.
    at: Range<usize>,
    first: char,
    last: char,
}

impl Typing {
    fn of(step: &Step) -> Option<Typing> {
        if step.icon.is_some() || step.order.is_some() {
            return None;
        }
        let (field, from, to) = match (&step.title, step.blocks.as_slice()) {
            (Some((from, to)), []) => (Field::Title, from, to),
            (None, [Change { before: Some(a), after: Some(b) }]) => {
                let id = b.id.clone();
                let but = |change: &dyn Fn(&mut Block)| {
                    let mut a = a.clone();
                    change(&mut a);
                    same(&a, b)
                };
                if but(&|a| a.table_widths = b.table_widths.clone()) {
                    let field = Field::Widths(id);
                    return Some(Typing { field, erased: false, over: 0, at: 0..0, first: ' ', last: ' ' });
                }
                if but(&|a| (a.text, a.passages) = (b.text.clone(), b.passages.clone())) {
                    (Field::Text(id), &a.text, &b.text)
                } else if b.kind == BlockKind::Toggle && but(&|a| a.extra = b.extra.clone()) {
                    (Field::Inside(id), &a.extra, &b.extra)
                } else if but(&|a| a.table = b.table.clone()) {
                    let shape = |b: &Block| b.table.iter().map(Vec::len).collect::<Vec<_>>();
                    if shape(a) != shape(b) {
                        return None;
                    }
                    let cells = a.table.iter().zip(&b.table).enumerate().flat_map(|(r, (x, y))| {
                        x.iter().zip(y).enumerate().map(move |(c, (x, y))| (r, c, x, y))
                    });
                    let mut changed = cells.filter(|(_, _, x, y)| x != y);
                    let (row, column, from, to) = changed.next()?;
                    if changed.next().is_some() {
                        return None;
                    }
                    (Field::Cell(id, row, column), from, to)
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        let (from, to): (Vec<char>, Vec<char>) = (from.chars().collect(), to.chars().collect());
        let (cut, put) = splice(&from, &to);
        let erased = put.is_empty();
        let (letters, at) = if erased { (&from[cut.clone()], cut.clone()) } else { (&to[put.clone()], put) };
        if letters.len() > TYPED_AT_ONCE || letters.contains(&'\n') {
            return None;
        }
        Some(Typing {
            field,
            erased,
            over: if erased { 0 } else { cut.len() },
            at,
            first: *letters.first()?,
            last: *letters.last()?,
        })
    }

    /// This typing with `next`, when it goes on with the same word.
    fn with(&self, next: &Typing) -> Option<Typing> {
        if self.field != next.field || self.erased != next.erased {
            return None;
        }
        if matches!(self.field, Field::Widths(_)) {
            return Some(next.clone());
        }
        let word = |before: char, after: char| !before.is_whitespace() || after.is_whitespace();
        if self.erased {
            let backwards = next.at.end == self.at.start && word(self.first, next.last);
            let forwards = next.at.start == self.at.start && word(self.last, next.first);
            let at = next.at.start..next.at.start;
            return (backwards || forwards).then(|| Typing { at, ..next.clone() });
        }
        // An accent composed, a letter picked from a list: it takes the place of the last ones.
        let instead = next.over > 0
            && next.at.start >= self.at.start
            && next.at.start + next.over == self.at.end;
        let after = next.over == 0 && next.at.start == self.at.end && word(self.last, next.first);
        (instead || after).then(|| Typing {
            over: self.over,
            at: self.at.start..next.at.end,
            first: self.first,
            ..next.clone()
        })
    }
}

struct Entry {
    step: Step,
    typing: Option<Typing>,
    at: Instant,
}

/// The history of a page.
struct History {
    done: Vec<Entry>,
    undone: Vec<Step>,
    /// What is typed next may join the last step.
    open: bool,
    used: Instant,
}

impl History {
    fn new(now: Instant) -> History {
        History {
            done: vec![],
            undone: vec![],
            open: false,
            used: now,
        }
    }

    fn record(&mut self, step: Step, now: Instant) {
        self.undone.clear();
        self.used = now;
        let typing = Typing::of(&step);
        if self.open
            && let Some(last) = self.done.last_mut()
            && now.duration_since(last.at) < PAUSE
            && let Some(joined) = last.typing.as_ref().zip(typing.as_ref()).and_then(|(a, b)| a.with(b))
        {
            match (&mut last.step.title, step.title) {
                (Some(title), Some((_, to))) => title.1 = to,
                _ => {
                    let after = step.blocks.into_iter().next().and_then(|c| c.after);
                    if let Some(c) = last.step.blocks.first_mut() {
                        c.after = after;
                    }
                }
            }
            (last.typing, last.at) = (Some(joined), now);
            return;
        }
        self.open = true;
        self.done.push(Entry { step, typing, at: now });
        let mut size = 0;
        let kept = self.done.iter().rev().take(MAX_STEPS).take_while(|e| {
            size += e.step.size();
            size <= MAX_BYTES
        });
        let kept = kept.count().max(1);
        self.done.drain(..self.done.len() - kept);
    }

    /// Undoes the last step (`back`), or redoes the last one undone.
    fn go(&mut self, page: &mut Page, back: bool, now: Instant) -> Outcome {
        (self.open, self.used) = (false, now);
        loop {
            let step = if back { self.done.pop().map(|e| e.step) } else { self.undone.pop() };
            let Some(step) = step else {
                return Outcome::Nothing;
            };
            let was = Shot::of(page);
            let Ok(place) = step.take_back(page) else {
                return Outcome::Blocked;
            };
            // What it really changed is what goes the other way. Nothing: already so.
            if let Some(step) = diff(&was, &Shot::of(page)) {
                if back {
                    self.undone.push(step);
                } else {
                    self.done.push(Entry { step, typing: None, at: now });
                }
                return Outcome::Done(place);
            }
        }
    }
}

/// The histories of the pages opened since the app started.
#[derive(Default)]
pub struct Histories {
    pages: HashMap<String, History>,
    /// The page as last seen, by its id.
    seen: Option<(String, Shot)>,
    /// `begin` was called this frame.
    drawing: bool,
}

impl Histories {
    /// Before the page is drawn: whatever changed since the last frame isn't the person's.
    pub fn begin(&mut self, page: &Page) {
        self.drawing = true;
        let known = self.seen.as_ref();
        if !known.is_some_and(|(id, shot)| *id == page.id && shot.is(page)) {
            self.seen = Some((page.id.clone(), Shot::of(page)));
        }
    }

    /// The page given to `begin` this frame, which `end` is to be called with.
    pub fn drawn(&self) -> Option<&str> {
        self.shown().filter(|_| self.drawing)
    }

    /// The page whose history the keys act on: the last one drawn.
    pub fn shown(&self) -> Option<&str> {
        self.seen.as_ref().map(|(id, _)| id.as_str())
    }

    /// Once the gestures of the frame are done on the page given to `begin`. None: no page was
    /// drawn, or it is gone.
    pub fn end(&mut self, page: Option<&Page>, now: Instant) {
        self.drawing = false;
        let Some((id, shot)) = self.seen.as_mut() else {
            return;
        };
        let Some(page) = page.filter(|p| p.id == *id) else {
            self.seen = None;
            return;
        };
        if shot.is(page) {
            return;
        }
        let new = Shot::of(page);
        if let Some(step) = diff(shot, &new) {
            let history = self.pages.entry(id.clone()).or_insert_with(|| History::new(now));
            history.record(step, now);
        }
        *shot = new;
        if self.pages.len() > MAX_PAGES {
            let oldest = self.pages.iter().min_by_key(|(_, h)| h.used).map(|(id, _)| id.clone());
            oldest.and_then(|id| self.pages.remove(&id));
        }
    }

    /// Undoes (`back`) or redoes the last gesture on `page`.
    pub fn go(&mut self, page: &mut Page, back: bool, now: Instant) -> Outcome {
        let Some(history) = self.pages.get_mut(&page.id) else {
            return Outcome::Nothing;
        };
        let out = history.go(page, back, now);
        self.seen = Some((page.id.clone(), Shot::of(page)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::Passage;
    use crate::model::{HighlightColor, LiveKind};

    /// A page and its history; the time passes by hand.
    struct Desk {
        page: Page,
        all: Histories,
        now: Instant,
    }

    impl Desk {
        fn new(lines: &[&str]) -> Desk {
            let mut page = Page::new("Titre", None);
            page.blocks = lines.iter().map(|l| Block::new(BlockKind::Paragraph, *l)).collect();
            Desk { page, all: Histories::default(), now: Instant::now() }
        }

        /// A gesture of the person, `ms` after the last one.
        fn after(&mut self, ms: u64, gesture: impl FnOnce(&mut Page)) {
            self.now += Duration::from_millis(ms);
            self.all.begin(&self.page);
            gesture(&mut self.page);
            self.all.end(Some(&self.page), self.now);
        }

        fn does(&mut self, gesture: impl FnOnce(&mut Page)) {
            self.after(5000, gesture);
        }

        /// Letter by letter at the end of the first block, 50 ms apart.
        fn types(&mut self, text: &str) {
            for c in text.chars() {
                self.after(50, |p| p.blocks[0].text.push(c));
            }
        }

        fn undo(&mut self) -> Outcome {
            self.all.go(&mut self.page, true, self.now)
        }

        fn redo(&mut self) -> Outcome {
            self.all.go(&mut self.page, false, self.now)
        }

        fn texts(&self) -> Vec<&str> {
            self.page.blocks.iter().map(|b| b.text.as_str()).collect()
        }

        fn at(&self, block: usize, at: usize) -> Outcome {
            Outcome::Done(Place::Block { id: self.page.blocks[block].id.clone(), at })
        }
    }

    fn whole(page: &Page) -> String {
        crate::history::Content::of(page).key()
    }

    /// Every gesture, undone then redone in their order: each time the page is exactly what it
    /// was.
    #[test]
    fn each_gesture_is_undone_then_redone() {
        type Gesture = fn(&mut Page);
        let gestures: [Gesture; 17] = [
            |p| p.title = "Été 🎉".into(),
            |p| p.icon = "🌿".into(),
            |p| p.blocks[0].text = "Un collage,\nsur deux lignes 👩‍👩‍👧".into(),
            |p| p.blocks.insert(1, Block::new(BlockKind::Todo, "Ajouté")),
            |p| p.blocks[1].checked = true,
            |p| p.blocks[1].kind = BlockKind::Heading2,
            |p| p.blocks[2].indent = 1,
            |p| p.blocks[0].colour(Some(3..10), Some(HighlightColor::Green)),
            |p| p.blocks[0].colour(None, Some(HighlightColor::Pink)),
            |p| {
                let after = p.blocks[0].split_off(5, BlockKind::Paragraph);
                p.blocks.insert(1, after);
            },
            |p| {
                let b = p.blocks.remove(0);
                p.blocks.insert(3, b);
            },
            |p| drop(p.blocks.remove(1)),
            |p| {
                p.blocks[1] = Block { id: p.blocks[1].id.clone(), ..Block::new_table() };
            },
            |p| p.blocks[1].table[1][0] = "cellule".into(),
            |p| p.blocks[1].table.push(vec!["a".into(), "b".into()]),
            |p| p.blocks[1].table_widths = vec![120.0, 0.0],
            |p| p.blocks.truncate(1),
        ];
        let mut d = Desk::new(&["Alpha", "Bêta", "Gamma", "Delta"]);
        let mut seen = vec![whole(&d.page)];
        for g in gestures {
            d.does(g);
            seen.push(whole(&d.page));
        }
        for i in (0..gestures.len()).rev() {
            assert!(matches!(d.undo(), Outcome::Done(_)), "gesture {i}");
            assert_eq!(whole(&d.page), seen[i], "gesture {i} undone");
        }
        assert_eq!(d.undo(), Outcome::Nothing);
        for (i, wanted) in seen.iter().enumerate().skip(1) {
            assert!(matches!(d.redo(), Outcome::Done(_)), "gesture {i}");
            assert_eq!(whole(&d.page), *wanted, "gesture {i} redone");
        }
        assert_eq!(d.redo(), Outcome::Nothing);
    }

    #[test]
    fn typing_is_undone_word_by_word_or_pause() {
        let mut d = Desk::new(&[""]);
        d.types("été à Rome 🎉🎉");
        assert_eq!(d.undo(), d.at(0, 11));
        assert_eq!(d.texts(), ["été à Rome "]);
        d.undo();
        assert_eq!(d.texts(), ["été à "]);
        d.redo();
        assert_eq!(d.texts(), ["été à Rome "]);
        // A pause, then the same word goes on.
        d.after(3000, |p| p.blocks[0].text.push('x'));
        d.types("yz");
        d.undo();
        assert_eq!(d.texts(), ["été à Rome "]);
        // Something new: what was undone is no longer there to redo.
        d.types("!");
        assert_eq!(d.redo(), Outcome::Nothing);
        // Erased, then typed: two steps.
        for _ in 0..2 {
            d.after(50, |p| {
                p.blocks[0].text.pop();
            });
        }
        d.types("s");
        assert_eq!(d.texts(), ["été à Romes"]);
        d.undo();
        d.undo();
        assert_eq!(d.texts(), ["été à Rome !"]);
    }

    /// « ^ » then « ê »: undone as one letter.
    #[test]
    fn an_accent_being_composed_is_one_letter() {
        let mut d = Desk::new(&[""]);
        d.types("f^");
        d.after(50, |p| p.blocks[0].text = "fê".into());
        d.types("te");
        d.undo();
        assert_eq!(d.texts(), [""]);
    }

    #[test]
    fn the_caret_goes_where_the_change_was() {
        let mut d = Desk::new(&["Alpha", "Beta", "Gamma"]);
        let c = d.page.blocks[2].id.clone();
        // A line cut in two is one again.
        d.does(|p| {
            let after = p.blocks[0].split_off(2, BlockKind::Paragraph);
            p.blocks.insert(1, after);
        });
        assert_eq!(d.undo(), d.at(0, 2));
        let redone = d.redo();
        assert_eq!(redone, d.at(1, 0));
        d.undo();
        d.does(|p| drop(p.blocks.remove(1)));
        assert_eq!(d.undo(), d.at(1, 4));
        d.does(|p| p.blocks.swap(0, 2));
        assert!(matches!(d.undo(), Outcome::Done(Place::Block { id, .. }) if id == c || id == d.page.blocks[0].id));
        d.does(|p| p.title = "Titre plus long".into());
        assert_eq!(d.undo(), Outcome::Done(Place::Title { at: 5 }));
        d.does(|p| p.blocks[1] = Block { id: p.blocks[1].id.clone(), ..Block::new_table() });
        d.does(|p| p.blocks[1].table[1][0] = "ici".into());
        let id = d.page.blocks[1].id.clone();
        assert_eq!(d.undo(), Outcome::Done(Place::Cell { id, row: 1, column: 0, at: 0 }));
    }

    /// What an AI wrote between two gestures stays, wherever it is.
    #[test]
    fn what_an_ai_wrote_is_never_undone() {
        let mut d = Desk::new(&["Alpha", "Beta"]);
        d.types(" moi");
        d.does(|p| drop(p.blocks.remove(1)));
        // Not between `begin` and `end`: another block, and the end of the same text.
        d.page.blocks.push(Block::new(BlockKind::Paragraph, "De l'IA"));
        d.page.blocks[0].text.insert_str(0, "IA : ");
        d.does(|p| p.blocks[1].checked = true);
        d.undo();
        d.undo();
        assert_eq!(d.texts(), ["IA : Alpha moi", "Beta", "De l'IA"]);
        assert_eq!(d.undo(), d.at(0, 11));
        assert_eq!(d.texts(), ["IA : Alpha ", "Beta", "De l'IA"]);
        d.undo();
        assert_eq!(d.texts(), ["IA : Alpha", "Beta", "De l'IA"]);
        assert_eq!(d.undo(), Outcome::Nothing);
        d.redo();
        d.redo();
        assert_eq!(d.texts(), ["IA : Alpha moi", "Beta", "De l'IA"]);
    }

    /// The very passage, a block added or a move, changed since by an AI: left as they are, and
    /// the gestures before can still be undone.
    #[test]
    fn a_passage_changed_since_is_left_alone() {
        let mut d = Desk::new(&["Alpha", "Beta"]);
        d.does(|p| p.blocks[1].text = "Beta deux".into());
        d.does(|p| p.blocks[0].text = "Alpha moi".into());
        d.page.blocks[0].text = "Tout autre".into();
        assert_eq!(d.undo(), Outcome::Blocked);
        assert_eq!(d.texts(), ["Tout autre", "Beta deux"]);
        d.undo();
        assert_eq!(d.texts(), ["Tout autre", "Beta"]);
        // Cut in two, then the AI writes in the second half: nothing is doubled.
        d.does(|p| {
            let after = p.blocks[1].split_off(2, BlockKind::Paragraph);
            p.blocks.push(after);
        });
        d.page.blocks[2].text.push_str(" (IA)");
        assert_eq!(d.undo(), Outcome::Blocked);
        assert_eq!(d.texts(), ["Tout autre", "Be", "ta (IA)"]);
        d.does(|p| p.blocks.swap(0, 1));
        d.page.blocks.rotate_left(1);
        assert_eq!(d.undo(), Outcome::Blocked);
        // Removed by the AI: not brought back by undoing what was typed in it.
        d.does(|p| p.blocks[0].text.push('!'));
        d.page.blocks.remove(0);
        assert_eq!(d.undo(), Outcome::Blocked);
        assert_eq!(d.page.blocks.len(), 2);
    }

    /// Orchestra puts the live blocks on the page by itself, and a database undoes its own.
    #[test]
    fn live_blocks_and_databases_are_left_alone() {
        let mut d = Desk::new(&["Alpha", "Beta"]);
        d.does(|p| p.blocks.insert(0, Block::new_live(LiveKind::Steps)));
        assert_eq!(d.undo(), Outcome::Nothing);
        d.does(|p| drop(p.blocks.remove(1)));
        d.undo();
        assert_eq!(d.texts(), ["", "Alpha", "Beta"]);
        d.does(|p| {
            p.blocks[2].kind = BlockKind::Database;
            p.blocks[2].database = Some(Database::new_default());
        });
        let row = |d: &mut Database| {
            let cells = [(d.columns[0].id.clone(), "Une ligne".to_string())].into();
            d.rows.push(crate::model::Row { id: "r".into(), cells, page: None });
        };
        d.does(|p| row(p.blocks[2].database.as_mut().unwrap()));
        // Deleted once filled: it comes back with its rows.
        let filled = d.page.blocks[2].database.clone();
        d.does(|p| drop(p.blocks.remove(2)));
        d.undo();
        assert!(filled.is_some());
        assert_eq!(d.page.blocks[2].database, filled);
        // Added, then filled: undoing doesn't take the rows away.
        d.does(|p| {
            let mut b = Block::new(BlockKind::Database, "");
            b.database = Some(Database::new_default());
            p.blocks.push(b);
        });
        d.does(|p| row(p.blocks[3].database.as_mut().unwrap()));
        assert_eq!(d.undo(), Outcome::Blocked);
        assert_eq!(d.page.blocks.len(), 4);
    }

    /// A toggle list opened isn't a gesture; what it holds is.
    #[test]
    fn a_toggle_list_is_undone_inside() {
        let mut d = Desk::new(&["Plus"]);
        d.page.blocks[0].kind = BlockKind::Toggle;
        d.does(|p| p.blocks[0].checked = true);
        d.does(|p| p.blocks[0].extra = "Dedans".into());
        d.does(|p| p.blocks[0].checked = false);
        let id = d.page.blocks[0].id.clone();
        assert_eq!(d.undo(), Outcome::Done(Place::Inside { id, at: 0 }));
        assert_eq!(d.page.blocks[0].extra, "");
        assert_eq!(d.undo(), Outcome::Nothing);
    }

    /// The colours follow the words brought back, an AI having written before them or not.
    #[test]
    fn colours_come_back_with_their_words() {
        let green = |start, end| Passage { start, end, color: HighlightColor::Green };
        let mut d = Desk::new(&["un deux trois"]);
        d.does(|p| p.blocks[0].colour(Some(3..7), Some(HighlightColor::Green)));
        d.does(|p| p.blocks[0].set_text(String::new()));
        d.undo();
        assert_eq!((d.texts(), &d.page.blocks[0].passages), (vec!["un deux trois"], &vec![green(3, 7)]));
        d.does(|p| p.blocks[0].set_text("un deux trois quatre".into()));
        d.page.blocks[0].set_text("Oh un deux trois quatre".into());
        d.undo();
        assert_eq!((d.texts(), &d.page.blocks[0].passages), (vec!["Oh un deux trois"], &vec![green(6, 10)]));
        // Its colours changed since: not undone.
        d.page.blocks[0].passages = vec![green(0, 2)];
        assert_eq!(d.undo(), Outcome::Blocked);
    }

    /// Each page has its own history, still there on coming back.
    #[test]
    fn the_history_of_a_page_waits_for_its_return() {
        let mut d = Desk::new(&["Alpha"]);
        d.does(|p| p.blocks[0].text.push('!'));
        let other = Desk::new(&["Autre"]).page;
        let first = std::mem::replace(&mut d.page, other);
        d.does(|p| p.blocks[0].text.push('?'));
        let other = std::mem::replace(&mut d.page, first);
        d.all.begin(&d.page);
        d.all.end(Some(&d.page), d.now);
        assert_eq!(d.all.shown(), Some(d.page.id.as_str()));
        d.undo();
        assert_eq!(d.texts(), ["Alpha"]);
        assert_eq!(other.blocks[0].text, "Autre?");
        // No page drawn: nothing for the keys to act on.
        d.all.end(None, d.now);
        assert_eq!(d.all.shown(), None);
    }

    #[test]
    fn the_history_has_a_limit() {
        let mut d = Desk::new(&[""]);
        for i in 0..MAX_STEPS + 20 {
            d.does(|p| p.blocks[0].text = i.to_string());
        }
        assert_eq!(d.all.pages[&d.page.id].done.len(), MAX_STEPS);
        for i in 0..5 {
            d.does(|p| p.blocks[0].text = i.to_string().repeat(MAX_BYTES / 3));
        }
        assert!(d.all.pages[&d.page.id].done.len() < 3);
        // One step larger than the limit is still undone.
        d.does(|p| p.blocks[0].text = "x".repeat(MAX_BYTES * 2));
        assert!(matches!(d.undo(), Outcome::Done(_)));
        for _ in 0..MAX_PAGES + 5 {
            d.page = Desk::new(&["a"]).page;
            d.does(|p| p.title.push('!'));
        }
        assert_eq!(d.all.pages.len(), MAX_PAGES);
        assert!(d.all.pages.contains_key(&d.page.id));
    }
}
