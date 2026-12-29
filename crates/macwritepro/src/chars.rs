//! How characters look.

use std::collections::HashMap;

use docmeleon_core::{Color, How, Length, Rgb, Unit, What};
use docmeleon_packing::mac_font as fonts;
use docmeleon_text::{Capitals, CharProps, Position, Strike, Underline};

use crate::file::{Font, Look};

/// Bits of a look's style.
pub(crate) const HOLDS: u32 = 0x80;
const SMALL_LETTERS: u32 = 0x4000;
/// What a style for characters has where it says nothing.
const NONE: u16 = 0xffff;
const NO_BITS: u32 = 0xffff_ffff;
const NO_REGION: i16 = -2;
const NO_TRACKING: i16 = -1000;

const BLACK: u8 = 1;
/// The number of black where a table of colours ends with it.
const LAST: u8 = 0xff;

/// The colours by their numbers.
const COLORS: [u32; 81] = [
    0xffffff, 0x000000, 0x222222, 0x444444, 0x666666, 0x888888, 0xaaaaaa, 0xcccccc, 0xeeeeee, 0x440000,
    0x663300, 0x996600, 0x002200, 0x003333, 0x003399, 0x000055, 0x330066, 0x660066, 0x770000, 0x993300,
    0xcc9900, 0x004400, 0x336666, 0x0033ff, 0x000077, 0x660099, 0x990066, 0xaa0000, 0xcc3300, 0xffcc00,
    0x006600, 0x006666, 0x0066ff, 0x0000aa, 0x663399, 0xcc0099, 0xdd0000, 0xff3300, 0xffff00, 0x008800,
    0x009999, 0x0099ff, 0x0000dd, 0x9900cc, 0xff0099, 0xff3333, 0xff6600, 0xffff33, 0x00ee00, 0x00cccc,
    0x00ccff, 0x3366ff, 0x9933ff, 0xff33cc, 0xff6666, 0xff6633, 0xffff66, 0x66ff66, 0x66cccc, 0x66ffff,
    0x3399ff, 0x9966ff, 0xff66ff, 0xff9999, 0xff9966, 0xffff99, 0x99ff99, 0x66ffcc, 0x99ffff, 0x66ccff,
    0x9999ff, 0xff99ff, 0xffcccc, 0xffcc99, 0xffffcc, 0xccffcc, 0x99ffcc, 0xccffff, 0x99ccff, 0xccccff,
    0xffccff,
];

/// The languages by the numbers that the Macintosh has for countries.
const LANGUAGES: [&str; 22] = [
    "en-US", "fr-FR", "en-GB", "de-DE", "it-IT", "nl-NL", "nl-BE", "sv-SE", "es-ES", "da-DK", "pt-PT",
    "fr-CA", "nb-NO", "he-IL", "ja-JP", "en-AU", "ar", "fi-FI", "fr-CH", "de-CH", "el-GR", "is-IS",
];

/// What a look comes to.
#[derive(Clone, Default)]
pub(crate) struct Chars {
    /// All that it says.
    pub(crate) props: CharProps,
    /// Bits of its style.
    pub(crate) bits: u32,
    /// The number that the font would have on every Macintosh.
    pub(crate) font: Option<u16>,
    pub(crate) loses: Vec<(What, How)>,
}

/// What characters are where nothing is said of them.
pub(crate) fn plain() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        capitals: Some(Capitals::None),
        color: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        ..CharProps::default()
    }
}

/// The names of the fonts by their numbers in the file.
pub(crate) fn names(fonts: &[Font]) -> HashMap<u16, &str> {
    fonts
        .iter()
        .rev()
        .filter(|font| !font.name.is_empty())
        .map(|font| (font.number, &font.name[..]))
        .collect()
}

/// The colour with a number, if there is one. Black is what a program takes by itself.
pub(crate) fn color(number: u16) -> Option<Color> {
    match u8::try_from(number) {
        Ok(BLACK | LAST) => Some(Color::Auto),
        Ok(number) => COLORS.get(usize::from(number)).map(|&color| {
            let [_, rgb @ ..] = color.to_be_bytes();
            Color::Rgb(Rgb::from_bytes(rgb))
        }),
        Err(_) => None,
    }
}

/// Whether a colour behind something shows on white paper.
pub(crate) fn is_seen(fill: u16) -> bool {
    fill != 0
}

/// How large letters are.
pub(crate) fn size(look: &Look) -> Length {
    // No size is that of the system's font.
    Length::new(if look.size == 0 { 48 } else { look.size.into() }, Unit::QUARTER_POINT)
}

/// All that a look says. In a style for characters some of it is not said.
pub(crate) fn chars(look: &Look, names: &HashMap<u16, &str>, is_style: bool) -> Chars {
    let mut loses = Vec::new();
    let mut lose = |what, how| loses.push((what, how));
    let name = names.get(&look.font).copied().or_else(|| fonts::name(look.font));
    let has_font = !is_style || look.font != NONE;
    if has_font && name.is_none() {
        lose(What::Font, How::Replaced);
    }
    let has_size = !is_style || look.size != NONE;
    let has_bits = !is_style || look.style != NO_BITS;
    let on = |bit: u32| look.style & bit != 0;
    let said = |is_so: bool| has_bits.then_some(is_so);
    // Capitals shown as small letters.
    if has_bits && on(SMALL_LETTERS) {
        lose(What::CharacterFormat, How::Dropped);
    }
    // These letters keep their size, unlike those of notes' marks. How far they move is a guess.
    let moved = if has_size { size(look) } else { Length::points(12) }.scaled(1, 3);
    let of_color = color(look.color.into());
    if of_color.is_none() {
        lose(What::CharacterFormat, How::Dropped);
    }
    let language = usize::try_from(look.region).ok().and_then(|region| LANGUAGES.get(region));
    if language.is_none() && look.region >= 0 {
        lose(What::Language, How::Dropped);
    }
    let spacing = size(look).scaled(look.tracking.into(), 100);
    let props = CharProps {
        font: has_font.then(|| name.unwrap_or("Geneva").into()),
        size: has_size.then(|| size(look)),
        bold: said(on(0x01)),
        italic: said(on(0x02)),
        underline: has_bits.then(|| match () {
            () if on(0x2000) => Underline::Double,
            () if on(0x1000) => Underline::Words,
            () if on(0x04) => Underline::Single,
            () => Underline::None,
        }),
        strike: has_bits.then(|| if on(0x0200) { Strike::Single } else { Strike::None }),
        outline: said(on(0x08)),
        shadow: said(on(0x10)),
        capitals: has_bits.then(|| match () {
            () if on(0x0400) => Capitals::All,
            () if on(0x0800) => Capitals::Small,
            () => Capitals::None,
        }),
        color: if is_style && look.color == LAST { None } else { of_color.or(Some(Color::Auto)) },
        position: has_bits.then(|| match () {
            () if on(0x0100) => Position::Super,
            () if on(0x20) => Position::Raised(moved),
            () if on(0x40) => Position::Raised(-moved),
            () => Position::Normal,
        }),
        spacing: (!is_style || (look.tracking != NO_TRACKING && has_size)).then_some(spacing),
        language: language.filter(|_| !is_style || look.region != NO_REGION).map(|&language| language.into()),
        ..CharProps::default()
    };
    let own = name.and_then(fonts::number).filter(|own| own.1).map(|own| own.0);
    Chars { props, bits: if has_bits { look.style } else { 0 }, font: own, loses }
}
