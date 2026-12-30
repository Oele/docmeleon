//! What looks and rulers say in the model's words.

use std::sync::Arc;

use docmeleon_core::{Color, Length, Rgb};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::{
    Alignment, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position, Strike, TabKind, TabLeader,
    TabStop, Underline,
};

use crate::parts::{Look, NamedLook, Ruler, Spacing};

/// This stands for no font of its own, and the numbers below it for the same in each script after the Roman one.
const NO_FONT: u16 = 0xff00;
const LAST_SCRIPT: u16 = 32;
/// So does this one.
const NO_FONT_TOO: u16 = 0x3fff;
/// The size that stands for none.
const NO_SIZE: u16 = 0xff00;
/// The points of a line, by which older versions counted what is in lines now.
const LINE: i64 = 12;

/// What is known of the font of a look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Font {
    /// Its name, if it has one.
    pub(crate) name: Option<Arc<str>>,
    /// The set that its text is in, if it is known.
    pub(crate) page: Option<u16>,
    /// Every code is a sign of its own.
    pub(crate) has_signs: bool,
    /// It should have a name.
    pub(crate) is_lost: bool,
}

/// Which script the text is in whose look has no font of its own; 0 for the Roman one.
fn script_without_font(number: u16) -> Option<u16> {
    match number {
        NO_FONT.. | NO_FONT_TOO => Some(0),
        _ => Some(NO_FONT - number).filter(|&script| script <= LAST_SCRIPT),
    }
}

/// The set of the text in a font. Some fonts for the Roman script have a number that was meant for one that no Macintosh had.
fn page(number: u16) -> Option<u16> {
    let number = match script_without_font(number) {
        Some(0) => 0,
        Some(script) => 0x4000 + 0x200 * (script - 1),
        None => number,
    };
    mac_font::page(number).or_else(|| (number < 0x7000).then_some(charset::MAC_ROMAN))
}

/// The font with a number, by the names that the file has.
pub(crate) fn font(number: u16, names: &[(u16, Vec<u8>)]) -> Font {
    let page = page(number);
    if script_without_font(number).is_some() {
        return Font { page, ..Font::default() };
    }
    let own = names.iter().find(|font| font.0 == number && !font.1.is_empty());
    let own = own.map(|font| text(&font.1, page)).filter(|name| !name.contains(charset::UNKNOWN));
    let name = own.or_else(|| mac_font::name(number).map(str::to_owned));
    let has_signs = mac_font::has_signs(number)
        || matches!(name.as_deref(), Some("Symbol" | "Zapf Dingbats" | "ZapfDingbats"));
    Font { is_lost: name.is_none(), name: name.map(Arc::from), page, has_signs }
}

/// Letters in a set.
pub(crate) fn text(bytes: &[u8], page: Option<u16>) -> String {
    match page {
        Some(charset::MAC_ROMAN) => charset::mac_roman_text(bytes),
        Some(page) => charset::mac_text(page, bytes).into_owned(),
        // Only the letters of ASCII are known of these.
        None => bytes.iter().map(|&byte| if byte < 0x80 { byte.into() } else { charset::UNKNOWN }).collect(),
    }
}

/// The size of a look, if it has one.
pub(crate) fn size(look: &Look) -> Option<Length> {
    (look.size > 0 && look.size < NO_SIZE).then(|| Length::points(look.size.into()))
}

/// What is meant where nothing is said.
pub(crate) fn plain() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        capitals: Some(Capitals::None),
        hidden: Some(false),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        ..CharProps::default()
    }
}

/// A line around the letters or above them, for which the model has no place.
pub(crate) fn has_lines(look: &Look) -> bool {
    look.more & 0x0240 != 0
}

