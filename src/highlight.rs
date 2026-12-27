//! The coloured passages of a block's text (« Surligner »).
//!
//! A block keeps its passages beside its text (`Block::passages`), in characters. The text is
//! changed in many places that know nothing of colours: `follow` moves the passages along with
//! an edit, found by comparing the text before and after. `Block::highlight`, older, colours
//! the whole text, whatever is typed in it later; a passage shows over it.
//!
//! In a team space, the passages also live in the block's document (crdt.rs), as marks on its
//! text: a word coloured here and a sentence typed there meanwhile are both kept.

use crate::model::{Block, HighlightColor};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// The characters `start..end` of a block's text, coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passage {
    pub start: usize,
    pub end: usize,
    pub color: HighlightColor,
}

/// The passages of a text `len` characters long: in order, within the text, none over another
/// (the first one stays), those that touch with the same colour joined.
pub fn tidy(mut passages: Vec<Passage>, len: usize) -> Vec<Passage> {
    passages.sort_by_key(|p| (p.start, p.end));
    let mut out: Vec<Passage> = Vec::with_capacity(passages.len());
    for mut p in passages {
        p.start = p.start.max(out.last().map_or(0, |l| l.end));
        p.end = p.end.min(len);
        if p.start >= p.end {
            continue;
        }
        match out.last_mut() {
            Some(l) if l.end == p.start && l.color == p.color => l.end = p.end,
            _ => out.push(p),
        }
    }
    out
}

/// What shows on a text `len` characters long: its passages, and `whole` everywhere else.
pub fn shown(passages: &[Passage], whole: Option<HighlightColor>, len: usize) -> Vec<Passage> {
    let own = tidy(passages.to_vec(), len);
    let Some(color) = whole else { return own };
    let mut out = Vec::with_capacity(own.len() * 2 + 1);
    let mut at = 0;
    for p in own {
        out.push(Passage { start: at, end: p.start, color });
        at = p.end;
        out.push(p);
    }
    out.push(Passage { start: at, end: len, color });
    tidy(out, len)
}

/// The passages of `old` once it has become `new`. Text typed inside a passage takes its
/// colour; at its edges, it doesn't. `caret`: where the caret is after the edit, to tell which
/// of two same letters was typed.
pub fn follow(old: &str, passages: &[Passage], new: &str, caret: Option<usize>) -> Vec<Passage> {
    let old: Vec<char> = old.chars().collect();
    let new: Vec<char> = new.chars().collect();
    let shortest = old.len().min(new.len());
    let same = |after: usize| {
        let tail = old.iter().rev().zip(new.iter().rev()).take(after);
        let tail = tail.take_while(|(a, b)| a == b).count();
        let head = old.iter().zip(&new).take(shortest - tail);
        (head.take_while(|(a, b)| a == b).count(), tail)
    };
    let (mut head, mut tail) = same(shortest);
    if let Some(caret) = caret {
        let (h, t) = same(shortest.min(new.len().saturating_sub(caret)));
        // Only as good an explanation: after an undo, the caret may be anywhere.
        if h + t == head + tail {
            (head, tail) = (h, t);
        }
    }
    // `old[head..gone]` was replaced by `new[head..came]`.
    let (gone, came) = (old.len() - tail, new.len() - tail);
    let moved = tidy(passages.to_vec(), old.len()).into_iter().map(|p| {
        // The replaced text was the passage's: what replaces it is too.
        let within = gone > head && p.start <= head && p.end >= gone;
        let start = match p.start {
            s if s < head || within => s,
            s if s >= gone => s - gone + came,
            _ => came,
        };
        let end = match p.end {
            e if e > gone || within => e - gone + came,
            e => e.min(head),
        };
        Passage { start, end, ..p }
    });
    tidy(moved.collect(), new.len())
}

/// `range` widened to whole visible characters: an accent or a part of an emoji is several.
fn whole_letters(text: &str, range: Range<usize>) -> Range<usize> {
    let (mut start, mut end, mut at) = (0, 0, 0);
    for letter in text.graphemes(true) {
        if at <= range.start {
            start = at;
        }
        if at >= range.end {
            break;
        }
        at += letter.chars().count();
        end = at;
    }
    start..end
}

