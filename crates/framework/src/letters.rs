//! What stands in a text: letters, and codes between two noughts.

use docmeleon_packing::charset;

/// The letters of the PC, and what it shows for the codes below them.
const PC: u16 = 437;
const LOW: &str = "\u{a0}☺☻♥♦♣♠•◘○◙♂♀♪♫☼►◄↕‼¶§▬↨↑↓→←∟↔▲▼";

/// What the letters after a code look like, in bits.
pub(crate) const BOLD: u8 = 1;
pub(crate) const ITALIC: u8 = 2;
pub(crate) const UNDERLINE: u8 = 4;
pub(crate) const SUPER: u8 = 0x10;
pub(crate) const SUB: u8 = 0x20;
pub(crate) const STRIKE: u8 = 0x40;

/// Codes that are letters in a text.
pub(crate) const TAB: u8 = 0x09;
pub(crate) const FORM_FEED: u8 = 0x0c;
/// The end of a line, which the program made of a space.
pub(crate) const LINE: u8 = 0x0d;
/// A space at which no line ends, and the room that the program adds to make lines as long as others.
const HARD_SPACE: u8 = 0xfe;
pub(crate) const FILLER: u8 = 0xff;

/// What a code is, without two bits that say nothing more.
const KIND: u8 = 0x3f;
const PARAGRAPH: u8 = 0x01;
const NEW_PAGE: u8 = 0x03;
const PAGE_WAS_HERE: u8 = 0x04;
const LOOK: u8 = 0x05;
const LAST: u8 = 0x08;
const HIDDEN: u8 = 0x0e;
const OTHER_LOOK: u8 = 0x0f;
/// One of these bits: it is the end of a look.
const PLAIN: u8 = 0x80;

/// Between which columns a paragraph is, and how its lines are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ruler {
    /// Its first column, from 1 on.
    pub(crate) left: u8,
    /// Its last one, or 1 or 255 if nothing says so.
    pub(crate) right: u8,
    pub(crate) bits: u8,
    /// How far tab stops are apart, or 0.
    pub(crate) tab: u8,
}

/// A letter or a code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    Letter(u8),
    /// A paragraph begins.
    Paragraph(Ruler),
    /// How the letters look from here on.
    Look(u8),
    NewPage,
    /// Nothing that is to be seen or told.
    Nothing,
    /// Text for the printer.
    Hidden,
    /// A look that is not known.
    OtherLook,
    Unknown,
}

/// The first sign of a text that is not empty, and how long it is.
pub(crate) fn sign(text: &[u8], is_early: bool) -> (Sign, usize) {
    let byte = |at: usize| text.get(at).copied();
    if text[0] != 0 {
        return (Sign::Letter(text[0]), 1);
    }
    let Some(code) = byte(1) else { return (Sign::Unknown, 1) };
    let ends = |len: usize| byte(len - 1) == Some(0);
    let found = match code & KIND {
        PARAGRAPH => {
            let tab = byte(5).unwrap_or(0);
            let ruler = |tab| Sign::Paragraph(Ruler { left: text[2], right: text[3], bits: text[4], tab });
            // One of the early program can be in a file of a later one.
            match is_early || tab == 0 {
                true if ends(6) => Some((ruler(0), 6)),
                false if ends(7) => Some((ruler(tab), 7)),
                _ => None,
            }
        }
        LOOK if ends(4) => Some((Sign::Look(if code & PLAIN == 0 { text[2] } else { 0 }), 4)),
        NEW_PAGE if ends(5) => Some((Sign::NewPage, 5)),
        PAGE_WAS_HERE if ends(5) => Some((Sign::Nothing, 5)),
        LAST if ends(4) => Some((Sign::Nothing, 4)),
        OTHER_LOOK if ends(4) => Some((Sign::OtherLook, 4)),
        HIDDEN => text[2..].iter().position(|&byte| byte == 0).map(|len| (Sign::Hidden, len + 3)),
        _ => None,
    };
    found.unwrap_or((Sign::Unknown, 1))
}

/// The ruler that is said right before a text.
pub(crate) fn ruler_before(block: &[u8], text: usize, is_early: bool) -> Option<Ruler> {
    let code = block.get(text.checked_sub(if is_early { 6 } else { 7 })?..text)?;
    match sign(code, is_early) {
        (Sign::Paragraph(ruler), len) if len == code.len() => Some(ruler),
        _ => None,
    }
}

/// The character of a letter.
pub(crate) fn character(letter: u8) -> char {
    match letter {
        0..b' ' => LOW.chars().nth(letter.into()).unwrap_or(charset::UNKNOWN),
        b' '..=b'~' => letter.into(),
        0x7f => '⌂',
        HARD_SPACE => '\u{a0}',
        _ => charset::decode(PC, &[letter]).chars().next().unwrap_or(charset::UNKNOWN),
    }
}
