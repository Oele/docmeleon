//! How letters and paragraphs look: rows of numbers, more of them in each later version.

use docmeleon_core::{Budget, Color, Error, Length, Rgb, Unit};
use docmeleon_packing::{charset, mac_font, windows_font};
use docmeleon_text::{
    Alignment, Capitals, LineSpacing, Lines, ParaProps, Position, Strike, TabKind, TabLeader, TabStop,
    Underline,
};

use crate::file::Value;

/// One in the numbers that have a fraction.
const ONE: i64 = 0x1_0000;
/// The letters of a Japanese Macintosh.
const MAC_JAPANESE: u16 = 10_001;
/// Room for a font's name.
const NAME: usize = 64;

/// How letters look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    /// The number of its font in the file.
    pub(crate) font: usize,
    /// The size, in points of 65,536 parts.
    pub(crate) size: i64,
    /// Red, green and blue, of 65,535 parts each: of the letters, and behind them.
    pub(crate) color: [i64; 3],
    pub(crate) back: [i64; 3],
    /// Room between letters beyond their own, in points of 65,536 parts.
    pub(crate) extra: i64,
    /// Which thing stands here in place of the text.
    pub(crate) object: Option<i64>,
    /// Bold, italic and so on, each by its place.
    pub(crate) effects: [i64; EFFECTS],
}

/// The effects of a look, by their place.
pub(crate) const BOLD: usize = 0;
pub(crate) const ITALIC: usize = 1;
const UNDERLINE: usize = 2;
pub(crate) const OUTLINE: usize = 3;
pub(crate) const SHADOW: usize = 4;
const CONDENSED: usize = 5;
const EXTENDED: usize = 6;
const DOUBLE_UNDERLINE: usize = 7;
const WORD_UNDERLINE: usize = 8;
const DOTTED_UNDERLINE: usize = 9;
pub(crate) const HIDDEN: usize = 10;
const STRIKEOUT: usize = 11;
const SUPERSCRIPT: usize = 12;
const SUBSCRIPT: usize = 13;
const ALL_CAPITALS: usize = 15;
pub(crate) const ALL_SMALL: usize = 16;
const SMALL_CAPITALS: usize = 17;
pub(crate) const OVERLINE: usize = 18;
const EFFECTS: usize = 19;