impl Block {
    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// The colours its text shows.
    pub fn colours(&self) -> Vec<Passage> {
        if self.highlight.is_none() && self.passages.is_empty() {
            return vec![];
        }
        shown(&self.passages, self.highlight, self.len())
    }

    /// Colours the characters `range` (none: the whole text, and what is typed in it later),
    /// or takes their colour off.
    pub fn colour(&mut self, range: Option<Range<usize>>, color: Option<HighlightColor>) {
        match range {
            None => {
                self.highlight = color;
                self.passages.clear();
            }
            Some(r) => {
                let r = whole_letters(&self.text, r);
                let mut all = vec![];
                for p in self.colours() {
                    all.push(Passage { end: p.end.min(r.start), ..p });
                    all.push(Passage { start: p.start.max(r.end), ..p });
                }
                all.extend(color.map(|color| Passage { start: r.start, end: r.end, color }));
                all.retain(|p| p.start < p.end);
                self.highlight = None;
                self.passages = tidy(all, self.len());
            }
        }
        crate::crdt::recolour(self);
    }

    /// The colour of the characters `range` (none: the whole text); None when they have none,
    /// or not all the same.
    pub fn colour_of(&self, range: Option<&Range<usize>>) -> Option<HighlightColor> {
        let all = 0..self.len();
        let r = range.unwrap_or(&all);
        if r.is_empty() {
            return self.highlight;
        }
        self.colours()
            .iter()
            .find(|p| p.start <= r.start && p.end >= r.end)
            .map(|p| p.color)
    }

    /// Whether some of the characters `range` (none: the whole text) are coloured.
    pub fn is_coloured(&self, range: Option<&Range<usize>>) -> bool {
        match range {
            None => self.highlight.is_some() || !self.colours().is_empty(),
            Some(r) => self.colours().iter().any(|p| p.start < r.end && p.end > r.start),
        }
    }

    /// Puts another text in the block, its passages following.
    pub fn set_text(&mut self, text: String) {
        if !self.passages.is_empty() {
            self.passages = follow(&self.text, &self.passages, &text, None);
        }
        self.text = text;
    }

    /// Takes the text from character `at` off the block, into a new block of `kind`.
    pub fn split_off(&mut self, at: usize, kind: crate::model::BlockKind) -> Block {
        let colours = self.passages.clone();
        let byte = self.text.char_indices().nth(at).map_or(self.text.len(), |(b, _)| b);
        let mut after = Block::new(kind, self.text.split_off(byte));
        self.passages = tidy(colours.clone(), self.len());
        let cut = |p: Passage| Passage {
            start: p.start.saturating_sub(at),
            end: p.end.saturating_sub(at),
            ..p
        };
        after.passages = tidy(colours.into_iter().map(cut).collect(), after.len());
        // An empty line after a coloured one starts without colour.
        after.highlight = self.highlight.filter(|_| !after.text.is_empty());
        after
    }

    /// The block without its colours, for a Markdown meant to be read as plain text.
    pub fn without_colour(&self) -> Block {
        Block {
            highlight: None,
            passages: vec![],
            ..self.clone()
        }
    }

    /// Its text in Markdown: each coloured passage between `<mark class="yellow">` and
    /// `</mark>` (Markdown has no colours of its own), line by line. Code is left as it is.
    pub fn marked_text(&self) -> String {
        let colours = self.colours();
        if colours.is_empty() || self.kind == crate::model::BlockKind::Code {
            return self.text.clone();
        }
        let mut out = String::with_capacity(self.text.len() + colours.len() * 32);
        let mut colours = colours.into_iter().peekable();
        let mut open = false;
        for (i, c) in self.text.chars().enumerate() {
            if open && (c == '\n' || colours.peek().is_some_and(|p| p.end <= i)) {
                out.push_str(CLOSE);
                open = false;
            }
            while colours.peek().is_some_and(|p| p.end <= i) {
                colours.next();
            }
            if let Some(p) = colours.peek().filter(|p| !open && c != '\n' && p.start <= i) {
                out.push_str(&tag(p.color));
                open = true;
            }
            out.push(c);
        }
        if open {
            out.push_str(CLOSE);
        }
        out
    }

