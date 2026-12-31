//! How letters look: the codes for the printer, and the styles.

use std::sync::Arc;

use docmeleon_core::{Color, Length, Rgb, Unit};
use docmeleon_text::{CharProps, Font, FontFamily, Position, Underline};

/// All letters are as wide if a file says nothing else. This font has the lines of tables.
const FONT: &str = "Courier New";
/// What stands for the letters of the printer that are not as wide as each other, of which only the code is known.
const PROPORTIONAL: &str = "Times New Roman";
/// How high the lines of a style are if it does not say it, in thousandths of its size.
const FACTOR: i64 = 1200;

/// The codes for the printer that all files use alike, as bits.
pub(crate) const BOLD: u32 = bit(b'b');
pub(crate) const CONDENSED: u32 = bit(b'c');
pub(crate) const DOUBLE: u32 = bit(b'd');
pub(crate) const ELITE: u32 = bit(b'e');
pub(crate) const ITALIC: u32 = bit(b'i');
pub(crate) const ENLARGED: u32 = bit(b'l');
pub(crate) const PICA: u32 = bit(b'n');
pub(crate) const PROPORTIONAL_ON: u32 = bit(b'p');
/// It only says how well the printer has to print.
pub(crate) const QUALITY: u32 = bit(b'q');
pub(crate) const SUB: u32 = bit(b's');
pub(crate) const SUPER: u32 = bit(b't');
pub(crate) const UNDERLINE: u32 = bit(b'u');
pub(crate) const INVERSE: u32 = bit(b'v');
const KNOWN: u32 = BOLD
    | CONDENSED
    | DOUBLE
    | ELITE
    | ITALIC
    | ENLARGED
    | PICA
    | PROPORTIONAL_ON
    | QUALITY
    | SUB
    | SUPER
    | UNDERLINE
    | INVERSE;

const fn bit(letter: u8) -> u32 {
    1 << (letter - b'a')
}

/// The look and the style of a letter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    pub(crate) codes: u32,
    /// From 1 on; 0 is none.
    pub(crate) style: u8,
}

impl Look {
    /// Takes a code for the printer: most are turned off by the second one.
    pub(crate) fn take(&mut self, number: u8) {
        match 1 << number.min(25) {
            ELITE => self.codes |= ELITE,
            PICA => self.codes &= !ELITE,
            code => self.codes ^= code,
        }
    }

    pub(crate) fn has(self, codes: u32) -> bool {
        self.codes & codes != 0
    }

    /// Whether it has a code that means something only to one printer.
    pub(crate) fn is_strange(self) -> bool {
        self.has(!KNOWN)
    }

    /// Letters to an inch: 10, 12 or 17.
    pub(crate) fn pitch(self) -> usize {
        if self.has(CONDENSED) { 2 } else { usize::from(self.has(ELITE)) }
    }
}

/// How wide letters are, for each [`Look::pitch`].
pub(crate) fn width(pitch: usize) -> Length {
    // Six tenths of the size, as in all fonts of this kind.
    [Length::points(12), Length::points(10), Length::points(7)][pitch.min(2)].scaled(6, 10)
}

/// What a file says of a style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sort {
    /// From 0 on.
    pub(crate) number: u8,
    pub(crate) name: Vec<u8>,
    font: Vec<u8>,
    size: Length,
    /// Letters to an inch, in thousandths, if all are as wide.
    pitch: Option<i64>,
    pub(crate) codes: u32,
    /// How high its lines are, in thousandths of its size.
    factor: i64,
    /// Whether all that is said was understood.
    pub(crate) is_clear: bool,
}

/// Thousandths, from a number with a point.
fn thousandths(word: &str) -> Option<i64> {
    let (whole, part) = word.split_once('.').unwrap_or((word, ""));
    let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !is_number(whole) || !is_number(part) || whole.is_empty() || whole.len() > 5 {
        return None;
    }
    let part: String = part.chars().chain("000".chars()).take(3).collect();
    Some(whole.parse::<i64>().ok()? * 1000 + part.parse::<i64>().ok()?)
}

impl Sort {
    /// The style in a line such as `STYLE N "Name" "Font" 12 PS b 1.2`.
    pub(crate) fn of(line: &[u8]) -> Option<Sort> {
        let rest = line.trim_ascii().strip_prefix(b"STYLE")?.trim_ascii_start();
        let (&letter, rest) = rest.split_first()?;
        let number = letter.to_ascii_uppercase().checked_sub(b'A').filter(|&number| number < 26)?;
        let mut parts = rest.splitn(5, |&byte| byte == b'"');
        let [_, name, _, font, rest] = std::array::from_fn(|_| parts.next().unwrap_or_default());
        let words = String::from_utf8_lossy(rest).to_ascii_lowercase();
        let mut words = words.split_whitespace();
        let size = words.next().and_then(thousandths).filter(|size| (1000..=500_000).contains(size))?;
        let mut sort = Sort {
            number,
            name: name.to_vec(),
            font: font.to_vec(),
            size: Length::points(1).scaled(size, 1000),
            pitch: words.next().and_then(thousandths).filter(|pitch| (1000..=100_000).contains(pitch)),
            codes: 0,
            factor: FACTOR,
            is_clear: true,
        };
        for word in words {
            if let Some(factor) = thousandths(word).filter(|factor| (100..=10_000).contains(factor)) {
                sort.factor = factor;
            } else if word.bytes().all(|byte| byte.is_ascii_lowercase()) {
                sort.codes |= word.bytes().fold(0, |all, byte| all | bit(byte));
            } else {
                sort.is_clear = false;
            }
        }
        Some(sort)
    }

