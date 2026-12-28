//! Numbered lists and those with signs (ECMA-376 part 1, 17.9).
//!
//! A file has the looks of lists, and lists with these looks. Lists with the same looks are counted through together, so that they
//! are one list in the model, unless one has levels of its own.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, What};
use docmeleon_text::{
    Alignment, Counter, Inline, InlineKind, Item, LabelEnd, LabelPart, Level, List, ListId, NumberKind,
};
use docmeleon_word::Lost;
use docmeleon_word::read::paras::Paras;

use super::properties::{Names, read_paras};
use crate::names::{Event, Node, Of, Xml, is_on, val_of};

/// Lists have nine levels.
const LEVELS: usize = 9;
/// What is kept of what a level puts around its number, in characters.
const LONGEST: usize = 500;

/// A level as the file has it.
#[derive(Debug)]
pub(super) struct LevelOf {
    level: Level,
    /// What it says of its paragraphs.
    pub(super) paras: Paras,
    /// After an item of which level its numbers begin again, counted from 1; 0 for none, and after each around it if not said.
    restart: Option<usize>,
    /// The paragraph style whose paragraphs are on it.
    style: Option<String>,
}

#[derive(Debug, Default)]
struct Looks {
    levels: [Option<Rc<LevelOf>>; LEVELS],
    /// It is what a style of lists looks like, or it looks like that style.
    is_style: Option<String>,
    as_style: Option<String>,
}

#[derive(Debug, Default)]
struct Numbered {
    looks: String,
    starts: [Option<u32>; LEVELS],
    levels: [Option<Rc<LevelOf>>; LEVELS],
}

impl Numbered {
    /// Lists that are one in the model have the same key.
    fn key(&self, id: &str) -> (bool, String) {
        if self.levels.iter().any(Option::is_some) {
            (true, id.to_owned())
        } else {
            (false, self.looks.clone())
        }
    }
}

/// The lists of a file.
#[derive(Debug, Default)]
pub(super) struct Lists {
    looks: HashMap<String, Looks>,
    lists: HashMap<String, Numbered>,
    /// Those that are in the document.
    made: HashMap<(bool, String), ListId>,
}

/// How far the lists have come in a text.
#[derive(Debug, Default)]
pub(super) struct Counts {
    counts: HashMap<String, [Option<u32>; LEVELS]>,
    /// The lists that have had an item of a level, which is when a start of their own holds.
    begun: HashSet<(String, usize)>,
    /// The same as a program counts that has the document.
    counter: Counter,
}