    /// Turns the stand-ins of `<mark>` tags in its text (`hide_tags`) into passages.
    pub fn take_tags(&mut self) {
        if !self.text.contains(is_stand_in) {
            return;
        }
        let mut text = String::with_capacity(self.text.len());
        let mut passages: Vec<Passage> = vec![];
        let (mut at, mut open) = (0, None);
        for c in self.text.chars() {
            if !is_stand_in(c) {
                text.push(c);
                at += 1;
                continue;
            }
            if let Some((start, color)) = open.take() {
                passages.push(Passage { start, end: at, color });
            }
            open = (c as usize - CLOSED as usize)
                .checked_sub(1)
                .and_then(|i| HighlightColor::ALL.get(i))
                .map(|color| (at, *color));
        }
        // A tag never closed colours nothing.
        self.passages = tidy(passages, at);
        self.text = text;
    }
}

const CLOSE: &str = "</mark>";

/// The name a colour is written under in workspace.json.
pub fn name(color: HighlightColor) -> &'static str {
    match color {
        HighlightColor::Yellow => "yellow",
        HighlightColor::Green => "green",
        HighlightColor::Blue => "blue",
        HighlightColor::Pink => "pink",
        HighlightColor::Purple => "purple",
    }
}

pub fn named(name: &str) -> Option<HighlightColor> {
    HighlightColor::ALL.into_iter().find(|c| self::name(*c) == name)
}

fn tag(color: HighlightColor) -> String {
    format!("<mark class=\"{}\">", name(color))
}

/// What stands for `</mark>` while Markdown is read; the opening tags' stand-ins follow it, in
/// the order of `HighlightColor::ALL`. Private characters, that no font nor text uses.
const CLOSED: char = '\u{10F2E0}';

fn is_stand_in(c: char) -> bool {
    (CLOSED..='\u{10F2E5}').contains(&c)
}

/// Markdown with its `<mark>` tags replaced by stand-ins, out of its code blocks: reading
/// Markdown drops the HTML tags (richtext.rs). `Block::take_tags` then makes the passages.
pub fn hide_tags(md: &str) -> String {
    let md = md.replace(is_stand_in, "");
    if !md.contains("<mark") {
        return md;
    }
    let mut out = String::with_capacity(md.len());
    let mut in_code = false;
    for line in md.split_inclusive('\n') {
        let start = line.trim_start();
        if start.starts_with("```") || start.starts_with("~~~") {
            in_code = !in_code;
        }
        if in_code || !line.contains("mark") {
            out.push_str(line);
            continue;
        }
        let mut line = line.replace(CLOSE, &CLOSED.to_string());
        for (c, color) in ('\u{10F2E1}'..).zip(HighlightColor::ALL) {
            line = line.replace(&tag(color), &c.to_string());
        }
        // Without a colour of ours: yellow, as browsers show it.
        out.push_str(&line.replace("<mark>", "\u{10F2E1}"));
    }
    out
}

/// `text` without the stand-ins, where no passage can be kept (a title, a table's cell).
pub fn drop_tags(text: &mut String) {
    if text.contains(is_stand_in) {
        text.retain(|c| !is_stand_in(c));
    }
}

#[cfg(test)]
mod tests {
    use super::HighlightColor::{Green, Yellow};
    use super::*;
    use crate::model::BlockKind;

    fn p(start: usize, end: usize, color: HighlightColor) -> Passage {
        Passage { start, end, color }
    }

    fn block(text: &str) -> Block {
        Block::new(BlockKind::Paragraph, text)
    }