/// The looks of a text, by their number.
pub(crate) fn looks(version: u32, values: &[Value<'_>], count: usize) -> Vec<Look> {
    // The first versions had a number less before the size, or before the effects.
    let (size, effects) = match version {
        ..0x1_000e => (20, 41),
        0x1_000e..0x1_0010 => (19, 39),
        _ => (19, 40),
    };
    // There is one number too many at the end of most.
    let Some(each) = values.len().checked_div(count).filter(|&each| each >= effects + EFFECTS) else {
        return Vec::new();
    };
    let look = |values: &[Value<'_>]| {
        let at = |at: usize| values[at].number();
        Look {
            font: at(1).try_into().unwrap_or(0),
            size: at(size),
            color: [10, 11, 12].map(at),
            back: [14, 15, 16].map(at),
            extra: at(24),
            object: (at(2) != 0 && effects == 40).then(|| at(39)),
            effects: std::array::from_fn(|effect| at(effects + effect)),
        }
    };
    values.chunks_exact(each).take(count).map(look).collect()
}

impl Look {
    pub(crate) fn has(&self, effect: usize) -> bool {
        self.effects[effect] != 0
    }

    pub(crate) fn size(&self) -> Option<Length> {
        // In twentieths of a point.
        (ONE..=1638 * ONE).contains(&self.size).then(|| Length::twips((self.size * 20 + ONE / 2) / ONE))
    }

    pub(crate) fn underline(&self) -> Option<Underline> {
        [
            (DOUBLE_UNDERLINE, Underline::Double),
            (DOTTED_UNDERLINE, Underline::Dotted),
            (WORD_UNDERLINE, Underline::Words),
            (UNDERLINE, Underline::Single),
        ]
        .into_iter()
        .find_map(|(effect, kind)| self.has(effect).then_some(kind))
    }

    /// How many ways of underlining it has.
    pub(crate) fn underlines(&self) -> usize {
        [DOUBLE_UNDERLINE, DOTTED_UNDERLINE, WORD_UNDERLINE, UNDERLINE]
            .into_iter()
            .filter(|&at| self.has(at))
            .count()
    }

    pub(crate) fn strike(&self) -> Option<Strike> {
        self.has(STRIKEOUT).then_some(Strike::Single)
    }

    pub(crate) fn capitals(&self) -> Option<Capitals> {
        match () {
            () if self.has(ALL_CAPITALS) => Some(Capitals::All),
            () if self.has(SMALL_CAPITALS) => Some(Capitals::Small),
            () => None,
        }
    }

    /// Letters are moved by so many hundredths of their size, and stay as large.
    pub(crate) fn position(&self) -> Option<Position> {
        let hundredths = (self.effects[SUPERSCRIPT] - self.effects[SUBSCRIPT]).clamp(-100, 100);
        let size = self.size().unwrap_or(Length::points(12));
        (hundredths != 0).then(|| Position::Raised(size.scaled(hundredths, 100)))
    }

    /// Condensed and extended letters are a point closer or wider, as the Macintosh does it.
    pub(crate) fn spacing(&self) -> Option<Length> {
        let points = i64::from(self.has(EXTENDED)) - i64::from(self.has(CONDENSED));
        (points != 0).then(|| Length::points(points))
    }
}

/// A color, if it is not the one that is there without saying so.
pub(crate) fn color(parts: [i64; 3], usual: i64) -> Option<Color> {
    let [red, green, blue] = parts.map(|part| part.clamp(0, 0xffff) as u16);
    (parts != [usual; 3]).then_some(Color::Rgb(Rgb { red, green, blue }))
}

/// How a paragraph stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Format {
    alignment: i64,
    left: i64,
    right: i64,
    first: i64,
    /// From line to line, in lines of 65,536 parts.
    spacing: i64,
    /// More room between lines.
    pub(crate) extra: i64,
    /// Tab stops: the kind, the place and what fills the room before it.
    tabs: Vec<[i64; 3]>,
    /// From one of the other stops to the next.
    pub(crate) tab: i64,
    /// Whether the version is one of which these numbers are known.
    is_known: bool,
}

