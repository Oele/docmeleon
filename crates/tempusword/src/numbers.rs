//! The numbers before headings, which the program counts. The file has what they show; here it is found out how they are made.

use docmeleon_text::{Counter, Item, LabelEnd, LabelPart, Level, List, ListId, NumberKind};

/// Longer ones are only text: what is known of each level is gone through at each number.
const LONGEST: usize = 100;

/// The numbers of a document.
#[derive(Debug, Default)]
pub(crate) struct Numbers {
    pub list: List,
    counter: Counter,
    /// Which levels had a number of their own, and which had one of a level in them that shows theirs.
    is_known: [bool; List::MOST_LEVELS],
    has_kind: [bool; List::MOST_LEVELS],
}

impl Numbers {
    /// Which item it is that has this before it, at a level counted from 0. None if it is not made as others of its level are, or not
    /// with the numbers that were counted: then it is only text.
    pub(crate) fn item(&mut self, shown: &str, level: u8, kind: Option<NumberKind>) -> Option<Item> {
        let at = usize::from(level);
        if at >= List::MOST_LEVELS || shown.len() > LONGEST {
            return None;
        }
        let (text, after) = match shown.strip_suffix('\t') {
            Some(text) => (text, LabelEnd::Tab),
            None => {
                shown.strip_suffix(' ').map_or((shown, LabelEnd::Nothing), |text| (text, LabelEnd::Space))
            }
        };
        let pieces = pieces(text);
        let count = pieces.iter().filter(|(_, is_number)| *is_number).count();
        // The last number is that of the level, and those before it are of the levels around it.
        let outermost = (at + 1).checked_sub(count).filter(|_| count > 0)?;
        let mut levels = self.list.levels.clone();
        levels.resize_with(levels.len().max(at + 1), Level::default);
        let mut has_kind = self.has_kind;
        let mut label = Vec::new();
        let mut of = outermost;
        let mut number = 0;
        for (piece, is_number) in pieces {
            if !is_number {
                label.push(LabelPart::Text(piece.to_owned()));
                continue;
            }
            let known = if has_kind[of] { Some(levels[of].kind) } else { kind.filter(|_| of == at) };
            let (found, n) = parse(piece, known)?;
            (levels[of].kind, has_kind[of], number) = (found, true, n);
            label.push(LabelPart::Number(of as u8));
            of += 1;
        }
        if self.is_known[at] && (levels[at].label != label || levels[at].after != after) {
            return None;
        }
        (levels[at].label, levels[at].after) = (label, after);
        let list = List { levels, own: Vec::new() };
        let id = ListId(0);
        let start = Some(number).filter(|&n| n != self.counter.next(&list, id, level));
        let item = Item { list: id, level, start };
        let mut counter = self.counter.clone();
        counter.count(&list, item);
        if counter.label(&list, id, level, None) != text {
            return None;
        }
        self.is_known[at] = true;
        (self.list, self.counter, self.has_kind) = (list, counter, has_kind);
        Some(item)
    }
}

/// Numbers and what is between them, each with whether it is a number.
fn pieces(text: &str) -> Vec<(&str, bool)> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let is_digit = |c: char| c.is_ascii_digit();
        let is_same = |c: char| {
            is_digit(c) == is_digit(first) && c.is_ascii_alphabetic() == first.is_ascii_alphabetic()
        };
        let (piece, more) = rest.split_at(rest.find(|c| !is_same(c)).unwrap_or(rest.len()));
        pieces.push((piece, first.is_ascii_alphanumeric()));
        rest = more;
    }
    pieces
}

/// The number that something shows, and its kind.
fn parse(piece: &str, kind: Option<NumberKind>) -> Option<(NumberKind, u32)> {
    let number = |kind: NumberKind| {
        let n = match kind {
            NumberKind::Decimal => piece.parse().ok()?,
            NumberKind::UpperRoman => roman(piece)?,
            NumberKind::UpperLetter => {
                let first = *piece.as_bytes().first().filter(|first| first.is_ascii_uppercase())?;
                (piece.len() as u32 - 1) * 26 + u32::from(first - b'A') + 1
            }
            _ => return None,
        };
        // What shows something else is another number.
        (kind.show(n, None) == piece).then_some((kind, n))
    };
    match kind {
        Some(kind) => number(kind),
        None => {
            // A single letter is one, but for those that lists with Roman numbers have first.
            let is_roman = piece.len() > 1 || "IVX".contains(piece);
            let letters = if is_roman { NumberKind::UpperRoman } else { NumberKind::UpperLetter };
            [NumberKind::Decimal, letters].into_iter().find_map(number)
        }
    }
}

fn roman(text: &str) -> Option<u32> {
    let value = |c: char| {
        Some(match c {
            'I' => 1,
            'V' => 5,
            'X' => 10,
            'L' => 50,
            'C' => 100,
            'D' => 500,
            'M' => 1000,
            _ => return None,
        })
    };
    let values: Vec<u32> = text.chars().take(20).map(value).collect::<Option<_>>()?;
    let less = |n: usize| values.get(n + 1).is_some_and(|next| *next > values[n]);
    let sum: i64 = (0..values.len()).map(|n| i64::from(values[n]) * if less(n) { -1 } else { 1 }).sum();
    u32::try_from(sum).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_that_are_counted() {
        let mut numbers = Numbers::default();
        let mut item = |shown, level| numbers.item(shown, level, None).map(|item| item.start);
        let labels =
            [("A.\t", 0), ("I.\t", 1), ("I.1\t", 2), ("I.2\t", 2), ("II.\t", 1), ("II.1\t", 2), ("B.\t", 0)];
        assert!(labels.into_iter().all(|(shown, level)| item(shown, level) == Some(None)));
        // One that does not go on where it was, and some that are not made as the others are.
        assert_eq!(item("D.\t", 0), Some(Some(4)));
        assert_eq!(item("V.\t", 1), Some(Some(5)));
        for (shown, level) in [("5.\t", 0), ("E. ", 0), ("E)\t", 0), ("VII.1\t", 2), ("\t", 0), ("1", 200)] {
            assert_eq!(item(shown, level), None, "{shown}");
        }
        assert_eq!(item("E.\t", 0), Some(None));
    }

    #[test]
    fn numbers_of_other_kinds() {
        let mut numbers = Numbers::default();
        assert_eq!(numbers.item("C) ", 0, Some(NumberKind::UpperRoman)).unwrap().start, Some(100));
        assert_eq!(numbers.list.levels[0].after, LabelEnd::Space);
        assert_eq!(parse("IIX", None), None);
        assert_eq!(parse("AB", Some(NumberKind::UpperLetter)), None);
        assert_eq!(parse("99999999999", None), None);
        assert_eq!(pieces("4.1.").len(), 4);
    }
}