    /// `text` where the coloured passages are between brackets.
    fn seen(b: &Block) -> String {
        let mut out = String::new();
        let colours = b.colours();
        for (i, c) in b.text.chars().enumerate() {
            if colours.iter().any(|p| p.start == i) {
                out.push('[');
            }
            out.push(c);
            if colours.iter().any(|p| p.end == i + 1) {
                out.push(']');
            }
        }
        out
    }

    #[test]
    fn a_selection_is_coloured_alone_and_its_colour_taken_off() {
        let mut b = block("un deux trois");
        b.colour(Some(3..7), Some(Yellow));
        assert_eq!(seen(&b), "un [deux] trois");
        assert_eq!(b.colour_of(Some(&(3..7))), Some(Yellow));
        assert_eq!(b.colour_of(Some(&(2..7))), None);
        assert!(b.is_coloured(Some(&(0..4))) && !b.is_coloured(Some(&(0..3))));
        // Another colour over a part of it, then none in the middle.
        b.colour(Some(5..10), Some(Green));
        assert_eq!(b.passages, [p(3, 5, Yellow), p(5, 10, Green)]);
        b.colour(Some(4..6), None);
        assert_eq!(b.passages, [p(3, 4, Yellow), p(6, 10, Green)]);
        // Without a selection: the whole text, or nothing.
        b.colour(None, Some(Green));
        assert_eq!((seen(&b).as_str(), b.passages.len()), ("[un deux trois]", 0));
        assert_eq!(b.colour_of(None), Some(Green));
        b.colour(None, None);
        assert!(!b.is_coloured(None));
    }

    /// A block coloured by an older version: its whole text, until a part loses its colour.
    #[test]
    fn a_whole_coloured_block_keeps_its_colour_around_a_selection() {
        let mut b = block("un deux trois");
        b.highlight = Some(Yellow);
        assert_eq!(seen(&b), "[un deux trois]");
        b.colour(Some(3..7), None);
        assert_eq!(seen(&b), "[un ]deux[ trois]");
        assert_eq!(b.highlight, None);
    }

    #[test]
    fn passages_follow_the_text() {
        let was = [p(3, 7, Yellow)];
        for (new, caret, want) in [
            // Before, inside, at each edge, after.
            ("ah, un deux trois", None, "ah, un [deux] trois"),
            ("un deXux trois", None, "un [deXux] trois"),
            ("un Xdeux trois", None, "un X[deux] trois"),
            ("un deuxX trois", None, "un [deux]X trois"),
            ("un deux trois.", None, "un [deux] trois."),
            // Letters taken out of it, or all of it, or around it.
            ("un dx trois", None, "un [dx] trois"),
            ("un  trois", None, "un  trois"),
            ("un trois", None, "un trois"),
            // Written over: the new word takes its place, and its colour.
            ("un DIX trois", None, "un [DIX] trois"),
            ("un deuil", None, "un [deu]il"),
            ("", None, ""),
            // The same letter as its neighbour: the caret tells which one is new.
            ("un ddeux trois", Some(4), "un d[deux] trois"),
            ("un ddeux trois", Some(5), "un [ddeux] trois"),
        ] {
            let mut b = block(new);
            b.passages = follow("un deux trois", &was, new, caret);
            assert_eq!(seen(&b), want);
        }
    }

    #[test]
    fn accents_and_emojis_are_coloured_whole() {
        // « é » in two characters, a family in seven.
        let mut b = block("e\u{301}té 👨‍👩‍👧‍👦 fin");
        b.colour(Some(1..2), Some(Yellow));
        assert_eq!(b.passages, [p(0, 2, Yellow)]);
        b.colour(Some(7..8), Some(Green));
        assert_eq!(b.passages[1], p(5, 12, Green));
        assert_eq!(b.marked_text().matches("👨‍👩‍👧‍👦").count(), 1);
        b.set_text(format!("🎉{}", b.text));
        assert_eq!(b.passages, [p(1, 3, Yellow), p(6, 13, Green)]);
    }

