//! How letters look.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, Length, Rgb};
use docmeleon_packing::amiga;
use docmeleon_text::{CharProps, Font, Underline};

use crate::file::{Look, byte, name, word};

/// The size of a font that does not say one.
const USUAL_SIZE: u16 = 12;
/// How the names of fonts begin that can have any size.
const OUTLINE: &str = "IF_";

/// The fonts and the colours of a file.
pub(crate) struct Looks {
    fonts: HashMap<u8, (Arc<str>, u16)>,
    colors: Vec<Rgb>,
    /// The font and the size that most letters have.
    usual: (Arc<str>, u16),
    /// What each look comes to.
    known: HashMap<Look, CharProps>,
}

impl Default for Looks {
    fn default() -> Looks {
        let usual = ("topaz".into(), USUAL_SIZE);
        Looks { fonts: HashMap::new(), colors: Vec::new(), usual, known: HashMap::new() }
    }
}

impl Looks {
    /// Takes a chunk `WFNT`: its number, its size and its name.
    pub(crate) fn add_font(&mut self, data: &[u8], budget: &mut Budget) -> Result<(), Error> {
        // Later versions have more to say of some fonts, and then the size stands behind a zero.
        let (size, letters) = match word(data, 2) {
            0 => (word(data, 4), data.get(14..)),
            size => (size, data.get(4..)),
        };
        let name = name(letters.unwrap_or_default());
        let name = name.strip_prefix(OUTLINE).unwrap_or(&name);
        if !name.is_empty() {
            budget.memory(2 * name.len() + 64)?;
            self.fonts.insert(byte(data, 0), (name.into(), size));
        }
        Ok(())
    }

    /// Takes a chunk `WKCO`: how many colours there are, and red, green and blue of each. Their names follow.
    pub(crate) fn set_colors(&mut self, data: &[u8]) {
        let count = usize::from(word(data, 0)).min(256);
        let colors = data.get(2..).unwrap_or_default().as_chunks::<3>().0;
        self.colors = colors.iter().take(count).copied().map(Rgb::from_bytes).collect();
    }

    /// The name of a font by its number, and its size.
    fn font(&self, number: u8) -> (Arc<str>, u16) {
        let (name, size) = self.fonts.get(&number).unwrap_or(&self.usual);
        (name.clone(), if *size == 0 { USUAL_SIZE } else { *size })
    }

    pub(crate) fn size(&self, number: u8) -> u16 {
        self.font(number).1.min(1000)
    }

    /// Finds what is usual, by how many letters have which font.
    pub(crate) fn settle(&mut self, counts: &HashMap<u8, usize>) {
        let mut fonts: BTreeMap<(Arc<str>, u16), usize> = BTreeMap::new();
        for (&number, count) in counts.iter().filter(|(number, _)| self.fonts.contains_key(number)) {
            *fonts.entry(self.font(number)).or_default() += count;
        }
        if let Some((usual, _)) = fonts.into_iter().max_by_key(|(_, count)| *count) {
            self.usual = usual;
        }
    }

    pub(crate) fn usual(&self) -> CharProps {
        let (name, size) = &self.usual;
        CharProps { font: Some(name.clone()), size: Some(points(*size)), ..CharProps::default() }
    }

    /// All that a look comes to.
    pub(crate) fn props(&mut self, look: Look) -> &CharProps {
        if !self.known.contains_key(&look) {
            let (font, size) = self.font(look.font);
            self.known.insert(look, self.of(font, size, look.style, look.color));
        }
        &self.known[&look]
    }

    pub(crate) fn of(&self, font: Arc<str>, size: u16, style: u8, color: u8) -> CharProps {
        let on = |bit: u8| (style & bit != 0).then_some(true);
        CharProps {
            font: Some(font),
            size: Some(points(size)),
            bold: on(amiga::BOLD),
            italic: on(amiga::ITALIC),
            underline: on(amiga::UNDERLINED).map(|_| Underline::Single),
            color: self.color(color.into()).filter(|color| *color != BLACK).map(Color::Rgb),
            ..CharProps::default()
        }
    }

    /// The colour with a number.
    pub(crate) fn color(&self, number: u32) -> Option<Rgb> {
        self.colors.get(number as usize).copied()
    }

    /// What is known of the fonts.
    pub(crate) fn known_fonts(&self) -> Vec<Font> {
        let mut names: Vec<&Arc<str>> = self.fonts.values().map(|(name, _)| name).collect();
        names.sort();
        names.dedup();
        let known = names.into_iter().filter_map(|name| {
            let known = amiga::font(name)?;
            let other = Some(known.like.into());
            Some(Font {
                name: name.clone(),
                other,
                is_fixed: Some(known.is_fixed),
                ..Font::by_name(known.like)
            })
        });
        known.collect()
    }
}

/// The colour of text that has none.
const BLACK: Rgb = Rgb::from_bytes([0; 3]);

fn points(size: u16) -> Length {
    Length::points(i64::from(size.clamp(1, 1000)))
}