/// What letters look like, without what a look does not say.
pub(crate) fn chars(look: &Look, font: &Font) -> CharProps {
    let face = |bit: u16| (look.face & bit != 0).then_some(true);
    let has = |bit: u16| look.more & bit != 0;
    let is_inverse = has(0x4000);
    let color = look.color.filter(|&color| color != Rgb::BLACK).map(Color::Rgb);
    CharProps {
        font: font.name.clone(),
        size: size(look),
        bold: face(1),
        italic: face(2),
        underline: match () {
            () if has(0x02) => Some(Underline::Dotted),
            () if look.face & 4 != 0 && has(0x04) => Some(Underline::Words),
            // The other one is a line that is lower.
            () if look.face & 4 != 0 || has(0x01) => Some(Underline::Single),
            () => None,
        },
        strike: has(0x20).then_some(Strike::Single),
        outline: face(8),
        shadow: face(0x10),
        capitals: match () {
            () if has(0x100) => Some(Capitals::All),
            () if has(0x80) => Some(Capitals::Small),
            () => None,
        },
        hidden: has(0x400).then_some(true),
        color: if is_inverse { Some(Color::Rgb(Rgb::WHITE)) } else { color },
        // The colour is what is around the letters then.
        background: is_inverse.then(|| color.unwrap_or(Color::Rgb(Rgb::BLACK))),
        position: match () {
            () if has(0x1008) => Some(Position::Super),
            () if has(0x2010) => Some(Position::Sub),
            () => None,
        },
        // QuickDraw moves letters by a point.
        spacing: match look.face & 0x60 {
            0x20 => Some(Length::points(-1)),
            0x40 => Some(Length::points(1)),
            _ => Some(fixed(look.spacing)).filter(|spacing| *spacing != Length::ZERO),
        },
        ..CharProps::default()
    }
}

/// What a look with a name says.
pub(crate) fn named_chars(named: &NamedLook, names: &[(u16, Vec<u8>)]) -> CharProps {
    chars(&named.look, &font(named.look.font, names))
}

/// A length in points of 16 and 16 bits. No page is longer than some 32,000 points.
fn fixed(length: i32) -> Length {
    Length::points(1).scaled(length.into(), 1 << 16)
}

/// How paragraphs stand below a ruler, in text that is so wide.
pub(crate) fn paras(ruler: &Ruler, width: Length) -> ParaProps {
    let is_there = |length: &Length| *length != Length::ZERO;
    let (first, left, right) = (fixed(ruler.first), fixed(ruler.left), fixed(ruler.right));
    let lines = ruler.spacing == Spacing::Lines;
    let above = if lines { fixed(ruler.above).scaled(LINE, 1) } else { fixed(ruler.above) };
    let line_spacing = match ruler.spacing {
        _ if ruler.line <= 0 => None,
        Spacing::Auto => Some(LineSpacing::AtLeast(fixed(ruler.line))),
        Spacing::Fixed => Some(LineSpacing::Exactly(fixed(ruler.line))),
        Spacing::Lines => Some(LineSpacing::Multiple(Lines::new(ruler.line.unsigned_abs(), 1 << 16))),
    };
    let tabs: Vec<TabStop> = ruler
        .tabs
        .iter()
        .filter(|tab| tab.place > 0)
        .map(|tab| TabStop {
            position: fixed(tab.place),
            kind: match tab.kind {
                2 => TabKind::Center,
                3 => TabKind::Right,
                4 => TabKind::Decimal,
                _ => TabKind::Left,
            },
            leader: match tab.leader {
                0 | b' ' => TabLeader::None,
                b'_' => TabLeader::Line,
                b'-' => TabLeader::Hyphens,
                b'=' => TabLeader::Equals,
                _ => TabLeader::Dots,
            },
        })
        .collect();
    ParaProps {
        alignment: match ruler.alignment {
            1 => Some(Alignment::Center),
            2 => Some(Alignment::Right),
            3 => Some(Alignment::Justify),
            _ => None,
        },
        left: Some(left).filter(is_there),
        right: Some(width - right).filter(|indent| is_there(indent) && ruler.right > 0),
        first_line: Some(first - left).filter(is_there),
        above: Some(above).filter(|above| *above > Length::ZERO),
        line_spacing: line_spacing.filter(|spacing| *spacing != LineSpacing::default()),
        tabs: (!tabs.is_empty()).then_some(tabs),
        ..ParaProps::default()
    }
}

/// What is meant where a ruler says nothing.
pub(crate) fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        ..ParaProps::default()
    }
}
