//! Paragraphs with a number or a sign before them. The files say of a paragraph that it has one, and not which: that is counted.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use docmeleon_core::{Error, How, What};
use docmeleon_text::{Counter, Inline, Item, Label, LabelEnd, LabelPart, Level, List, ListId};

use super::looks::Info;
use super::text;
use crate::bytes::{Reader, long, word};
use crate::kit::Kit;
use crate::numbers::Shape;

/// How many levels numbers have.
const LEVELS: usize = 7;
/// The look of a number is that of the paragraph.
const SAME: u32 = u32::MAX;

/// What stands before a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Before {
    /// A number, in the way that has this number, counted from 1.
    Number(u16),
    /// A sign.
    Bullet(u16),
}

/// How the numbers of a level look.
#[derive(Clone, Debug, Default)]
struct Way {
    shape: Shape,
    /// Text, with the levels whose numbers stand in it.
    parts: Vec<Shown>,
    start: u32,
    has_own_look: bool,
}

#[derive(Clone, Debug)]
enum Shown {
    Text(String),
    Number(usize),
    /// The numbers of all levels down to this one.
    Path,
}

/// The lists of a document, and where they are.
#[derive(Default)]
pub(super) struct Lists {
    ways: HashMap<u16, Vec<Way>>,
    /// The numbers so far; 0 for a level that has had none since the one above it.
    counts: HashMap<u16, [u32; LEVELS]>,
    ids: HashMap<Before, ListId>,
    /// What a program counts that reads the document.
    counter: Counter,
}

impl Lists {
    /// The label of a paragraph; none if there is nothing before it.
    pub(super) fn label(
        &mut self,
        before: Before,
        level: usize,
        info: &Info<'_>,
        kit: &mut Kit,
    ) -> Result<Option<Label>, Error> {
        let level = level.min(LEVELS - 1);
        kit.budget.work(64)?;
        kit.budget.memory(4 * size_of::<Inline>())?;
        match before {
            Before::Bullet(number) => {
                let place = usize::from(number).checked_sub(1);
                let Some(&data) = place.and_then(|at| info.bullets.get(at)) else { return Ok(None) };
                let sign = char::from_u32(word(data, 12).into()).filter(|sign| !sign.is_control());
                let sign = sign.map_or_else(String::new, String::from);
                if long(data, 14) != 0 || sign.is_empty() {
                    // The sign is a picture.
                    kit.lose(What::List, How::Dropped);
                }
                if sign.is_empty() {
                    return Ok(None);
                }
                kit.lose_unless(long(data, 8) == SAME, What::List, How::Approximated);
                let list = *self.ids.entry(before).or_insert_with(|| {
                    let label = vec![LabelPart::Text(sign.clone())];
                    let way = Level { label, after: LabelEnd::Space, ..Level::default() };
                    add(kit, vec![way; LEVELS])
                });
                let item = Item { list, level: level as u8, start: None };
                self.counter.count(&kit.document.lists[list.0 as usize], item);
                Ok(Some(Label { inlines: vec![Inline::text(sign + " ")], item: Some(item) }))
            }
            Before::Number(number) => {
                let ways = match self.ways.entry(number) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(free) => {
                        let place = usize::from(number).checked_sub(1);
                        let Some(&data) = place.and_then(|at| info.numbers.get(at)) else { return Ok(None) };
                        kit.budget.memory(8 * data.len() + 1000)?;
                        free.insert(ways(data))
                    }
                };
                let Some(way) = ways.get(level).filter(|way| !way.parts.is_empty()) else { return Ok(None) };
                let counts = self.counts.entry(number).or_default();
                counts[level] = if counts[level] == 0 { way.start } else { counts[level].saturating_add(1) };
                counts[level + 1..].fill(0);
                let of = |at: usize| if counts[at] == 0 { ways[at].start } else { counts[at] };
                let mut shown = String::new();
                for part in &way.parts {
                    match part {
                        Shown::Text(text) => shown += text,
                        Shown::Number(at) => shown += &ways[*at].shape.show(of(*at)),
                        Shown::Path => {
                            let numbers = (0..=level).map(|at| ways[at].shape.show(of(at)));
                            shown += &numbers.collect::<Vec<_>>().join(".");
                        }
                    }
                }
                kit.lose_unless(!way.has_own_look, What::List, How::Approximated);
                let now = counts[level];
                let inlines = vec![Inline::text(shown + " ")];
                // A document has no numbers in Korean letters: then the label is only what it shows.
                if known(ways, level).is_none() {
                    kit.lose(What::List, How::Approximated);
                    return Ok(Some(Label { inlines, item: None }));
                }
                let list = *self.ids.entry(before).or_insert_with(|| {
                    let level = |at: usize| Level {
                        start: ways[at].start,
                        kind: ways[at].shape.kind().unwrap_or_default(),
                        label: known(ways, at).unwrap_or_default(),
                        after: LabelEnd::Space,
                        ..Level::default()
                    };
                    add(kit, (0..ways.len()).map(level).collect())
                });
                let made = &kit.document.lists[list.0 as usize];
                let next = self.counter.next(made, list, level as u8);
                let item = Item { list, level: level as u8, start: (next != now).then_some(now) };
                self.counter.count(made, item);
                Ok(Some(Label { inlines, item: Some(item) }))
            }
        }
    }
}

