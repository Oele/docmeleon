//! How characters look: fonts, sizes and attributes, and the bytes of text.
//!
//! Each document in a file has tables of fonts, of which the entries are named by their numbers: one with faces, sizes and colours,
//! one with the names of the faces, and one with attributes such as bold.

use docmeleon_core::{Budget, Color, Error, Length};
use docmeleon_packing::{charset, language, windows_font};
use docmeleon_text::{Capitals, CharProps, Position, Strike, Underline};

use crate::objects::Reading;
use crate::props::{color, length};

/// How long the entries are.
const FACE: usize = 34;
const ATTRIBUTES: usize = 12;
/// What stands behind the name of a font.
const FAMILY: usize = 12;
/// The program makes no more of them than this.
const MOST_FACES: usize = 400;
const MOST_NAMES: usize = 300;

/// The tables of a document.
#[derive(Debug, Default)]
pub(crate) struct Fonts {
    /// What each entry says. The room between letters is that of letters of one point, as it goes with their size.
    faces: Vec<CharProps>,
    /// The same, and whether letters are shown as small ones or each word with a capital, which no document can say.
    attributes: Vec<(CharProps, bool)>,
}

/// The number of an entry in the table with attributes, and of one in that with faces. 0 is none.
pub(crate) type Look = (u16, u16);

fn u16_at(bytes: &[u8], at: usize) -> usize {
    bytes.get(at..at + 2).map_or(0, |two| u16::from_le_bytes([two[0], two[1]]).into())
}

impl Fonts {
    /// The tables in a document. Where they are depends on what else is in it, of which not all is known, but no other place in
    /// it looks like them.
    pub(crate) fn find(document: Reading<'_>, budget: &mut Budget) -> Result<Fonts, Error> {
        let data = document.rest();
        for at in 0..data.len() {
            let count = u16_at(data, at);
            if !(1..MOST_FACES).contains(&count) {
                continue;
            }
            let Some(faces) = data.get(at + 2..at + 2 + FACE * count) else { continue };
            let names = u16_at(data, at + 2 + faces.len());
            if !(1..MOST_NAMES).contains(&names) {
                continue;
            }
            budget.work(count)?;
            let is_face = |face: &[u8; FACE]| {
                u16_at(face, 26) == 0
                    && u16_at(face, 32) == 0
                    && u16_at(face, 16) <= 100
                    && u16_at(face, 24) <= 100
                    && u16_at(face, 28) <= names
                    && u16_at(face, 30) <= names
            };
            if !faces.as_chunks::<FACE>().0.iter().all(is_face) {
                continue;
            }
            budget.memory((count + names) * size_of::<CharProps>())?;
            let rest = document.of(&data[at + 4 + faces.len()..]);
            if let Some(fonts) = Fonts::read(faces, names, rest, budget)? {
                return Ok(fonts);
            }
        }
        Ok(Fonts::default())
    }

    fn read(
        faces: &[u8],
        names: usize,
        mut rest: Reading<'_>,
        budget: &mut Budget,
    ) -> Result<Option<Fonts>, Error> {
        let mut own = Vec::with_capacity(names);
        for _ in 0..names {
            let (Some(name), Some(())) = (rest.words(), rest.skip(FAMILY)) else { return Ok(None) };
            own.push(name);
        }
        if rest.u32() != Some(0) {
            return Ok(None);
        }
        let Some(count) = rest.u16() else { return Ok(None) };
        let Some(attributes) = rest.take(usize::from(count) * ATTRIBUTES) else { return Ok(None) };
        budget.memory(usize::from(count) * size_of::<(CharProps, bool)>())?;
        budget.work(faces.len() + attributes.len())?;
        let names: Vec<_> = own.into_iter().map(name).collect();
        Ok(Some(Fonts {
            faces: faces.as_chunks::<FACE>().0.iter().map(|entry| face(entry, &names)).collect(),
            attributes: attributes.as_chunks::<ATTRIBUTES>().0.iter().map(self::attributes).collect(),
        }))
    }

    /// Whether there are none.
    pub(crate) fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    fn entry(&self, attributes: u16) -> Option<&(CharProps, bool)> {
        usize::from(attributes).checked_sub(1).and_then(|at| self.attributes.get(at))
    }

    /// Whether letters with this look do not look quite the same in a document.
    pub(crate) fn is_near(&self, look: Look, props: &CharProps) -> bool {
        self.entry(look.0).is_some_and(|(_, is_changed)| *is_changed)
            || props.spacing.is_some_and(|spacing| spacing != Length::ZERO)
    }

