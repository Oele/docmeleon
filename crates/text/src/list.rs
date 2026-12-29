//! Numbered lists, and numbers as a program shows them.

use std::collections::HashMap;

use crate::{Alignment, CharProps, Inline, InlineKind, Own, ParaProps, Underline};

/// Letters go on with two and more of the same: aa, bb, …, but no further than this.
const MOST_SIGNS: u32 = 40;

/// The number of a list: its place in [`Document::lists`](crate::Document::lists).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ListId(pub u32);

/// A list, with numbers or with signs: what its items have in common.
///
/// An item of a level gets the next number of that level. Those of the levels in it begin again after it. A level around it that has
/// had no item has its first number from then on, as if it had one: after "1.a" comes "2". The text of all sections is counted
/// through; every header, footer and note is counted by itself. What a file counts otherwise its items say ([`Item::start`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    /// Its levels, the outermost first; no more than [`List::MOST_LEVELS`].
    pub levels: Vec<Level>,
    /// What belongs to one format.
    pub own: Vec<Own>,
}

impl List {
    /// How many levels a list may have. Word has nine, OpenDocument ten.
    pub const MOST_LEVELS: usize = 10;
}

/// A level of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    /// The number of its first item.
    pub start: u32,
    /// What its numbers look like. One with signs has a kind too, that nothing shows.
    pub kind: NumberKind,
    /// What stands before an item.
    pub label: Vec<LabelPart>,
    /// Numbers of other levels that stand there are Arabic ones, whatever their own kind.
    pub has_plain_numbers: bool,
    /// What is between that and the text.
    pub after: LabelEnd,
    /// Whether the label starts, has its middle or ends where the paragraph's first line starts.
    pub alignment: Alignment,
    /// What it says of how the label looks, beyond the mark at the end of the paragraph.
    pub chars: CharProps,
    /// Where its paragraphs stand. Each of them says so itself as well: here it is for new ones.
    pub paras: ParaProps,
}

impl Default for Level {
    fn default() -> Level {
        Level {
            start: 1,
            kind: NumberKind::Decimal,
            label: Vec::new(),
            has_plain_numbers: false,
            after: LabelEnd::Tab,
            alignment: Alignment::Left,
            chars: CharProps::default(),
            paras: ParaProps::default(),
        }
    }
}

impl Level {
    /// How the label looks before a paragraph whose mark at its end says this beyond its style: as the mark, but without a line
    /// below it, and shown also if the mark is hidden.
    pub fn label_props(&self, mark: &CharProps) -> CharProps {
        let plain =
            CharProps { underline: Some(Underline::None), hidden: Some(false), ..CharProps::default() };
        self.chars.over(&plain).over(mark)
    }
}

/// A part of what stands before an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LabelPart {
    /// Text, or a sign.
    Text(String),
    /// The number of the level at this place, counted from 0: its own, or one around it.
    Number(u8),
}

/// What is between the label of an item and its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LabelEnd {
    /// A tab.
    #[default]
    Tab,
    /// A space.
    Space,
    /// Nothing.
    Nothing,
}

/// Which item of which list something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Item {
    /// The list.
    pub list: ListId,
    /// The level, counted from 0.
    pub level: u8,
    /// Its number, if that is not the next one.
    pub start: Option<u32>,
}

/// What stands before the text of an item of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Label {
    /// What it shows: text, and mostly a tab. A format without lists has this as text.
    pub inlines: Vec<Inline>,
    /// What it is a number or a sign of; none if the file has only what it shows.
    pub item: Option<Item>,
}

/// What numbers look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NumberKind {
    /// 1, 2, 3.
    #[default]
    Decimal,
    /// 01, 02, …, 10.
    TwoDigits,
    /// a, b, …, z, aa, bb.
    LowerLetter,
    /// A, B.
    UpperLetter,
    /// i, ii, iii.
    LowerRoman,
    /// I, II, III.
    UpperRoman,
    /// 1st, 2nd, or as the text's language has it.
    Ordinal,
    /// One, Two, in English.
    Words,
    /// First, Second, in English.
    OrdinalWords,
    /// *, †, ‡, §, **.
    Signs,
    /// ①, ②.
    Circled,
    /// - 1 -.
    Dashes,
    /// Nothing.
    None,
}

