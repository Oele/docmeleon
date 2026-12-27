//! Fonts, and what characters look like in WordPerfect.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Color, How, Length, Rgb, Unit, What};
use docmeleon_packing::mac_font::rough_width;
use docmeleon_text::{Capitals, CharProps, Position, Strike, Underline};

use super::Writer;
use crate::packets;

/// The unit of fonts.
const FONT_UNIT: Unit = Unit::per_inch(3600);
/// The size if a document says none: 12 points.
const USUAL: u16 = 600;

/// The attributes, by their numbers in codes.
const SUPERSCRIPT: u8 = 5;
const SUBSCRIPT: u8 = 6;
const OUTLINE: u8 = 7;
const ITALIC: u8 = 8;
const SHADOW: u8 = 9;
const DOUBLE_UNDERLINE: u8 = 11;
const BOLD: u8 = 12;
const STRIKEOUT: u8 = 13;
const UNDERLINE: u8 = 14;
const SMALL_CAPS: u8 = 15;
/// The bits of those that go on below an indent.
pub(super) const UNDERLINES: u16 = 1 << UNDERLINE | 1 << DOUBLE_UNDERLINE;

/// What WordPerfect goes by when its printer does not have a font: how high the capitals, the small letters and the descenders are
/// in parts of its size, how far italics lean, and what kind of letters they are.
struct Kind {
    /// Parts of the names of its fonts, in small letters.
    names: &'static [&'static str],
    /// A number for the family.
    family: u8,
    looks: [u8; 11],
}

/// All letters are as wide in the first of these; the last but one is for all fonts that have no name here.
const KINDS: [Kind; 5] = [
    Kind {
        names: &["courier", "mono", "consolas", "fixed", "typewriter", "menlo", "monaco", "terminal"],
        family: 201,
        looks: [0xfe, 0x15, 0x36, 0x10, 0x58, 0x07, 0, 0, 0, 0x04, 0x11],
    },
    Kind {
        names: &[
            "helvetica",
            "arial",
            "swiss",
            "sans",
            "univers",
            "verdana",
            "geneva",
            "tahoma",
            "calibri",
            "chicago",
            "futura",
            "gothic",
        ],
        family: 177,
        looks: [0xe4, 0x1b, 0x32, 0x14, 0xbc, 0x07, 0, 0, 0, 0, 0x10],
    },
    Kind {
        names: &["schoolbook"],
        family: 91,
        looks: [0x98, 0x1c, 0x1a, 0x13, 0xe0, 0x06, 0, 0, 0, 0x12, 0x20],
    },
    Kind { names: &["times"], family: 142, looks: [0xf4, 0x1a, 0x5c, 0x12, 0x1a, 0x09, 0, 0, 0, 0x10, 0x20] },
    Kind {
        names: &["palatino"],
        family: 188,
        looks: [0x58, 0x1b, 0x20, 0x12, 0xe6, 0x0a, 0, 0, 0x80, 0x82, 0],
    },
];

fn kind_of(name: &str) -> &'static Kind {
    let name = name.to_lowercase();
    KINDS.iter().find(|kind| kind.names.iter().any(|part| name.contains(part))).unwrap_or(&KINDS[3])
}

/// A font in a size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Face {
    /// Its place in the list of fonts.
    pub(super) number: u8,
    pub(super) name: Arc<str>,
    /// In 3600ths of an inch.
    pub(super) size: u16,
}

impl Face {
    pub(super) fn is_typed(&self) -> bool {
        kind_of(&self.name).family == KINDS[0].family
    }

    pub(super) fn flags(&self) -> u8 {
        0x40 | if self.is_typed() { 0 } else { packets::PROPORTIONAL }
    }

    /// A number that a code for the font and the font in the list have, by which they are known to belong together.
    pub(super) fn check(&self) -> u16 {
        0x100 + u16::from(self.number)
    }

    /// The first 24 bytes of its description: all but its size and how it looks.
    pub(super) fn describe(&self) -> Vec<u8> {
        let kind = kind_of(&self.name);
        // About as wide as the letters are in the fonts of printers.
        let width = if self.is_typed() { self.size / 5 } else { (u32::from(self.size) * 9 / 50) as u16 };
        let mut data = Vec::with_capacity(24);
        data.extend(self.size.to_le_bytes());
        data.extend(width.max(1).to_le_bytes());
        data.extend(kind.looks);
        data.extend([self.flags(), kind.family, 0]);
        // The number of its name, and which sets of characters it has: none in particular.
        data.extend([0; 6]);
        data
    }

    /// How high a line of it is, in 1/1200 inch.
    pub(super) fn height(&self) -> i32 {
        i32::from(self.size.div_ceil(3))
    }

    /// About how wide a character is, in thousandths of 1/1200 inch.
    pub(super) fn wide(&self, c: char, is_bold: bool) -> i64 {
        let byte = u8::try_from(c).ok().filter(u8::is_ascii).unwrap_or(b'n');
        i64::from(rough_width(byte, self.is_typed(), is_bold)) * i64::from(self.size) / 3
    }
}

/// How characters look: all that codes say of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Dress {
    pub(super) face: Rc<Face>,
    pub(super) color: Rgb,
    pub(super) language: Option<[u8; 2]>,
    /// What is underlined, if anything is.
    pub(super) underlines: Option<u8>,
    /// Of each attribute a bit.
    pub(super) attributes: u16,
    /// Letters are written as capitals.
    pub(super) is_upper: bool,
}

