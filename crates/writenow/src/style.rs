//! The styles that every WriteNow document has.

use crate::file::{Says, Style, says};
use crate::items::{Alignment, Look, Ruler, Tab, TabKind};

/// Their names, in the order of their numbers from 1 on. A file has only the last of them.
pub const STYLES: [&str; 7] = [
    "Body Style",
    "Header Style",
    "Footer Style",
    "Footnote Style",
    "Footnote Number Style",
    "Footnote Reference Style",
    "Table Style",
];

pub(crate) const BODY: u8 = 1;
pub(crate) const HEADER: u8 = 2;
pub(crate) const FOOTER: u8 = 3;
pub(crate) const NOTE: u8 = 4;
pub(crate) const NOTE_NUMBER: u8 = 5;
pub(crate) const NOTE_REFERENCE: u8 = 6;
pub(crate) const TABLE: u8 = 7;

/// How text looks in a new document: Geneva 12, the first of its fonts, in black.
pub(crate) fn first_look() -> Look {
    Look { size: 12, ..Look::default() }
}

/// The ruler of a new document: an inch from both sides, and tab stops at 1½, 2 and 6 inches.
pub(crate) fn first_ruler() -> Ruler {
    let tabs = [108, 144, 432].map(|position| Tab { position, kind: TabKind::Left });
    Ruler { left: 72, right: 72, first: 72, spacing: 16, tabs: tabs.into(), ..Ruler::default() }
}

/// What a paragraph style takes away of the text's own bold and so on: all that it does not have itself.
pub(crate) const TAKES_ALL: [u8; 3] = [0xff, 0x80, 0x7e];

/// The styles of a new document.
pub(crate) fn of_new_document() -> Vec<Option<Style>> {
    from_body(first_look(), first_ruler())
}

/// The styles of a new document, if that began with text that looks like this and stands like this.
pub(crate) fn from_body(look: Look, ruler: Ruler) -> Vec<Option<Style>> {
    let all = Says { chars: says::ALL_CHARS, paras: says::ALL_PARAS };
    let paragraph = |number: u8, sets: Says, look: Look, ruler: Ruler| Style {
        name: (number == TABLE).then(|| STYLES[6].as_bytes().to_vec()),
        base: if number == BODY { 0 } else { BODY },
        next: number,
        sets,
        defines: all,
        look,
        takes: TAKES_ALL,
        ruler: Some(ruler),
        ..Style::default()
    };
    let characters = |number: u8, size: u16| {
        let says = Says { chars: says::SIZE | says::SHIFT, paras: 0 };
        let look = Look { size, shift: 4, ..Look::default() };
        Style { next: number, sets: says, defines: says, look, ..Style::default() }
    };
    let ruler = Ruler { style: 0, ..ruler };
    let centred = Ruler { alignment: Alignment::Center, ..ruler.clone() };
    let is_centred = Says { chars: 0, paras: says::ALIGNMENT };
    let of_table = Ruler { left: 4, right: 4, first: 4, tabs: Vec::new(), ..ruler.clone() };
    let sides = Says { chars: 0, paras: says::LEFT | says::RIGHT | says::FIRST | says::TABS };
    [
        paragraph(BODY, all, look, ruler.clone()),
        paragraph(HEADER, is_centred, look, centred.clone()),
        paragraph(FOOTER, is_centred, look, centred),
        paragraph(NOTE, Says { chars: says::SIZE, paras: 0 }, Look { size: 10, ..look }, ruler),
        characters(NOTE_NUMBER, 9),
        characters(NOTE_REFERENCE, 10),
        paragraph(TABLE, sides, look, of_table),
    ]
    .map(Some)
    .into()
}
