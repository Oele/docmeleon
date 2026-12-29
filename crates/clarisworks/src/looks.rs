//! How characters and paragraphs look, and the styles that they have since version 4.

use docmeleon_core::{Budget, Error};

use crate::bytes::{Items, signed, sized, word};
use crate::file::Version;

/// How characters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    /// The font: its number on the Macintosh, or since version 4 which one it is of [`Styles::fonts`].
    pub font: u16,
    /// Bits: bold, italic, underlined, outlined, shadowed, condensed, extended, struck out, superscript, subscript, superior,
    /// inferior, and the fourteenth for a double underline.
    pub style: u16,
    /// The size in points.
    pub size: u8,
    /// The number of the colour.
    pub color: u8,
}

impl Look {
    /// Takes the six bytes of a look.
    pub(crate) fn of(data: &[u8]) -> Option<Look> {
        let (font, style) = (word(data, 0)?, word(data, 2)?);
        Some(Look { font, style, size: *data.get(4)?, color: *data.get(5)? })
    }
}

/// Where the lines of a paragraph are. Its places are in points.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ruler {
    /// What of it a style says, in bits: the room between lines, the alignment, the first line, the left side, the right side, the room
    /// above, the room below, and the tabs.
    pub says: u16,
    /// The alignment in the highest bits, and below them the room between lines.
    pub flags: u16,
    /// Where the first line starts, from the left side of the others.
    pub first: i16,
    /// Where the lines start, from the edge of the text.
    pub left: i16,
    /// How far from the edge they end.
    pub right: i16,
    /// The room above: a number, and the unit that it is shown in.
    pub above: u16,
    /// The room below.
    pub below: u16,
    /// The tabs.
    pub tabs: Vec<Tab>,
}

/// A tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Tab {
    /// Where it is, in points from the edge of the text.
    pub at: i16,
    /// What it does with the text, and with what the room before it is filled.
    pub kind: u8,
    /// The character that text is put under each other by.
    pub on: u8,
}

/// The most tabs that a ruler has room for.
const TABS: usize = 20;

impl Ruler {
    pub(crate) fn of(item: &[u8], version: Version) -> Option<Ruler> {
        // From where the flags are on, all have the same order.
        let (says, at) = match version {
            Version::One | Version::Two => (0, 2),
            _ => (word(item, 6)?, 14),
        };
        let [first, left, right] = [2, 4, 6].map(|n| signed(item, at + n));
        let (room, tabs) = match version {
            Version::One => ([Some(0); 2], at + 8),
            _ => ([8, 10].map(|n| word(item, at + n)), at + 12),
        };
        let count = usize::from(word(item, tabs)?).min(TABS);
        let tabs = item.get(tabs + 2..)?.as_chunks::<4>().0.iter().take(count);
        Some(Ruler {
            says,
            flags: word(item, at)?,
            first: first?,
            left: left?,
            right: right?,
            above: room[0]?,
            below: room[1]?,
            tabs: tabs
                .map(|tab| Tab { at: i16::from_be_bytes([tab[0], tab[1]]), kind: tab[2], on: tab[3] })
                .collect(),
        })
    }
}

/// A font that a file has the name of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Font {
    /// Its number on the Macintosh where the file was made.
    pub number: u16,
    /// Its name, in the letters of its script.
    pub name: Vec<u8>,
}

impl Font {
    /// Takes the items of a list of fonts.
    pub(crate) fn all(list: &Items<'_>, budget: &mut Budget) -> Result<Vec<Font>, Error> {
        let mut fonts = Vec::new();
        for item in list.iter() {
            budget.memory(size_of::<Font>() + item.len())?;
            // Those of the first versions have their number twice. The name has its length before it.
            let at = if item.len() == FONT_WITH_NAME { 8 } else { 4 };
            fonts.push(Font { number: word(item, 0).unwrap_or(0), name: pascal(item, at).to_vec() });
        }
        Ok(fonts)
    }
}

/// How long the item of a font is in versions 1 and 2.
const FONT_WITH_NAME: usize = 72;