    /// What two entries come to, in text of this size if they do not say one.
    pub(crate) fn look(&self, (attributes, face): Look, size: Option<Length>) -> CharProps {
        let face = usize::from(face).checked_sub(1).and_then(|at| self.faces.get(at));
        let attributes = self.entry(attributes).map(|(props, _)| props.clone()).unwrap_or_default();
        let mut look = attributes.over(&face.cloned().unwrap_or_default());
        let size = look.size.or(size).unwrap_or(Length::points(12));
        look.spacing =
            look.spacing.map(|spacing| spacing.scaled(size.smallest(), Length::points(1).smallest()));
        look
    }
}

/// The name of a font.
fn name(bytes: &[u8]) -> Option<std::sync::Arc<str>> {
    // One in letters of 16 bits begins with a zero.
    let words = match bytes {
        [0, ..] => decode(Set::Letters(charset::WINDOWS_WEST), bytes),
        _ => windows_font::name(bytes).0,
    };
    let words = words.trim_matches(|c: char| c.is_control() || c.is_whitespace());
    (!words.is_empty()).then(|| words.into())
}

/// What an entry of the table with faces says: which of its parts hold is in its first byte.
fn face(entry: &[u8; FACE], names: &[Option<std::sync::Arc<str>>]) -> CharProps {
    const SIZE: u8 = 1;
    const COLOR: u8 = 2;
    const SPACING: u8 = 8;
    const FACE: u8 = 0x10;
    const BEHIND: u8 = 0x20;
    let has = |bit: u8| entry[0] & bit != 0;
    let long = |at: usize| i32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]);
    // Beside each colour stands whether it is one: 0 if it is, 1 if it is that of the window.
    let of = |at: usize| match u16_at(entry, at + 6) {
        0 => color(&entry[at..]).unwrap_or_default(),
        _ => Color::Auto,
    };
    let font = u16_at(entry, 28).checked_sub(1).and_then(|at| names.get(at)).cloned().flatten();
    CharProps {
        font: font.filter(|_| has(FACE)),
        size: has(SIZE).then(|| length(long(2))).filter(|size| *size > Length::ZERO),
        // In percents of how wide letters are, which is about two fifths of their size.
        spacing: has(SPACING).then(|| length(long(6)).scaled(2, 5 * 100)),
        color: has(COLOR).then(|| of(10)),
        background: has(BEHIND).then(|| of(18)),
        ..CharProps::default()
    }
}

/// What an entry of the table with attributes says: bits that are on, those that it says anything of, and kinds.
fn attributes(entry: &[u8; ATTRIBUTES]) -> (CharProps, bool) {
    const BOLD: usize = 1;
    const ITALIC: usize = 2;
    const STRIKE: usize = 4;
    const SUPER: usize = 0x100;
    const SUB: usize = 0x200;
    const SMALL: usize = 0x400;
    const CAPITALS: u8 = 1;
    const UNDERLINE: u8 = 2;
    const SMALL_LETTERS: u8 = 3;
    const INITIALS: u8 = 4;
    let (on, mask) = (u16_at(entry, 0), u16_at(entry, 2));
    let bit = |bit: usize| (mask & bit != 0).then_some(on & bit != 0);
    let position = match (bit(SUPER), bit(SUB)) {
        (Some(true), _) => Some(Position::Super),
        (_, Some(true)) => Some(Position::Sub),
        (None, None) => None,
        _ => Some(Position::Normal),
    };
    let capitals = (entry[6] & CAPITALS != 0).then_some(match entry[8] {
        2 => Capitals::All,
        _ => Capitals::None,
    });
    let is_changed = entry[6] & CAPITALS != 0 && matches!(entry[8], SMALL_LETTERS | INITIALS);
    let small = bit(SMALL).map(|is_small| if is_small { Capitals::Small } else { Capitals::None });
    let props = CharProps {
        bold: bit(BOLD),
        italic: bit(ITALIC),
        strike: bit(STRIKE).map(|is_on| if is_on { Strike::Single } else { Strike::None }),
        position,
        capitals: small.filter(|small| *small == Capitals::Small).or(capitals).or(small),
        underline: (entry[6] & UNDERLINE != 0).then_some(match entry[9] {
            2 => Underline::Single,
            3 => Underline::Double,
            4 => Underline::Words,
            _ => Underline::None,
        }),
        ..CharProps::default()
    };
    (props, is_changed)
}

/// What a piece of text says of itself, beside its look.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Attributes {
    pub(crate) look: Look,
    /// The number of a character style.
    pub(crate) style: Option<crate::objects::Id>,
    pub(crate) is_hidden: Option<bool>,
    pub(crate) language: Option<&'static str>,
    pub(crate) set: Option<u16>,
    /// Levels of a list at which the piece does not show, one bit for each.
    pub(crate) not_at: u32,
}

