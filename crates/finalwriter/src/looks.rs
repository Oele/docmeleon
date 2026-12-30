//! How letters look.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, Length, Rgb};
use docmeleon_packing::amiga;
use docmeleon_text::{CharProps, Font, Position, Underline};

use crate::file::{Look, name, word};

/// The bits of a style.
const UNDERLINED: u8 = 1;
const TWICE_UNDERLINED: u8 = 2;
const BOLD: u8 = 0x10;
const ITALIC: u8 = 0x20;
const KNOWN: u8 = UNDERLINED | TWICE_UNDERLINED | BOLD | ITALIC;
/// The bit beside them of letters that are raised.
const SUPER: u8 = 2;
/// The size of letters that do not say one.
const USUAL_SIZE: u16 = 12;
/// How long a colour is, with its name.
const COLOR: usize = 20;
/// Where in a chunk `FDTA` the number of the font is.
const NUMBER: usize = 46;

/// The faces that a font can have, as the names of files say them, and whether they are bold and slanted.
const FACES: [(&str, bool, bool); 10] = [
    ("bolditalic", true, true),
    ("boldoblique", true, true),
    ("bold", true, false),
    ("italic", false, true),
    ("oblique", false, true),
    ("regular", false, false),
    ("roman", false, false),
    ("bi", true, true),
    ("b", true, false),
    ("i", false, true),
];

/// A font, of which the file name says the face as well.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Face {
    pub(crate) name: Arc<str>,
    pub(crate) is_bold: bool,
    pub(crate) is_italic: bool,
}

impl Face {
    /// From the name of a file, such as `SoftSans_Bold` or `Times.pfb`.
    pub(crate) fn of(file: &str) -> Face {
        let ending = file.len().checked_sub(4).and_then(|at| file.split_at_checked(at));
        let file =
            ending.filter(|(_, end)| end.eq_ignore_ascii_case(".pfb")).map_or(file, |(start, _)| start);
        let face = file.rsplit_once(['_', '-']).and_then(|(start, end)| {
            let (_, bold, italic) = FACES.into_iter().find(|(face, ..)| face.eq_ignore_ascii_case(end))?;
            (!start.is_empty()).then_some((start, bold, italic))
        });
        let (name, is_bold, is_italic) = face.unwrap_or((file, false, false));
        Face { name: name.into(), is_bold, is_italic }
    }
}

/// The fonts and the colours of a file.
pub(crate) struct Looks {
    fonts: HashMap<u16, Face>,
    colors: Vec<Rgb>,
    /// The font and the size that most letters have.
    usual: (Arc<str>, u16),
    /// What each look comes to beyond that.
    known: HashMap<Look, CharProps>,
}

impl Default for Looks {
    fn default() -> Looks {
        let usual = ("SoftSans".into(), USUAL_SIZE);
        Looks { fonts: HashMap::new(), colors: Vec::new(), usual, known: HashMap::new() }
    }
}

impl Looks {
    /// Takes a chunk `FDTA`: the name of a font and its number.
    pub(crate) fn add_font(&mut self, data: &[u8], budget: &mut Budget) -> Result<(), Error> {
        let name = name(data.get(..NUMBER).unwrap_or(data), 0);
        if !name.is_empty() {
            budget.memory(2 * name.len() + 64)?;
            self.fonts.insert(word(data, NUMBER), Face::of(&name));
        }
        Ok(())
    }

    /// Takes a chunk `SWCL`.
    pub(crate) fn set_colors(&mut self, data: &[u8]) {
        // No more than a number of one byte can say.
        let colors = data.as_chunks::<COLOR>().0.iter().take(256);
        self.colors = colors.map(|color| Rgb::from_bytes([color[1], color[2], color[3]])).collect();
    }

    fn font(&self, number: u16) -> Face {
        let usual = || Face { name: self.usual.0.clone(), is_bold: false, is_italic: false };
        self.fonts.get(&number).cloned().unwrap_or_else(usual)
    }

