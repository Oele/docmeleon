//! The kinds of numbers that RTF has words for.

use docmeleon_text::NumberKind::{self, *};

const OF_PAGES: &[(&str, NumberKind)] = &[
    ("pgndec", Decimal),
    ("pgnucrm", UpperRoman),
    ("pgnlcrm", LowerRoman),
    ("pgnucltr", UpperLetter),
    ("pgnlcltr", LowerLetter),
    ("pgncnum", Circled),
    ("pgnid", Dashes),
];

/// After `\ftnn` or `\aftnn`.
const OF_NOTES: &[(&str, NumberKind)] = &[
    ("ar", Decimal),
    ("alc", LowerLetter),
    ("auc", UpperLetter),
    ("rlc", LowerRoman),
    ("ruc", UpperRoman),
    ("chi", Signs),
    ("cnum", Circled),
];

/// The number of a `\levelnfc`.
const OF_LEVELS: &[(i32, NumberKind)] = &[
    (0, Decimal),
    (1, UpperRoman),
    (2, LowerRoman),
    (3, UpperLetter),
    (4, LowerLetter),
    (5, Ordinal),
    (6, Words),
    (7, OrdinalWords),
    // The specification of RTF leaves this one out. It is in the numbers that all of Office has for this, MSONFC in [MS-OSHARED].
    (9, Signs),
    (18, Circled),
    (22, TwoDigits),
    (57, Dashes),
    (255, None),
];

/// The `\levelnfc` of a level that has a sign and no number.
pub(crate) const SIGN: i32 = 23;

fn kind(all: &[(&str, NumberKind)], word: &str) -> Option<NumberKind> {
    all.iter().find(|(own, _)| *own == word).map(|&(_, kind)| kind)
}

fn word<W: Copy>(all: &[(W, NumberKind)], kind: NumberKind) -> Option<W> {
    all.iter().find(|&&(_, own)| own == kind).map(|&(word, _)| word)
}

/// The kind of page numbers that a control word says.
pub(crate) fn of_pages(name: &str) -> Option<NumberKind> {
    kind(OF_PAGES, name)
}

/// The control word for page numbers of this kind.
pub(crate) fn for_pages(kind: NumberKind) -> Option<&'static str> {
    word(OF_PAGES, kind)
}

/// The kind of numbers of notes that the end of a control word says, after `\ftnn` or `\aftnn`.
pub(crate) fn of_notes(end: &str) -> Option<NumberKind> {
    kind(OF_NOTES, end)
}

/// The end of the control word for notes with numbers of this kind.
pub(crate) fn for_notes(kind: NumberKind) -> Option<&'static str> {
    word(OF_NOTES, kind)
}

/// The kind of numbers that a level of a list has.
pub(crate) fn of_level(n: i32) -> Option<NumberKind> {
    OF_LEVELS.iter().find(|&&(own, _)| own == n).map(|&(_, kind)| kind)
}

/// The number for a level of a list that has numbers of this kind.
pub(crate) fn for_level(kind: NumberKind) -> Option<i32> {
    word(OF_LEVELS, kind)
}