impl Attributes {
    /// All of them, until one that is 0.
    pub(crate) fn read(numbers: &mut Reading<'_>) -> Option<Attributes> {
        let mut said = Attributes::default();
        loop {
            let key = numbers.u8()?;
            if key == 0 {
                return Some(said);
            }
            let len = numbers.u8()?;
            // One that cannot be read is as if it were not there.
            let own = numbers.take(len.into())?;
            let _ = said.take(key, numbers.of(own));
        }
    }

    /// Takes one of them, by its number.
    fn take(&mut self, key: u8, mut numbers: Reading<'_>) -> Option<()> {
        const LOOK: u8 = 1;
        const STYLE: u8 = 3;
        const BITS: u8 = 4;
        const LANGUAGE: u8 = 5;
        const SET: u8 = 8;
        const HIDDEN: u16 = 1;
        const NOT_AT: u16 = 0x10;
        match key {
            LOOK => self.look = (numbers.u16()?, numbers.u16()?),
            STYLE => self.style = numbers.id()?,
            BITS => {
                let Some(said) = numbers.said()? else { return Some(()) };
                self.is_hidden = (said.mask & HIDDEN != 0).then_some(said.on & HIDDEN != 0);
                if said.on & NOT_AT != 0 {
                    let low = numbers.u16().unwrap_or(0);
                    self.not_at = low.into();
                }
            }
            LANGUAGE => {
                numbers.said()?;
                self.language = language::name(numbers.u16()?);
            }
            SET => self.set = numbers.u16().filter(|&set| charset::is_known(set)),
            _ => {}
        }
        Some(())
    }
}

/// How bytes stand for letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Set {
    /// A set of characters by its number.
    Letters(u16),
    /// Those of a font with signs.
    Signs,
}

impl Set {
    /// That of text in a font. `said` is what the text itself says of it.
    pub(crate) fn of(font: Option<&str>, said: Option<u16>) -> Set {
        match font {
            Some(font) if windows_font::has_signs(font) => Set::Signs,
            _ => {
                let of_font = || font.and_then(windows_font::character_set);
                Set::Letters(said.or_else(of_font).unwrap_or(charset::WINDOWS_WEST))
            }
        }
    }
}

/// The text of these bytes: letters of a set, and between two zeros ones of 16 bits.
pub(crate) fn decode(set: Set, bytes: &[u8]) -> String {
    // Some versions write a sign as the letter that Windows' set has for its byte.
    let of_byte = |byte: u32| char::from_u32(0xf000 + byte);
    let sign = |c: char| match c {
        _ if set != Set::Signs => Some(c),
        '!'..='\u{ff}' => of_byte(c.into()),
        _ => charset::windows_west(c).filter(|byte| *byte > b' ').and_then(|byte| of_byte(byte.into())),
    };
    let sign = |c: char| sign(c).unwrap_or(c);
    let mut out = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        let len = rest.iter().position(|&byte| byte == 0).unwrap_or(rest.len());
        match set {
            Set::Letters(set) => out.push_str(&charset::decode(set, &rest[..len])),
            Set::Signs => out.extend(rest[..len].iter().map(|&byte| sign(byte.into()))),
        }
        rest = rest.get(len + 1..).unwrap_or_default();
        let mut wide = Vec::new();
        while let [low, high, after @ ..] = rest {
            rest = after;
            match u16::from_le_bytes([*low, *high]) {
                0 => break,
                unit => wide.push(unit),
            }
        }
        let letters = char::decode_utf16(wide).map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER));
        out.extend(letters.map(sign));
    }
    out
}

/// A name or a remark in the file, without control characters.
pub(crate) fn words(bytes: &[u8]) -> String {
    let text = decode(Set::Letters(charset::WINDOWS_WEST), bytes);
    if text.chars().any(char::is_control) { text.replace(char::is_control, " ") } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_of_one_and_of_two_bytes() {
        let west = Set::of(Some("Arial"), None);
        assert_eq!(west, Set::Letters(1252));
        assert_eq!(decode(west, b"caf\xe9"), "café");
        assert_eq!(decode(west, b"a\0\x8b\x5b\x53\x4f\0\0b\0\xac\x20"), "a宋体b€");
        assert_eq!(decode(west, b"a\0\x8b"), "a\u{8b}".replace('\u{8b}', "‹"));
        assert_eq!(decode(Set::of(Some("Wingdings"), Some(1252)), b"v \0\xfc\0"), "\u{f076} \u{f0fc}");
        assert_eq!(decode(Set::Signs, b"\x9f\x81\0\x78\x01\0\0"), "\u{f09f}\u{f081}\u{f09f}");
        assert_eq!(Set::of(Some("Arial CE"), None), Set::Letters(1250));
        assert_eq!(Set::of(Some("Arial CE"), Some(1252)), Set::Letters(1252));
        assert_eq!(words(b"a\tb"), "a b");
    }
}