impl NumberKind {
    /// A number of this kind in a text of a language, "nl-NL".
    pub fn show(self, n: u32, language: Option<&str>) -> String {
        use NumberKind::*;
        // Letters and signs have none for 0.
        let repeated = |signs: &[&str]| {
            let from_none = n.checked_sub(1).map(|n| (n as usize % signs.len(), n / signs.len() as u32));
            from_none.map_or_else(String::new, |(at, rounds)| {
                signs[at].repeat((rounds + 1).min(MOST_SIGNS) as usize)
            })
        };
        let letters = |first: u8| {
            let letters: Vec<String> = (0..26).map(|i| char::from(first + i).to_string()).collect();
            repeated(&letters.iter().map(String::as_str).collect::<Vec<_>>())
        };
        match self {
            Decimal => n.to_string(),
            TwoDigits => format!("{n:02}"),
            LowerLetter => letters(b'a'),
            UpperLetter => letters(b'A'),
            LowerRoman => roman(n).to_lowercase(),
            UpperRoman => roman(n),
            Ordinal => ordinal(n, language.unwrap_or_default()),
            Words if (1..1_000_000).contains(&n) => capital(&in_words(n)),
            OrdinalWords if (1..1_000_000).contains(&n) => capital(&nth_in_words(n)),
            Words | OrdinalWords => n.to_string(),
            Signs => repeated(&["*", "†", "‡", "§"]),
            Circled => match n {
                1..=20 => char::from_u32(0x245f + n).unwrap_or(' ').to_string(),
                _ => n.to_string(),
            },
            Dashes => format!("- {n} -"),
            None => String::new(),
        }
    }
}

fn ordinal(n: u32, language: &str) -> String {
    let language = language.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    let end = match (&language[..], n % 10, n % 100) {
        ("en" | "", _, 11..=13) => "th",
        ("en" | "", 1, _) => "st",
        ("en" | "", 2, _) => "nd",
        ("en" | "", 3, _) => "rd",
        ("en" | "", ..) => "th",
        ("fr", ..) if n == 1 => "er",
        ("fr" | "nl", ..) => "e",
        ("es" | "it" | "pt", ..) => "º",
        _ => ".",
    };
    format!("{n}{end}")
}

/// A number below a million in words.
fn in_words(n: u32) -> String {
    const ONES: [&str; 20] = [
        "",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] =
        ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let and_rest = |start: String, between: &str, rest: u32| match rest {
        0 => start,
        rest => start + between + &in_words(rest),
    };
    match n {
        ..20 => ONES[n as usize].to_owned(),
        20..100 => and_rest(TENS[n as usize / 10].to_owned(), "-", n % 10),
        100..1000 => and_rest(in_words(n / 100) + " hundred", " ", n % 100),
        _ => and_rest(in_words(n / 1000) + " thousand", " ", n % 1000),
    }
}