    #[test]
    fn passages_out_of_the_text_or_over_each_other_are_put_right() {
        let mut b = block("abc");
        b.passages = vec![p(2, 90, Green), p(0, 3, Yellow), p(5, 9, Green), p(1, 1, Green)];
        assert_eq!(b.colours(), [p(0, 3, Yellow)]);
    }

    #[test]
    fn a_split_text_shares_its_passages() {
        let mut b = block("un deux trois");
        b.passages = vec![p(3, 7, Yellow), p(8, 13, Green)];
        let after = b.split_off(5, BlockKind::Bullet);
        assert_eq!((seen(&b), seen(&after)), ("un [de]".into(), "[ux] [trois]".into()));
        b.colour(None, Some(Green));
        assert_eq!(b.split_off(2, BlockKind::Paragraph).highlight, Some(Green));
        assert_eq!(b.split_off(2, BlockKind::Paragraph).highlight, None);
    }

    #[test]
    fn passages_are_kept_in_the_file_and_an_unknown_colour_only_loses_itself() {
        let mut b = block("un deux");
        b.colour(Some(0..2), Some(Yellow));
        let json = serde_json::to_string(&b).unwrap();
        let back: Block = serde_json::from_str(&json).unwrap();
        assert_eq!(back.passages, b.passages);
        let old: Block = serde_json::from_str(r#"{"id":"a","kind":"paragraph"}"#).unwrap();
        assert!(old.passages.is_empty());
        assert!(!serde_json::to_string(&old).unwrap().contains("passages"));
        let newer = json.replace("[{", r#"[{"start":3,"end":7,"color":"teal"},{"#);
        let back: Block = serde_json::from_str(&newer).unwrap();
        assert_eq!(back.passages, b.passages);
        for color in HighlightColor::ALL {
            assert_eq!(serde_json::to_value(color).unwrap(), name(color));
            assert_eq!(named(name(color)), Some(color));
        }
    }

    #[test]
    fn colours_go_through_markdown_and_back() {
        let mut quote = Block::new(BlockKind::Quote, "un\ndeux");
        quote.colour(None, Some(Green));
        let mut line = block("un **deux** trois");
        line.colour(Some(3..11), Some(Yellow));
        line.colour(Some(12..17), Some(Green));
        let mut item = Block::new(BlockKind::Todo, "été 🎉");
        item.colour(Some(4..5), Some(HighlightColor::Pink));
        let mut code = Block::new(BlockKind::Code, "let a = \"<mark>\";");
        code.colour(None, Some(Yellow));
        let blocks = [quote, line, item, code];
        let md = crate::store::blocks_to_markdown(&blocks, &|_| None);
        assert!(md.contains("> <mark class=\"green\">un</mark>\n> <mark class=\"green\">deux</mark>"));
        assert!(md.contains(
            "un <mark class=\"yellow\">**deux**</mark> <mark class=\"green\">trois</mark>"
        ));
        let back = crate::store::page_from_markdown(&format!("# T\n\n{md}"), "T").blocks;
        let look = |b: &Block| (b.text.clone(), seen(b));
        assert_eq!(look(&back[0]), ("un\ndeux".into(), "[un]\n[deux]".into()));
        assert_eq!(look(&back[1]), look(&blocks[1]));
        assert_eq!(back[1].passages, blocks[1].passages);
        assert_eq!(look(&back[2]), look(&blocks[2]));
        assert_eq!(back[3].text, blocks[3].text);
    }

    #[test]
    fn tags_that_colour_nothing_leave_no_trace() {
        let md = "# <mark>Titre</mark>\n\nun <mark>deux\n\ntrois</mark> quatre\n\n\
                  | <mark>a</mark> | b |\n| --- | --- |\n| c | d |";
        let page = crate::store::page_from_markdown(md, "x");
        assert_eq!(page.title, "Titre");
        assert_eq!(page.blocks[0].text, "un deux");
        assert_eq!(page.blocks[1].text, "trois quatre");
        assert!(page.blocks.iter().all(|b| !b.is_coloured(None)));
        assert_eq!(page.blocks[2].table[0], ["a", "b"]);
    }
}