impl Lists {
    pub(super) fn read(
        text: &str,
        names: &mut Names,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Lists, Error> {
        let mut lists = Lists::default();
        let mut xml = Xml::new(text);
        budget.work(text.len())?;
        while let Some(event) = xml.next() {
            let Event::Start(e) = event else { continue };
            if e.is(Of::Word, "abstractNum") {
                let node = xml.node(e);
                let Some(id) = node.get("abstractNumId") else { continue };
                budget.memory(size_of::<Looks>() + LEVELS * size_of::<LevelOf>())?;
                let mut looks = Looks {
                    is_style: val_of(&node, "styleLink").map(str::to_owned),
                    as_style: val_of(&node, "numStyleLink").map(str::to_owned),
                    ..Looks::default()
                };
                for node in node.children.iter().filter(|n| n.is(Of::Word, "lvl")) {
                    if let Some(at) = place_of(node) {
                        looks.levels[at] = Some(Rc::new(level(node, names, lost)));
                    }
                }
                lists.looks.insert(id.trim().to_owned(), looks);
            } else if e.is(Of::Word, "num") {
                let node = xml.node(e);
                let Some(id) = node.get("numId") else { continue };
                budget.memory(size_of::<Numbered>())?;
                let looks = val_of(&node, "abstractNumId").unwrap_or("0").trim().to_owned();
                let mut list = Numbered { looks, ..Numbered::default() };
                for over in node.children.iter().filter(|n| n.is(Of::Word, "lvlOverride")) {
                    let Some(at) = place_of(over) else { continue };
                    list.starts[at] = val_of(over, "startOverride").and_then(number);
                    if let Some(own) = over.child("lvl") {
                        budget.memory(size_of::<LevelOf>())?;
                        list.levels[at] = Some(Rc::new(level(own, names, lost)));
                    }
                }
                lists.lists.insert(id.trim().to_owned(), list);
            }
        }
        lists.follow_styles();
        Ok(lists)
    }

    /// Gives the lists that look like a style of lists the looks that this has.
    fn follow_styles(&mut self) {
        let of_style: HashMap<&String, &String> =
            self.looks.iter().filter_map(|(id, looks)| Some((looks.is_style.as_ref()?, id))).collect();
        for list in self.lists.values_mut() {
            let style = self.looks.get(&list.looks).and_then(|looks| looks.as_style.as_ref());
            if let Some(id) = style.and_then(|style| of_style.get(style)) {
                list.looks.clone_from(id);
            }
        }
    }

    /// A level of a list as the file has it.
    pub(super) fn level(&self, list: &str, at: usize) -> Option<&Rc<LevelOf>> {
        let list = self.lists.get(list)?;
        let own = list.levels.get(at)?.as_ref();
        own.or_else(|| self.looks.get(&list.looks)?.levels.get(at)?.as_ref())
    }

    /// The level of a list that belongs to a paragraph style.
    pub(super) fn level_of_style(&self, list: &str, style: &str) -> Option<usize> {
        (0..LEVELS)
            .find(|&at| self.level(list, at).is_some_and(|level| level.style.as_deref() == Some(style)))
    }

    /// The list in the document, which gets it if it has not got it yet.
    pub(super) fn list(
        &mut self,
        id: &str,
        lists: &mut Vec<List>,
        budget: &mut Budget,
    ) -> Result<Option<ListId>, Error> {
        let Some(numbered) = self.lists.get(id) else { return Ok(None) };
        let key = numbered.key(id);
        if let Some(made) = self.made.get(&key) {
            return Ok(Some(*made));
        }
        budget.memory(size_of::<List>() + LEVELS * size_of::<Level>())?;
        let known: Vec<Option<&Rc<LevelOf>>> = (0..LEVELS).map(|at| self.level(id, at)).collect();
        let count = known.iter().rposition(Option::is_some).map_or(0, |at| at + 1);
        let of = |level: &Option<&Rc<LevelOf>>| level.map_or_else(Level::default, |of| of.level.clone());
        let new = ListId(lists.len() as u32);
        lists.push(List { levels: known[..count].iter().map(of).collect(), own: Vec::new() });
        self.made.insert(key, new);
        Ok(Some(new))
    }

    /// Counts an item. Which one it is, and what Word shows before it but for how that looks.
    pub(super) fn count(
        &mut self,
        counts: &mut Counts,
        id: &str,
        at: usize,
        lists: &mut Vec<List>,
        language: Option<&str>,
        budget: &mut Budget,
    ) -> Result<Option<(Item, String)>, Error> {
        if self.level(id, at).is_none() {
            return Ok(None);
        }
        let Some(list) = self.list(id, lists, budget)? else { return Ok(None) };
        let (Some(of), Some(numbered)) = (self.level(id, at), self.lists.get(id)) else { return Ok(None) };
        budget.work(LEVELS * LEVELS)?;
        let is_first = !counts.begun.contains(&(id.to_owned(), at));
        if is_first {
            counts.begun.insert((id.to_owned(), at));
        }
        let restarts = |k: usize| {
            k > at && self.level(id, k).is_none_or(|level| level.restart.is_none_or(|after| at < after))
        };
        let so_far = counts.counts.entry(numbered.looks.clone()).or_default();
        let n = match (numbered.starts[at].filter(|_| is_first), so_far[at]) {
            (Some(start), _) => start,
            (None, None) => of.level.start,
            (None, Some(n)) => n.saturating_add(1),
        };
        so_far[at] = Some(n);
        for k in (0..LEVELS).filter(|&k| restarts(k)) {
            so_far[k] = None;
        }
        let mut text = String::new();
        for part in &of.level.label {
            match part {
                LabelPart::Text(part) => text.push_str(part),
                LabelPart::Number(k) => {
                    let k = usize::from(*k);
                    let around = self.level(id, k).map(|of| (of.level.kind, of.level.start));
                    let (kind, start) = around.unwrap_or((NumberKind::Decimal, 1));
                    let is_plain = of.level.has_plain_numbers && kind != NumberKind::None;
                    let kind = if is_plain { NumberKind::Decimal } else { kind };
                    text.push_str(&kind.show(so_far[k].unwrap_or(start), language));
                }
            }
        }
        budget.memory(text.len())?;
        let known = &lists[list.0 as usize];
        let start = Some(n).filter(|&n| n != counts.counter.next(known, list, at as u8));
        let item = Item { list, level: at as u8, start };
        counts.counter.count(known, item);
        Ok(Some((item, text)))
    }
}

impl LevelOf {
    /// What stands before an item with this text in its number, as [`Counter::show`] has it.
    pub(super) fn show(&self, mut text: String, mark: &docmeleon_text::CharProps) -> Vec<Inline> {
        if self.level.after == LabelEnd::Space {
            text.push(' ');
        }
        let props = self.level.label_props(mark);
        let mut inlines = Vec::new();
        if !text.is_empty() {
            inlines.push(Inline { props: props.clone(), ..Inline::text(text) });
        }
        if self.level.after == LabelEnd::Tab {
            inlines.push(Inline { props, ..Inline::new(InlineKind::Tab) });
        }
        inlines
    }
}

fn number(text: &str) -> Option<u32> {
    text.trim().parse::<i64>().ok().map(|n| n.clamp(0, i64::from(u32::MAX)) as u32)
}

fn place_of(node: &Node) -> Option<usize> {
    node.get("ilvl")?.trim().parse().ok().filter(|&at| at < LEVELS)
}

/// The kind of numbers with this name in a file; none if there is no such one in the model.
pub(super) fn number_kind(name: &str) -> Option<NumberKind> {
    Some(match name {
        "decimal" => NumberKind::Decimal,
        "decimalZero" => NumberKind::TwoDigits,
        "lowerLetter" => NumberKind::LowerLetter,
        "upperLetter" => NumberKind::UpperLetter,
        "lowerRoman" => NumberKind::LowerRoman,
        "upperRoman" => NumberKind::UpperRoman,
        "ordinal" => NumberKind::Ordinal,
        "cardinalText" => NumberKind::Words,
        "ordinalText" => NumberKind::OrdinalWords,
        "chicago" => NumberKind::Signs,
        "decimalEnclosedCircle" => NumberKind::Circled,
        "numberInDash" => NumberKind::Dashes,
        "none" => NumberKind::None,
        _ => return None,
    })
}

fn level(node: &Node, names: &mut Names, lost: &mut Lost) -> LevelOf {
    let format = val_of(node, "numFmt");
    // Word 2010 brought "001, 002, 003, ...", which stands beside one for older programs.
    let zeros = node
        .child_in(Of::Compatibility, "AlternateContent")
        .and_then(|both| both.child("Choice")?.child_in(Of::Word, "numFmt")?.get("format"))
        .map(|format| format.bytes().take_while(|b| *b == b'0').count());
    let is_bullet = format == Some("bullet");
    let kind = match (format, zeros) {
        (None, Some(1)) => Some(NumberKind::TwoDigits),
        (Some("bullet"), _) => Some(NumberKind::default()),
        (None, None) => Some(NumberKind::default()),
        (Some(format), _) => number_kind(format),
        (None, Some(_)) => None,
    };
    if kind.is_none() || node.child("lvlPicBulletId").is_some() {
        lost.push((What::List, How::Approximated));
    }
    let chars = node.child("rPr").map(|node| names.chars(node, lost).props).unwrap_or_default();
    let has_signs = chars.font.as_ref().is_some_and(|font| names.has_signs(font));
    let text: String = val_of(node, "lvlText").unwrap_or_default().chars().take(LONGEST).collect();
    let label = if is_bullet {
        let text: String = text.chars().map(|c| if has_signs { super::sign(c) } else { c }).collect();
        if text.is_empty() { Vec::new() } else { vec![LabelPart::Text(text)] }
    } else {
        label(&text, place_of(node).unwrap_or(0))
    };
    let level = Level {
        start: val_of(node, "start").and_then(number).unwrap_or(0),
        kind: kind.unwrap_or_default(),
        label,
        has_plain_numbers: node.child("isLgl").is_some_and(|n| is_on(n)),
        after: match val_of(node, "suff") {
            Some("space") => LabelEnd::Space,
            Some("nothing") => LabelEnd::Nothing,
            _ => LabelEnd::Tab,
        },
        alignment: match val_of(node, "lvlJc") {
            Some("center") => Alignment::Center,
            Some("right" | "end") => Alignment::Right,
            _ => Alignment::Left,
        },
        chars,
        ..Level::default()
    };
    let paras = node.child("pPr").map(|node| read_paras(node, lost)).unwrap_or_default();
    let level = Level { paras: paras.beyond(&Paras::default(), &paras), ..level };
    LevelOf {
        level,
        paras,
        restart: val_of(node, "lvlRestart").and_then(|n| n.trim().parse().ok()),
        style: val_of(node, "pStyle").map(str::to_owned),
    }
}

/// What stands before an item of the level at this place: "%1.%2)" has the numbers of the first two.
fn label(text: &str, at: usize) -> Vec<LabelPart> {
    let mut parts = Vec::new();
    let mut own = String::new();
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        let k = letters.peek().filter(|_| c == '%').and_then(|c| c.to_digit(10));
        let Some(k) = k.filter(|k| (1..=LEVELS as u32).contains(k)) else {
            own.push(c);
            continue;
        };
        letters.next();
        // One of a level within it shows nothing.
        if k as usize <= at + 1 {
            if !own.is_empty() {
                parts.push(LabelPart::Text(std::mem::take(&mut own)));
            }
            parts.push(LabelPart::Number(k as u8 - 1));
        }
    }
    if !own.is_empty() {
        parts.push(LabelPart::Text(own));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        use LabelPart::{Number, Text};
        let text = |text: &str| Text(text.to_owned());
        assert_eq!(label("%1.%2)", 1), [Number(0), text("."), Number(1), text(")")]);
        assert_eq!(label("Part %1 %", 0), [text("Part "), Number(0), text(" %")]);
        assert_eq!(label("%1%3", 1), [Number(0)]);
        assert_eq!(label("", 0), []);
    }
}