fn add(kit: &mut Kit, levels: Vec<Level>) -> ListId {
    let id = ListId(kit.document.lists.len() as u32);
    kit.document.lists.push(List { levels, own: Vec::new() });
    id
}

/// The label of a level, if a document can have all numbers in it.
fn known(ways: &[Way], level: usize) -> Option<Vec<LabelPart>> {
    let number = |at: usize| ways[at].shape.kind().map(|_| LabelPart::Number(at as u8));
    let mut label = vec![];
    number(level)?;
    for part in &ways[level].parts {
        match part {
            Shown::Text(text) => label.push(LabelPart::Text(text.clone())),
            Shown::Number(at) => label.push(number(*at)?),
            Shown::Path => {
                for at in 0..=level {
                    if at > 0 {
                        label.push(LabelPart::Text(".".to_owned()));
                    }
                    label.push(number(at)?);
                }
            }
        }
    }
    Some(label)
}

/// The levels of a way of numbering.
fn ways(data: &[u8]) -> Vec<Way> {
    let mut reader = Reader::new(data);
    let mut ways = Vec::new();
    for _ in 0..LEVELS {
        let Some(head) = reader.take(12) else { break };
        let (format, end) = text(reader.rest(), 0);
        if reader.take(end).is_none() {
            break;
        }
        ways.push(Way {
            shape: Shape((long(head, 0) >> 5 & 15) as u8),
            parts: parts(&format, ways.len()),
            start: 1,
            has_own_look: long(head, 8) != SAME,
        });
    }
    // Where all begin, and in newer files where each does.
    let first = reader.word().unwrap_or(1);
    for (at, way) in ways.iter_mut().enumerate() {
        way.start = reader.long().unwrap_or(if at == 0 { first.into() } else { 1 }).max(1);
    }
    ways.resize(LEVELS, Way { start: 1, ..Way::default() });
    ways
}

/// Takes a label apart: `^1` is the number of the first level, `^n` that of all levels, and `^N` the same with a dot behind it.
fn parts(format: &str, level: usize) -> Vec<Shown> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut letters = format.chars();
    while let Some(letter) = letters.next() {
        if letter != '^' {
            plain.push(letter);
            continue;
        }
        let number = letters.next();
        let shown = match number {
            Some(digit @ '1'..='7') => Shown::Number(digit as usize - '1' as usize),
            Some('n' | 'N') => Shown::Path,
            _ => Shown::Number(level),
        };
        if !plain.is_empty() {
            parts.push(Shown::Text(std::mem::take(&mut plain)));
        }
        parts.push(shown);
        if number == Some('N') {
            plain.push('.');
        }
    }
    if !plain.is_empty() {
        parts.push(Shown::Text(plain));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_taken_apart() {
        let show = |format: &str| {
            let of = |part: Shown| match part {
                Shown::Text(text) => text,
                Shown::Number(at) => format!("[{at}]"),
                Shown::Path => "[path]".to_owned(),
            };
            parts(format, 4).into_iter().map(of).collect::<Vec<_>>().join("|")
        };
        assert_eq!(show("(^5)"), "(|[4]|)");
        assert_eq!(show("^1.^2."), "[0]|.|[1]|.");
        assert_eq!(show("^N"), "[path]|.");
        assert_eq!(show("제 ^8 장"), "제 |[4]| 장");
        assert_eq!(show("^"), "[4]");
        assert_eq!(show(""), "");
    }
}
