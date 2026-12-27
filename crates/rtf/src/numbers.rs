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
