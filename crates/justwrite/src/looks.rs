//! Fonts, and how letters look.

use std::sync::Arc;

use docmeleon_core::{Error, How, Length, Place, Unit, What};
use docmeleon_packing::{charset, windows_font};
use docmeleon_text::{CharProps, Underline};

use crate::file::{name, word};
use crate::objects::{NAMES, OUTLINE, Record};
use crate::outlines::{LEVEL, LEVELS};
use crate::parts::{DOCUMENT, FONTS, OBJECTS};
use crate::read::Reader;

/// Codes that say how letters look.
const BOLD: u8 = 0x22;
const ITALIC: u8 = 0x23;
const UNDERLINE: u8 = 0x24;
const FONT: u8 = 0x25;
const SIZE: u8 = 0x26;
/// These were seen, but not what they do.
const OTHERS: [u8; 5] = [0x11, 0x12, 0x27, 0x28, 0x29];

/// How long an entry of the list of fonts is, and where its character set and its name are.
const ENTRY: usize = 40;
const SET: usize = 5;
const NAME: usize = 9;
/// The character set of fonts with signs instead of letters.
const SIGNS: u8 = 2;
/// The code page of Windows for Russian, and the commonest letter in it.
const RUSSIAN: u16 = 1251;
const RUSSIAN_O: u8 = 0xee;
/// Sizes are in tenths of a point.
const TENTH: Unit = Unit::per_inch(720);
/// A size in an outline has these looks beside it.
const SIZE_BITS: u16 = 0x0fff;
const IS_BOLD: u16 = 0x1000;
const IS_ITALIC: u16 = 0x2000;

/// A font of the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Font {
    name: Option<Arc<str>>,
    /// The code page of its letters; none if it has signs.
    page: Option<u16>,
}

/// How letters look from some place on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) font: Option<u16>,
    /// In tenths of a point.
    pub(crate) size: Option<u16>,
    pub(crate) is_bold: bool,
    pub(crate) is_italic: bool,
    pub(crate) underline: u16,
    /// Which of [`OTHERS`] hold, by their bits.
    pub(crate) others: u8,
}

/// The code page for a character set of Windows.
fn code_page(set: u8) -> Option<u16> {
    Some(match set {
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => RUSSIAN,
        222 => 874,
        238 => 1250,
        255 => 850,
        _ => return None,
    })
}

impl Look {
    /// Takes a code. False if it is not about this.
    pub(crate) fn take(&mut self, code: u8, value: u16) -> bool {
        match code {
            BOLD => self.is_bold = value != 0,
            ITALIC => self.is_italic = value != 0,
            UNDERLINE => self.underline = value,
            FONT => self.font = Some(value),
            SIZE => self.size = Some(value).filter(|size| *size != 0),
            _ => match OTHERS.iter().position(|other| *other == code) {
                Some(at) if value == 0 => self.others &= !(1 << at),
                Some(at) => self.others |= 1 << at,
                None => return false,
            },
        }
        true
    }

    /// The look that a size with bits says.
    pub(crate) fn of(size: u16, font: u8) -> Look {
        Look {
            font: Some(font.into()),
            size: Some(size & SIZE_BITS).filter(|size| *size != 0),
            is_bold: size & IS_BOLD != 0,
            is_italic: size & IS_ITALIC != 0,
            ..Look::default()
        }
    }
}