fn nth_in_words(n: u32) -> String {
    let words = in_words(n);
    let at = words.rfind([' ', '-']).map_or(0, |at| at + 1);
    let (before, last) = words.split_at(at);
    let last = match last {
        "one" => "first".to_owned(),
        "two" => "second".to_owned(),
        "three" => "third".to_owned(),
        "five" => "fifth".to_owned(),
        "eight" => "eighth".to_owned(),
        "nine" => "ninth".to_owned(),
        "twelve" => "twelfth".to_owned(),
        tens if tens.ends_with('y') => format!("{}ieth", &tens[..tens.len() - 1]),
        other => format!("{other}th"),
    };
    before.to_owned() + &last
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

fn roman(mut n: u32) -> String {
    const PARTS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    if !(1..=30_000).contains(&n) {
        return n.to_string();
    }
    let mut out = String::new();
    for (value, letters) in PARTS {
        while n >= value {
            n -= value;
            out.push_str(letters);
        }
    }
    out
}

/// How far lists have come, while a text is read or written from its start.
#[derive(Clone, Debug, Default)]
pub struct Counter {
    counts: HashMap<ListId, [Option<u32>; List::MOST_LEVELS]>,
}

impl Counter {
    /// Before any item.
    pub fn new() -> Counter {
        Counter::default()
    }

    /// The number that an item gets that does not say its own.
    pub fn next(&self, list: &List, id: ListId, level: u8) -> u32 {
        let count = self.counts.get(&id).and_then(|counts| *counts.get(usize::from(level))?);
        match count {
            Some(n) => n.saturating_add(1),
            None => list.levels.get(usize::from(level)).map_or(1, |level| level.start),
        }
    }

    /// Counts an item. Its number, or none if there is no such level.
    pub fn count(&mut self, list: &List, item: Item) -> Option<u32> {
        let at = usize::from(item.level);
        if at >= list.levels.len().min(List::MOST_LEVELS) {
            return None;
        }
        let n = item.start.unwrap_or_else(|| self.next(list, item.list, item.level));
        let counts = self.counts.entry(item.list).or_default();
        for (count, around) in counts[..at].iter_mut().zip(&list.levels) {
            count.get_or_insert(around.start);
        }
        counts[at] = Some(n);
        counts[at + 1..].fill(None);
        Some(n)
    }

    /// What stands before the item that was counted last, as [`Label::inlines`] has it. `mark` is what the mark at the end of its
    /// paragraph says.
    pub fn show(&self, list: &List, item: Item, mark: &CharProps, language: Option<&str>) -> Vec<Inline> {
        let Some(level) = list.levels.get(usize::from(item.level)) else { return Vec::new() };
        let mut text = self.label(list, item.list, item.level, language);
        if level.after == LabelEnd::Space {
            text.push(' ');
        }
        let props = level.label_props(mark);
        let mut inlines = Vec::new();
        if !text.is_empty() {
            inlines.push(Inline { props: props.clone(), ..Inline::text(text) });
        }
        if level.after == LabelEnd::Tab {
            inlines.push(Inline { props, ..Inline::new(InlineKind::Tab) });
        }
        inlines
    }

    /// The text before the last item that was counted of this level, without what is behind it.
    pub fn label(&self, list: &List, id: ListId, level: u8, language: Option<&str>) -> String {
        let Some(of) = list.levels.get(usize::from(level)) else { return String::new() };
        let mut out = String::new();
        for part in &of.label {
            match part {
                LabelPart::Text(text) => out.push_str(text),
                LabelPart::Number(k) => {
                    let Some(around) = list.levels.get(usize::from(*k)).filter(|_| *k <= level) else {
                        continue;
                    };
                    let count = self.counts.get(&id).and_then(|counts| *counts.get(usize::from(*k))?);
                    let is_plain = of.has_plain_numbers && around.kind != NumberKind::None;
                    let kind = if is_plain { NumberKind::Decimal } else { around.kind };
                    out.push_str(&kind.show(count.unwrap_or(around.start), language));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        use NumberKind::*;
        let said = |kind: NumberKind| [1, 4, 27, 12].map(|n| kind.show(n, Option::None)).join(" ");
        assert_eq!(said(Decimal), "1 4 27 12");
        assert_eq!(said(TwoDigits), "01 04 27 12");
        assert_eq!(said(LowerLetter), "a d aa l");
        assert_eq!(said(UpperRoman), "I IV XXVII XII");
        assert_eq!(said(LowerRoman), "i iv xxvii xii");
        assert_eq!(said(Ordinal), "1st 4th 27th 12th");
        assert_eq!(Ordinal.show(3, Some("nl-NL")), "3e");
        assert_eq!(Ordinal.show(3, Some("de-DE")), "3.");
        assert_eq!(said(Signs), "* § ‡‡‡‡‡‡‡ §§§");
        assert_eq!(said(Circled), "① ④ 27 ⑫");
        assert_eq!(said(Words), "One Four Twenty-seven Twelve");
        assert_eq!(said(OrdinalWords), "First Fourth Twenty-seventh Twelfth");
        assert_eq!(OrdinalWords.show(312_040, Option::None), "Three hundred twelve thousand fortieth");
        for kind in [LowerLetter, UpperRoman, OrdinalWords, Signs, TwoDigits, Circled] {
            assert!(
                [0, u32::MAX].iter().all(|&n| kind.show(n, Option::None).chars().count() < 100),
                "{kind:?}"
            );
        }
        assert_eq!(
            (LowerLetter.show(0, Option::None), UpperRoman.show(0, Option::None)),
            (String::new(), "0".into())
        );
    }

    #[test]
    fn levels_begin_again_after_one_around_them() {
        use LabelPart::{Number, Text};
        let level = |kind, label| Level { kind, label, ..Level::default() };
        let list = List {
            levels: vec![
                level(NumberKind::UpperRoman, vec![Number(0), Text(".".into())]),
                level(NumberKind::Decimal, vec![Number(0), Text(".".into()), Number(1)]),
                Level {
                    has_plain_numbers: true,
                    start: 5,
                    ..level(NumberKind::LowerLetter, vec![Number(0), Number(1), Number(2)])
                },
            ],
            own: Vec::new(),
        };
        let mut counter = Counter::new();
        let id = ListId(3);
        let items = [
            (1, None),
            (0, None),
            (0, None),
            (1, None),
            (1, Some(7)),
            (2, None),
            (1, None),
            (0, None),
            (1, None),
        ];
        let said: Vec<String> = items
            .iter()
            .map(|&(level, start)| {
                counter.count(&list, Item { list: id, level, start }).unwrap();
                counter.label(&list, id, level, None)
            })
            .collect();
        assert_eq!(said, ["I.1", "II.", "III.", "III.1", "III.7", "375", "III.8", "IV.", "IV.1"]);
        // One in between that has no item has its first number as well.
        let mut after = |level| {
            counter.count(&list, Item { list: id, level, start: None }).unwrap();
            counter.label(&list, id, level, None)
        };
        assert_eq!([0, 2, 1].map(&mut after), ["V.", "515", "V.2"]);
        assert_eq!(counter.count(&list, Item { list: id, level: 3, start: None }), None);
        assert_eq!(counter.label(&list, id, 200, None), "");
    }
}