impl Dress {
    pub(super) fn is_bold(&self) -> bool {
        self.attributes & 1 << BOLD != 0
    }
}

/// Spaces and tabs are underlined, or only words.
pub(super) const ALL: u8 = 3;
const WORDS: u8 = 0;

impl Writer<'_> {
    /// The font with this name in this size.
    pub(super) fn face(&mut self, name: Option<&Arc<str>>, size: u16) -> Rc<Face> {
        let name = name.filter(|name| !name.trim().is_empty()).unwrap_or(&self.plain_font);
        let key = (name.clone(), size);
        if let Some(face) = self.faces.get(&key) {
            return face.clone();
        }
        let name = key.0.clone();
        if name.contains(|c: char| !matches!(c, ' '..='~')) {
            self.lose_all(What::Font, How::Approximated);
        }
        let face = if let Ok(number) = u8::try_from(self.list.len()) {
            let face = Rc::new(Face { number, name, size });
            self.list.push(face.clone());
            face
        } else {
            // A code can say another size than the list, but not another font.
            let known = self.list.iter().find(|face| face.name == name).unwrap_or_else(|| &self.list[0]);
            let face = Rc::new(Face { size, ..(**known).clone() });
            if face.name != name {
                self.lose_all(What::Font, How::Replaced);
            }
            face
        };
        self.faces.insert(key, face.clone());
        face
    }

    /// What characters with these properties look like. What they do not have is counted if they are to be seen.
    pub(super) fn dress(&mut self, props: &CharProps, is_shown: bool) -> Dress {
        let size = props.size.map_or(USUAL.into(), |size| size.in_units(FONT_UNIT));
        let face = self.face(props.font.as_ref(), size.clamp(60, 60_000) as u16);
        let mut attributes = 0;
        let mut on = |is_on: bool, number: u8| attributes |= u16::from(is_on) << number;
        on(props.bold == Some(true), BOLD);
        on(props.italic == Some(true), ITALIC);
        on(props.outline == Some(true), OUTLINE);
        on(props.shadow == Some(true), SHADOW);
        let strike = props.strike.unwrap_or_default();
        on(strike != Strike::None, STRIKEOUT);
        let capitals = props.capitals.unwrap_or_default();
        on(capitals == Capitals::Small, SMALL_CAPS);
        let underline = props.underline.unwrap_or_default();
        on(!matches!(underline, Underline::None | Underline::Double), UNDERLINE);
        on(underline == Underline::Double, DOUBLE_UNDERLINE);
        let position = props.position.unwrap_or_default();
        let raised = if let Position::Raised(by) = position { by } else { Length::ZERO };
        on(position == Position::Super || raised > Length::ZERO, SUPERSCRIPT);
        on(position == Position::Sub || raised < Length::ZERO, SUBSCRIPT);
        let color = match props.color.unwrap_or_default() {
            Color::Auto => Rgb::BLACK,
            Color::Rgb(rgb) => Rgb::from_bytes(rgb.to_bytes()),
        };
        let language = props.language.as_deref().map(language);
        if is_shown {
            self.count(
                [
                    size != i64::from(face.size),
                    strike == Strike::Double,
                    !matches!(
                        underline,
                        Underline::None | Underline::Single | Underline::Double | Underline::Words
                    ),
                    raised != Length::ZERO,
                ],
                How::Approximated,
            );
            self.count([capitals == Capitals::All], How::Replaced);
            self.count(
                [
                    props.hidden == Some(true),
                    props.background.is_some_and(|color| color != Color::Auto),
                    props.spacing.is_some_and(|spacing| spacing != Length::ZERO),
                ],
                How::Dropped,
            );
            match language {
                Some((None, _)) => self.lose(What::Language, How::Dropped),
                Some((_, false)) => self.lose(What::Language, How::Approximated),
                _ => {}
            }
        }
        Dress {
            face,
            color,
            language: language.and_then(|language| language.0),
            underlines: match underline {
                Underline::None => None,
                Underline::Words => Some(WORDS),
                _ => Some(ALL),
            },
            attributes,
            is_upper: capitals == Capitals::All,
        }
    }

    fn count<const N: usize>(&mut self, what: [bool; N], how: How) {
        for _ in what.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, how);
        }
    }
}

/// WordPerfect's name for a language of today, and whether it is just that and not one that is like it.
fn language(name: &str) -> (Option<[u8; 2]>, bool) {
    if let Some((code, _)) = packets::LANGUAGES.iter().find(|(_, known)| known.eq_ignore_ascii_case(name)) {
        return (Some(**code), true);
    }
    let first = |name: &str| name.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    // The usual one comes first of those with the same start.
    let usual = [(b"US", "en"), (b"FR", "fr"), (b"DE", "de"), (b"PO", "pt"), (b"NO", "nn"), (b"NO", "no")];
    let name = first(name);
    let like = usual.iter().find(|(_, start)| *start == name).map(|(code, _)| **code);
    let like = like.or_else(|| {
        packets::LANGUAGES.iter().find(|(_, known)| first(known) == name).map(|(code, _)| **code)
    });
    (like, false)
}