/// A text with its length in the byte before it.
pub(crate) fn pascal(data: &[u8], at: usize) -> &[u8] {
    let rest = data.get(at..).unwrap_or_default();
    let Some((&len, rest)) = rest.split_first() else { return &[] };
    &rest[..usize::from(len).min(rest.len())]
}

/// The styles of a file, and with them how all its paragraphs look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Styles {
    /// Which of the styles a paragraph has, by the number that it says.
    pub places: Vec<u16>,
    /// The styles. Most have no name: they are how some paragraph looks.
    pub styles: Vec<Style>,
    /// How characters look in a style, each with what of it the style says, in bits: the font, the bits, the size, the colour, and then
    /// each of the bits by itself.
    pub looks: Vec<(Look, u32)>,
    /// How paragraphs look.
    pub rulers: Vec<Ruler>,
    /// The fonts.
    pub fonts: Vec<Font>,
}

/// A style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// Its name, if it is one that is chosen from a list.
    pub name: Option<Vec<u8>>,
    /// The style that it says something beyond.
    pub parent: Option<u16>,
    /// Which one it has of [`Styles::looks`].
    pub look: u16,
    /// Which one it has of [`Styles::rulers`].
    pub ruler: u16,
}

/// The most lists that the styles have, in any version.
const LISTS: usize = 24;

impl Styles {
    /// Takes the lists that come after the name of the part.
    pub(crate) fn of(data: &[u8], version: Version, budget: &mut Budget) -> Result<Styles, Error> {
        let mut styles = Styles::default();
        // Later versions say first how long all of it is.
        let mut at = if version == Version::Four { 0 } else { 8 };
        let mut names: Vec<&[u8]> = Vec::new();
        let mut name_of: Vec<u16> = Vec::new();
        for _ in 0..LISTS {
            let Some((list, next)) = sized(data, at) else { break };
            at = next;
            budget.work(1 + list.len() / 16)?;
            // A list without items may have nothing at all.
            let Some(list) = Items::of(list) else { continue };
            // One for each item of at least this many bytes.
            let count = |size: usize| if list.size() < size { 0 } else { list.iter().count() };
            match list.extra.get(..4) {
                Some(b"STYL") => {
                    budget.memory(count(28) * (size_of::<Style>() + 2))?;
                    for item in list.iter().take(count(28)) {
                        let at = |n: usize| word(item, 2 * n).unwrap_or(NONE);
                        let parent = Some(at(8)).filter(|&parent| parent != NONE);
                        styles.styles.push(Style { name: None, parent, look: at(9), ruler: at(12) });
                        name_of.push(at(item.len() / 2 - 1));
                    }
                }
                Some(b"CHAR") => {
                    budget.memory(count(20) * size_of::<(Look, u32)>())?;
                    let looks = list.iter().take(count(20)).filter_map(|item| {
                        let says = u32::from(word(item, 6)?) << 16 | u32::from(word(item, 8)?);
                        Some((Look::of(&item[14..])?, says))
                    });
                    styles.looks.extend(looks);
                }
                Some(b"RULR") => {
                    budget.memory(count(28) * (size_of::<Ruler>() + TABS * size_of::<Tab>()))?;
                    let rulers = list.iter().take(count(28));
                    styles.rulers.extend(rulers.map(|item| Ruler::of(item, version).unwrap_or_default()));
                }
                Some(b"LKUP") => {
                    budget.memory(2 * count(2))?;
                    styles.places.extend(list.iter().filter_map(|item| word(item, 0)));
                }
                Some(b"NAME") => {
                    budget.memory(count(3) * size_of::<&[u8]>())?;
                    names.extend(list.iter().map(|item| pascal(item, 2)));
                }
                Some(b"FNTM") => {
                    styles.fonts = Font::all(&list, budget)?;
                    break;
                }
                _ => {}
            }
        }
        for (style, name) in styles.styles.iter_mut().zip(name_of) {
            style.name = names.get(usize::from(name)).map(|name| name.to_vec());
        }
        Ok(styles)
    }
}

/// What stands where there is none.
const NONE: u16 = 0xffff;
