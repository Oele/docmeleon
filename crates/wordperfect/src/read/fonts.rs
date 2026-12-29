//! Which font a code means.

use std::sync::Arc;

use docmeleon_text::FontFamily;

use crate::build::state::{BaseFont, family};
use crate::file::{Parts, Version};
use crate::looks::family_of_shape;
use crate::packets::{Font, PRINTER, PROPORTIONAL};

/// The size if a file says none: 12 points, in 3600ths of an inch.
const USUAL: u16 = 600;

/// Where the initial font is in the packet of the printer: how it looks, and its size.
const LOOK: usize = 50;
const SIZE: usize = 87;

pub(super) struct Fonts<'p> {
    list: Vec<Font<'p>>,
    /// The names of their families.
    names: Vec<Arc<str>>,
    version: Version,
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// The size of a font whose letters are all as wide: that of Courier with letters of this width, so that a line is as long as
/// it was and columns stay below each other. What its printer called its size was another thing: "Courier 10 pitch" had 10
/// points, or 12.
fn sized(size: u16, width: u16, flags: u8) -> u16 {
    let as_wide = width.saturating_mul(5);
    let is_likely = as_wide >= size / 2 && as_wide / 2 <= size;
    // A width is a whole number, so the size may be a little more.
    let is_other = as_wide.abs_diff(size) >= 5;
    if flags & PROPORTIONAL == 0 && is_likely && is_other { as_wide } else { size }
}

/// Names of printers for letters that are all as wide, but now names of quite other fonts, or of none.
const TYPED: [&str; 9] = ["", "Roman", "Sans Serif", "Draft", "Pica", "Elite", "NLQ", "LQ", "CPI"];

impl<'p> Fonts<'p> {
    pub(super) fn new(parts: &'p Parts<'_>, version: Version) -> Fonts<'p> {
        let mut list = parts.fonts(version);
        let mut names = Vec::new();
        for font in &mut list {
            font.size = sized(font.size, font.width, font.flags);
            let name = family(&String::from_utf8_lossy(font.name));
            let last = name.rsplit(' ').next().unwrap_or_default();
            let is_typed = font.flags & PROPORTIONAL == 0
                && TYPED
                    .iter()
                    .any(|typed| typed.eq_ignore_ascii_case(&name) || typed.eq_ignore_ascii_case(last));
            names.push(if is_typed { Arc::from("Courier") } else { name });
        }
        Fonts { list, names, version }
    }

    /// The font that a text has until a code gives another.
    pub(super) fn initial(&self, parts: &Parts<'_>) -> BaseFont {
        let printer = parts.packet(PRINTER).unwrap_or_default();
        if let Some(first) = self.list.first().filter(|font| !font.name.is_empty() && font.size > 0) {
            return BaseFont::of_list(first, first.size, &self.list, self.names[0].clone());
        }
        let size = word(printer, SIZE).filter(|&size| self.version == Version::V51 && size > 0);
        let cell = word(printer, LOOK).filter(|&cell| cell > 0);
        let flags = printer.get(LOOK + 15).copied().unwrap_or(0);
        let size = sized(size.or(cell).unwrap_or(USUAL), word(printer, LOOK + 2).unwrap_or(0), flags);
        BaseFont::new(self.of_family(printer.get(LOOK + 16)), size, flags)
    }

    /// The font of a code, by its data.
    pub(super) fn of_code(&self, data: &[u8]) -> Option<BaseFont> {
        let (number, check) = (usize::from(*data.get(25)?), word(data, 26)?);
        let width = word(data, 3)?;
        let said = word(data, 28).filter(|&size| size > 0);
        // The number is that of a font in the list of the printer that the document was last made for; another list may have
        // come in its place.
        if let Some(font) = self.list.get(number).filter(|font| font.check == check && !font.name.is_empty())
        {
            let size = said.map_or(font.size, |size| sized(size, width, font.flags));
            return Some(BaseFont::of_list(font, size, &self.list, self.names[number].clone()));
        }
        let size = said.or_else(|| word(data, 1)).filter(|&size| size > 0);
        let size = sized(size.unwrap_or(USUAL), width, data[16]);
        Some(BaseFont::new(self.of_family(data.get(17)), size, data[16]))
    }

    /// The family of the font with this name.
    pub(super) fn family(&self, name: Option<&Arc<str>>) -> FontFamily {
        let at = self.names.iter().position(|own| Some(own) == name);
        let of = |font: &Font<'_>| family_of_shape(font.shape, font.flags & PROPORTIONAL == 0);
        at.map_or(FontFamily::Unknown, |at| of(&self.list[at]))
    }

    /// The name of a font with this number for its family.
    fn of_family(&self, number: Option<&u8>) -> Option<Arc<str>> {
        let at = self.list.iter().position(|font| Some(&font.family) == number && !font.name.is_empty())?;
        Some(self.names[at].clone())
    }
}