    /// From line to line.
    pub(crate) fn height(&self) -> Length {
        self.size.scaled(self.factor, 1000)
    }

    fn face(&self) -> Face {
        let name = String::from_utf8_lossy(&self.font).trim().to_owned();
        let name = if name.eq_ignore_ascii_case("courier") || name.is_empty() { FONT.into() } else { name };
        let width = self.pitch.map(|pitch| Length::points(72).scaled(1000, pitch));
        Face { name, size: self.size, width }
    }
}

/// A font as it is used.
struct Face {
    name: String,
    size: Length,
    /// How wide its letters are, if all are as wide.
    width: Option<Length>,
}

impl Face {
    /// What is added to each letter.
    fn spacing(&self, is_enlarged: bool) -> Length {
        let is_fixed = Font::by_name(&self.name).family == FontFamily::Modern;
        let own = if is_fixed { self.size.scaled(6, 10) } else { self.size.scaled(1, 2) };
        let wanted = self.width.filter(|_| is_fixed).unwrap_or(own);
        // Enlarged letters are twice as wide and not higher. No font has them: they come further apart.
        if is_enlarged { wanted.scaled(2, 1) - own } else { wanted - own }
    }
}

/// All that a look says.
pub(crate) fn props(look: Look, sort: Option<&Sort>) -> CharProps {
    let look = Look { codes: look.codes | sort.map_or(0, |sort| sort.codes), ..look };
    let on = |codes: u32| look.has(codes).then_some(true);
    let face = match sort {
        Some(sort) => sort.face(),
        None if look.has(PROPORTIONAL_ON) => {
            Face { name: PROPORTIONAL.into(), size: Length::points(12), width: None }
        }
        None => {
            let width = width(look.pitch());
            Face { name: FONT.into(), size: width.scaled(10, 6), width: Some(width) }
        }
    };
    let spacing = face.spacing(look.has(ENLARGED));
    let least = Length::new(1, Unit::per_inch(1440));
    CharProps {
        font: Some(Arc::from(&*face.name)),
        size: Some(face.size),
        bold: on(BOLD | DOUBLE),
        italic: on(ITALIC),
        underline: look.has(UNDERLINE).then_some(Underline::Single),
        position: match (look.has(SUPER), look.has(SUB)) {
            (true, _) => Some(Position::Super),
            (_, true) => Some(Position::Sub),
            _ => None,
        },
        color: look.has(INVERSE).then_some(Color::Rgb(Rgb::from_bytes([255; 3]))),
        background: look.has(INVERSE).then_some(Color::Rgb(Rgb::from_bytes([0; 3]))),
        spacing: (spacing >= least || spacing <= Length::ZERO - least).then_some(spacing),
        ..CharProps::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles() {
        let sort = Sort::of(b"STYLE T \"Univers 12B\" \"Univers\" 12 PS b 1.5").unwrap();
        assert_eq!(
            (sort.number, &*sort.name, sort.codes, sort.is_clear),
            (19, &b"Univers 12B"[..], BOLD, true)
        );
        assert_eq!(sort.height(), Length::points(18));
        let props = props(Look::default(), Some(&sort));
        assert_eq!(
            (props.font.as_deref(), props.size, props.bold),
            (Some("Univers"), Some(Length::points(12)), Some(true))
        );
        assert_eq!(props.spacing, None);
        let sort = Sort::of(b"STYLE P \"Line Printer\" \"Line Printer\" 8.5 16.67").unwrap();
        assert_eq!(sort.height(), Length::points(17).scaled(6, 10));
        let spacing = super::props(Look::default(), Some(&sort)).spacing.unwrap();
        assert_eq!(spacing.in_units(Unit::per_inch(7200)), -78);
        for no in [&b"STYLE"[..], b"STYLE 1", b"STYLE A \"a\" \"b\"", b"STYLE A \"a\" \"b\" 0 PS", b">BL on"]
        {
            assert_eq!(Sort::of(no), None);
        }
        assert!(!Sort::of(b"STYLE A \"a\" \"b\" 9 PS b?").unwrap().is_clear);
    }

    #[test]
    fn codes() {
        let mut look = Look::default();
        for code in *b"eeb" {
            look.take(code - b'a');
        }
        assert_eq!(look.codes, ELITE | BOLD);
        assert_eq!(props(look, None).size, Some(Length::points(10)));
        look.take(b'n' - b'a');
        look.take(b'b' - b'a');
        assert_eq!(look, Look::default());
        look.take(b'g' - b'a');
        assert!(look.is_strange());
        look.take(b'l' - b'a');
        assert_eq!(props(look, None).spacing, Some(width(0)));
    }
}