impl Reader<'_> {
    /// Takes the fonts, and finds which one letters have that say none: that of most levels in the outlines, which all documents have,
    /// as few of them were ever changed.
    pub(crate) fn fonts(&mut self) -> Result<(), Error> {
        let west = self.usual_page()?;
        for (owner, _) in self.parts.owners(FONTS) {
            for number in self.parts.numbers(FONTS, owner) {
                let Some(data) = self.data((FONTS, owner, number))? else { continue };
                self.budget.memory(data.len() * 3)?;
                for entry in data.chunks(ENTRY) {
                    let bytes = name(entry, NAME, ENTRY - NAME);
                    let (name, of_name) = windows_font::name(bytes);
                    let set = entry.get(SET).copied().unwrap_or_default();
                    let has_signs = set == SIGNS || windows_font::has_signs(&name);
                    let page = code_page(set).or(of_name).unwrap_or(west);
                    self.fonts.push(Font {
                        name: (!name.is_empty()).then(|| name.into()),
                        page: (!has_signs).then_some(page),
                    });
                }
            }
        }
        let mut counts = std::collections::BTreeMap::new();
        for (owner, _) in self.parts.owners(OBJECTS) {
            for number in self.parts.numbers(OBJECTS, owner) {
                let Some(data) = self.data((OBJECTS, owner, number))? else { continue };
                self.budget.work(LEVELS)?;
                if data.first() == Some(&NAMES) {
                    self.names.get_or_insert((OBJECTS, owner, number));
                }
                if data.first() == Some(&OUTLINE) {
                    for level in data[2.min(data.len())..].as_chunks::<LEVEL>().0.iter().take(LEVELS) {
                        *counts.entry((u16::from(level[2]), word(level, 0) & SIZE_BITS)).or_insert(0) += 1;
                    }
                }
            }
        }
        let most = counts.into_iter().max_by_key(|(_, count)| *count).map(|(usual, _)| usual);
        let (font, size) = most.unwrap_or((0, 120));
        self.usual = Look { font: Some(font), size: Some(size), ..Look::default() };
        let default = &mut self.document.default_chars;
        default.font = self.fonts.get(usize::from(font)).and_then(|font| font.name.clone());
        default.size = Some(Length::new(size.into(), TENTH)).filter(|size| *size > Length::ZERO);
        Ok(())
    }

    /// The code page of the letters of fonts that are said to be for the West. In Russia people had fonts that say so but have the
    /// letters of Russia: then most letters in the file are none of ASCII, and many are what is an "o" there.
    fn usual_page(&mut self) -> Result<u16, Error> {
        let mut counts = [0usize; 3];
        for (id, _) in self.parts.owners(DOCUMENT) {
            let Some(record) = self.data((DOCUMENT, id, 1))? else { continue };
            let text = self.text(Record::of(&record).text)?;
            self.budget.work(text.letters.len())?;
            for &byte in &text.letters {
                counts[0] += usize::from(byte.is_ascii_alphabetic());
                counts[1] += usize::from(byte >= 0xc0);
                counts[2] += usize::from(byte == RUSSIAN_O);
            }
        }
        let [ascii, others, o] = counts;
        if others <= ascii || o * 20 < others {
            return Ok(charset::WINDOWS_WEST);
        }
        self.losses.add(What::Font, How::Approximated, Place::Document);
        Ok(RUSSIAN)
    }

    /// The text of these bytes in the font of a look.
    pub(crate) fn letters(&self, bytes: &[u8], look: &Look) -> String {
        let font = look.font.or(self.usual.font).and_then(|number| self.fonts.get(usize::from(number)));
        match font.map_or(Some(charset::WINDOWS_WEST), |font| font.page) {
            Some(page) => charset::decode(page, bytes).into_owned(),
            None => bytes
                .iter()
                .map(|&byte| match byte {
                    b' ' => ' ',
                    _ => char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN),
                })
                .collect(),
        }
    }

    /// How letters with this look are said, beyond the usual, and what of that is lost.
    pub(crate) fn chars(&mut self, look: &Look) -> CharProps {
        if look.font.is_some_and(|number| usize::from(number) >= self.fonts.len()) {
            self.lose(What::Font, How::Dropped);
        }
        if look.others != 0 || look.underline > 2 {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        self.props(look)
    }

    /// The same for what shows no letters.
    pub(crate) fn props(&self, look: &Look) -> CharProps {
        let mut chars = CharProps {
            bold: look.is_bold.then_some(true),
            italic: look.is_italic.then_some(true),
            underline: match look.underline {
                0 => None,
                2 => Some(Underline::Double),
                _ => Some(Underline::Single),
            },
            ..CharProps::default()
        };
        if let Some(number) = look.font.filter(|_| look.font != self.usual.font) {
            chars.font = self.fonts.get(usize::from(number)).and_then(|font| font.name.clone());
        }
        if look.size != self.usual.size {
            chars.size = look.size.map(|size| Length::new(size.into(), TENTH));
        }
        chars
    }
}