/// The formats of paragraphs, by their number; none if they are not as they are in the version.
pub(crate) fn formats(
    version: u32,
    values: &[Value<'_>],
    count: usize,
    budget: &mut Budget,
) -> Result<Option<Vec<Format>>, Error> {
    // How many numbers there are before the tab stops, and after them.
    let (before, after) = match version {
        ..0x1_000e => (27, 1),
        0x1_000e..0x1_0010 => (28, 2),
        0x1_0010..0x1_0014 => (29, 6),
        // These have a name of a style too.
        0x1_0014..0x1_001a => (29, 10),
        0x1_001a..0x2_0000 => (57, 10),
        0x2_0000..0x3_0000 => (29, 6),
        0x3_0000..0x4_0000 => (29, 21),
        _ => (29, 24),
    };
    let mut formats = Vec::new();
    let mut rest = values;
    for _ in 0..count {
        let numbers = |values: &[Value<'_>], at: usize| values.get(at).map_or(0, |value| value.number());
        let Some((head, tail)) = rest.split_at_checked(before) else { return Ok(None) };
        let Ok(stops) = usize::try_from(numbers(tail, 0)) else { return Ok(None) };
        let Some(tabs) = tail.get(1..).and_then(|tail| tail.get(..stops.checked_mul(4)?)) else {
            return Ok(None);
        };
        let behind = &tail[1 + tabs.len()..];
        budget.memory(size_of::<Format>() + tabs.len() * size_of::<i64>())?;
        let at = |at: usize| numbers(head, at);
        formats.push(Format {
            alignment: at(0),
            left: at(3),
            right: at(4),
            first: at(5),
            spacing: if before == 29 { at(6) } else { 0 },
            extra: if before == 29 { at(7) } else { 0 },
            tabs: tabs.as_chunks::<4>().0.iter().map(|tab| [0, 1, 2].map(|at| numbers(tab, at))).collect(),
            tab: numbers(behind, 0),
            is_known: before != 27 && before != 28,
        });
        // The last one may be cut short.
        rest = behind.get(after..).unwrap_or_default();
    }
    Ok(Some(formats))
}

impl Format {
    /// Whether it says something that a document does not have.
    pub(crate) fn has_more(&self) -> bool {
        self.extra != 0
    }

    pub(crate) fn props(&self, dots: i64) -> ParaProps {
        // No paper is wider than this many dots.
        let length = |number: i64| Length::new(number.clamp(-30_000, 30_000), Unit::per_inch(dots as u32));
        let some = |number: i64| (number != 0 && self.is_known).then(|| length(number));
        let mut tabs = self
            .tabs
            .iter()
            .filter(|tab| tab[1] > 0)
            .map(|&[kind, place, leader]| TabStop {
                position: length(place),
                kind: match kind {
                    2 => TabKind::Center,
                    3 => TabKind::Right,
                    4 => TabKind::Decimal,
                    _ => TabKind::Left,
                },
                leader: match u8::try_from(leader) {
                    Ok(b'.') => TabLeader::Dots,
                    Ok(b'-') => TabLeader::Hyphens,
                    Ok(b'_') => TabLeader::Line,
                    _ => TabLeader::None,
                },
            })
            .collect::<Vec<_>>();
        tabs.sort_by_key(|tab| tab.position);
        tabs.dedup_by_key(|tab| tab.position);
        // The first line hangs out as far as the paragraph is in, at most.
        let first = self.first.max(-self.left.max(0));
        ParaProps {
            alignment: match self.alignment {
                1 => Some(Alignment::Center),
                2 => Some(Alignment::Right),
                4 => Some(Alignment::Justify),
                _ => None,
            },
            left: some(self.left),
            right: some(self.right),
            first_line: some(first),
            // Up to ten lines.
            line_spacing: (self.spacing > 0 && self.spacing != ONE && self.spacing <= 10 * ONE)
                .then(|| LineSpacing::Multiple(Lines::new((self.spacing * 100 / ONE) as u32, 100))),
            tabs: (!tabs.is_empty()).then_some(tabs),
            ..ParaProps::default()
        }
    }
}

/// A font of the file.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FontName<'a> {
    name: &'a [u8],
    /// Its number on the Macintosh, if the file is from there.
    number: i64,
}

impl<'a> FontName<'a> {
    /// The fonts of a file: each has two names and then numbers.
    pub(crate) fn all(values: &[Value<'a>]) -> Vec<FontName<'a>> {
        let mut fonts = Vec::new();
        for (at, value) in values.iter().enumerate() {
            let Value::Bytes(name) = value else { continue };
            // The second name says which font to take without the first one.
            if name.len() < NAME || at > 0 && matches!(values[at - 1], Value::Bytes(_)) {
                continue;
            }
            let number = values.get(at + 4).map_or(0, |value| value.number());
            let (&len, name) = name.split_first().unwrap_or((&0, name));
            fonts.push(FontName { name: &name[..name.len().min(len.into())], number });
        }
        fonts
    }

    /// What it is called, which set of letters it has, and whether these are signs.
    pub(crate) fn known(&self, is_windows: bool) -> (String, u16, bool) {
        let ends = |byte: &u8| *byte < b' ';
        let name = &self.name[..self.name.iter().position(ends).unwrap_or(self.name.len())];
        if is_windows {
            let (name, page) = windows_font::name(name);
            let has_signs = windows_font::has_signs(&name);
            return (name, page.unwrap_or(charset::WINDOWS_WEST), has_signs);
        }
        let number = u16::try_from(self.number).unwrap_or(0);
        let is_roman = name.is_ascii();
        // A name that is not in ASCII is one of another script, that of its number.
        let page = if number >= 0x4000 { mac_font::page(number) } else { None }.unwrap_or(charset::MAC_ROMAN);
        let page = if is_roman || page != charset::MAC_ROMAN { page } else { MAC_JAPANESE };
        let name = charset::mac_text(page, name).into_owned();
        let has_signs = mac_font::number(&name).is_some_and(|(number, _)| mac_font::has_signs(number));
        (name, page, has_signs)
    }
}