    /// Finds what is usual, by how many letters have which look.
    pub(crate) fn settle(&mut self, counts: &HashMap<Look, usize>) {
        let mut fonts: BTreeMap<(Arc<str>, u16), usize> = BTreeMap::new();
        for (look, count) in counts {
            if let Some(face) = self.fonts.get(&look.font) {
                *fonts.entry((face.name.clone(), size(look.size))).or_default() += count;
            }
        }
        if let Some((usual, _)) = fonts.into_iter().max_by_key(|(_, count)| *count) {
            self.usual = usual;
        }
    }

    pub(crate) fn usual(&self) -> CharProps {
        let (name, size) = &self.usual;
        CharProps { font: Some(name.clone()), size: Some(points(*size)), ..CharProps::default() }
    }

    /// The usual ones, with all that they are not.
    pub(crate) fn plain(&self) -> CharProps {
        CharProps {
            bold: Some(false),
            italic: Some(false),
            underline: Some(Underline::None),
            position: Some(Position::Normal),
            color: Some(Color::Auto),
            ..self.usual()
        }
    }

    /// What a look comes to, and whether it has something that a document cannot say.
    pub(crate) fn props(&mut self, look: Look) -> (&CharProps, bool) {
        let has_more = look.style & !KNOWN != 0
            || look.more & !SUPER != 0
            || !matches!(look.width, 0 | 100)
            || look.color > 0 && usize::from(look.color) >= self.colors.len();
        if !self.known.contains_key(&look) {
            let props = self.of(&self.font(look.font), look.size, look);
            self.known.insert(look, props);
        }
        (&self.known[&look], has_more)
    }

    /// What letters of a font are like, beyond what is usual.
    pub(crate) fn of(&self, face: &Face, own: u16, look: Look) -> CharProps {
        let on = |is_on: bool| is_on.then_some(true);
        let has = |bit: u8| look.style & bit != 0;
        CharProps {
            font: (face.name != self.usual.0).then(|| face.name.clone()),
            size: (size(own) != self.usual.1).then(|| points(size(own))),
            bold: on(face.is_bold || has(BOLD)),
            italic: on(face.is_italic || has(ITALIC)),
            underline: if has(TWICE_UNDERLINED) {
                Some(Underline::Double)
            } else {
                has(UNDERLINED).then_some(Underline::Single)
            },
            position: match look.raised {
                _ if look.more & SUPER != 0 => Some(Position::Super),
                0 => None,
                raised => Some(Position::Raised(Length::points(raised.into()))),
            },
            // The first one is black.
            color: Some(look.color)
                .filter(|&number| number > 0)
                .and_then(|number| self.colors.get(usize::from(number)))
                .map(|color| Color::Rgb(*color)),
            ..CharProps::default()
        }
    }

    /// What is known of the fonts.
    pub(crate) fn known_fonts(&self) -> Vec<Font> {
        let mut names: Vec<&Arc<str>> = self.fonts.values().map(|face| &face.name).collect();
        names.sort();
        names.dedup();
        let known = names.into_iter().filter_map(|name| {
            let known = amiga::font(name)?;
            let like = Font::by_name(known.like);
            let other = Some(known.like.into());
            Some(Font { name: name.clone(), other, is_fixed: Some(known.is_fixed), ..like })
        });
        known.collect()
    }
}

/// The bytes of a style and of a paragraph say 0 where nothing was set.
fn size(size: u16) -> u16 {
    if size == 0 { USUAL_SIZE } else { size.min(1000) }
}

fn points(size: u16) -> Length {
    Length::points(size.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_by_name() {
        let of = |file: &str| {
            let face = Face::of(file);
            (face.name.to_string(), face.is_bold, face.is_italic)
        };
        assert_eq!(of("SoftSans"), ("SoftSans".into(), false, false));
        assert_eq!(of("SoftSerif_BoldItalic"), ("SoftSerif".into(), true, true));
        assert_eq!(of("CENTURY-BOLD.PFB"), ("CENTURY".into(), true, false));
        assert_eq!(of("times_italic"), ("times".into(), false, true));
        assert_eq!(of("Commercial_Script.pfb"), ("Commercial_Script".into(), false, false));
        assert_eq!(of("_Bold"), ("_Bold".into(), false, false));
        assert_eq!(of("\u{e9}.pfb"), ("\u{e9}".into(), false, false));
        assert_eq!(of(".pfb"), (String::new(), false, false));
    }
}
