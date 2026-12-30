//! How letters look.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, Length, Rgb};
use docmeleon_packing::amiga;
use docmeleon_text::{CharProps, Font, Position, Underline};

use crate::file::{Look, byte, word};

/// The size of a font that does not say one.
const USUAL_SIZE: u16 = 12;
/// The colours of a file that does not name any, by the numbers that terminals have for them from 30 on.
const COLORS: [u8; 8] = [37, 34, 36, 32, 33, 35, 30, 31];
const FIRST_COLOR: u8 = 30;

/// The fonts and the colours of a file.
pub(crate) struct Looks {
    fonts: HashMap<u8, (Arc<str>, u16)>,
    colors: [u8; 8],
    /// The font and the size that most letters have.
    usual: (Arc<str>, u16),
    /// What each look comes to beyond that.
    known: HashMap<Look, CharProps>,
}

impl Default for Looks {
    fn default() -> Looks {
        let usual = ("topaz".into(), USUAL_SIZE);
        Looks { fonts: HashMap::new(), colors: COLORS, usual, known: HashMap::new() }
    }
}

impl Looks {
    /// Takes a chunk `FONT`: its number, its size and its name.
    pub(crate) fn add_font(&mut self, data: &[u8], budget: &mut Budget) -> Result<(), Error> {
        let name = data.get(4..).unwrap_or_default();
        let name = &name[..name.iter().position(|&byte| byte == 0).unwrap_or(name.len())];
        if !name.is_empty() {
            budget.memory(2 * name.len() + 64)?;
            let name: String = name.iter().copied().map(char::from).collect();
            self.fonts.insert(byte(data, 0), (name.into(), word(data, 2)));
        }
        Ok(())
    }

    /// Takes a chunk `COLR`.
    pub(crate) fn set_colors(&mut self, data: &[u8]) {
        if let Some(colors) = data.first_chunk() {
            self.colors = *colors;
        }
    }

    fn font(&self, look: Look) -> (Arc<str>, u16) {
        let (name, size) = self.fonts.get(&look.font).cloned().unwrap_or_else(|| self.usual.clone());
        let size = [size, look.size.into(), USUAL_SIZE].into_iter().find(|&size| size > 0);
        (name, size.unwrap_or(USUAL_SIZE))
    }

    /// Finds what is usual, by how many letters have which look.
    pub(crate) fn settle(&mut self, counts: &HashMap<Look, usize>) {
        let mut fonts: BTreeMap<(Arc<str>, u16), usize> = BTreeMap::new();
        for (&look, count) in counts.iter().filter(|(look, _)| self.fonts.contains_key(&look.font)) {
            *fonts.entry(self.font(look)).or_default() += count;
        }
        if let Some((usual, _)) = fonts.into_iter().max_by_key(|(_, count)| *count) {
            self.usual = usual;
        }
    }

    pub(crate) fn usual(&self) -> CharProps {
        let (name, size) = &self.usual;
        CharProps { font: Some(name.clone()), size: Some(points(*size)), ..CharProps::default() }
    }

    /// What a look comes to, and whether it has something that a document cannot say.
    pub(crate) fn props(&mut self, look: Look) -> (&CharProps, bool) {
        let is_extended = look.style & amiga::EXTENDED != 0;
        if !self.known.contains_key(&look) {
            self.known.insert(look, self.of(look));
        }
        (&self.known[&look], is_extended)
    }

    fn of(&self, look: Look) -> CharProps {
        let (font, size) = self.font(look);
        let on = |bit: u8| (look.style & bit != 0).then_some(true);
        CharProps {
            font: (font != self.usual.0).then_some(font),
            size: (size != self.usual.1).then(|| points(size)),
            bold: on(amiga::BOLD),
            italic: on(amiga::ITALIC),
            underline: on(amiga::UNDERLINED).map(|_| Underline::Single),
            position: match look.raised {
                1 => Some(Position::Super),
                2 => Some(Position::Sub),
                _ => None,
            },
            color: self.color(look.color).map(Color::Rgb),
            ..CharProps::default()
        }
    }

    /// The colour with a number, unless it is black.
    fn color(&self, number: u8) -> Option<Rgb> {
        let color = parts(*self.colors.get(usize::from(number))?);
        (color != [0; 3]).then(|| Rgb::from_bytes(color))
    }

    /// The colours with all numbers, for pictures.
    pub(crate) fn all_colors(&self) -> [[u8; 3]; 8] {
        self.colors.map(parts)
    }

    /// What is known of the fonts.
    pub(crate) fn known_fonts(&self) -> Vec<Font> {
        let mut names: Vec<&Arc<str>> = self.fonts.values().map(|(name, _)| name).collect();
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

fn points(size: u16) -> Length {
    Length::points(i64::from(size.min(1000)))
}

/// Red, green and blue of a colour, that are a bit each. One that is not known is black.
fn parts(color: u8) -> [u8; 3] {
    let color = color.checked_sub(FIRST_COLOR).filter(|color| *color < 8).unwrap_or(0);
    [1, 2, 4].map(|bit| if color & bit != 0 { 255 } else { 0 })
}
