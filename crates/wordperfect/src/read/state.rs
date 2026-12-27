//! What holds at a place in the text: fonts, attributes, margins, tab stops.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Color, Length, Rgb, Unit};
use docmeleon_text::*;

use crate::file::Version;
use crate::packets::{self, Font};

/// The unit of all measures but those of fonts: 1/1200 inch.
pub(super) const UNIT: Unit = Unit::per_inch(1200);
/// That of fonts.
const FONT_UNIT: Unit = Unit::per_inch(3600);

pub(super) fn length(n: i32) -> Length {
    Length::new(i64::from(n), UNIT)
}

/// The attributes, as bits.
const SUPERSCRIPT: u16 = 1 << 5;
const SUBSCRIPT: u16 = 1 << 6;
const OUTLINE: u16 = 1 << 7;
const ITALIC: u16 = 1 << 8;
const SHADOW: u16 = 1 << 9;
pub(super) const REDLINE: u16 = 1 << 10;
const DOUBLE_UNDERLINE: u16 = 1 << 11;
const BOLD: u16 = 1 << 12;
const STRIKEOUT: u16 = 1 << 13;
const UNDERLINE: u16 = 1 << 14;
const SMALL_CAPS: u16 = 1 << 15;

/// How large text with each of the first five attributes is, in percents of the font, unless the printer has a font for it: extra
/// large, very large, large, small and fine.
const SIZES: [u32; 5] = [200, 150, 120, 80, 60];

/// The font that attributes change.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BaseFont {
    pub(super) name: Option<Arc<str>>,
    /// In 3600ths of an inch; 0 if it is not known.
    pub(super) size: u16,
    pub(super) flags: u8,
    /// The size with each of the first five attributes.
    sizes: [u16; 5],
}

impl BaseFont {
    /// A font that the printer has no others for.
    pub(super) fn new(name: Option<Arc<str>>, size: u16, flags: u8) -> BaseFont {
        let sizes = SIZES.map(|percent| (u32::from(size) * percent / 100).min(0xffff) as u16);
        BaseFont { name, size, flags, sizes }
    }

    /// A font of the list, in this size.
    pub(super) fn of_list(font: &Font<'_>, size: u16, all: &[Font<'_>], name: Arc<str>) -> BaseFont {
        let mut base = BaseFont::new(Some(name), size, font.flags);
        if size == font.size {
            for (i, size) in base.sizes.iter_mut().enumerate() {
                // An entry that is not used may hold anything.
                let other = all.get(usize::from(font.for_attributes[i]));
                if let Some(other) =
                    other.filter(|other| !other.name.is_empty() && (50..36_000).contains(&other.size))
                {
                    *size = other.size;
                }
            }
        }
        base
    }
}

/// Tab stops.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Ruler {
    /// From the edge of the paper, and what kind each is.
    stops: Vec<(i32, u8)>,
    /// The left margin that they go along with, if they do.
    margin: Option<i32>,
}

impl Ruler {
    /// One at every half inch.
    pub(super) fn plain(version: Version) -> Ruler {
        let stops = (0..=28).map(|n| (n * HALF_INCH, 0)).collect();
        Ruler { stops, margin: (version == Version::V51).then_some(2 * HALF_INCH) }
    }

    /// Those of a code: forty places, and half a byte for the kind of each.
    pub(super) fn of_code(data: &[u8]) -> Option<Ruler> {
        let (places, kinds) = (data.get(100..180)?, data.get(180..200)?);
        let word = |b: &[u8]| i32::from(u16::from_le_bytes([b[0], b[1]]));
        let stops = places.chunks(2).map(word).enumerate().filter(|&(_, place)| place != 0xffff);
        let kind = |i: usize| if i.is_multiple_of(2) { kinds[i / 2] >> 4 } else { kinds[i / 2] & 15 };
        let mut stops: Vec<_> = stops.map(|(i, place)| (place, kind(i))).collect();
        stops.sort_by_key(|stop| stop.0);
        stops.dedup_by_key(|stop| stop.0);
        Some(Ruler { stops, margin: data.get(202..204).map(word).filter(|&margin| margin != 0xffff) })
    }

    /// The stops with this left margin.
    fn at(&self, left: i32) -> impl Iterator<Item = (i32, u8)> {
        let along = self.margin.map_or(0, |margin| left - margin);
        self.stops.iter().map(move |&(place, kind)| (place + along, kind))
    }

    /// The first stop after a place, or one at the next half inch.
    pub(super) fn after(&self, left: i32, x: i32) -> i32 {
        self.at(left).map(|stop| stop.0).find(|&place| place > x).unwrap_or((x / HALF_INCH + 1) * HALF_INCH)
    }

    /// The last stop before a place.
    pub(super) fn before(&self, left: i32, x: i32) -> i32 {
        self.at(left).map(|stop| stop.0).take_while(|&place| place < x).last().unwrap_or(0)
    }

    /// The stops between the edges of a text, from its left edge. None at all are said if there is one at every half inch.
    pub(super) fn stops(&self, left: i32, edge: i32, width: i32) -> Vec<TabStop> {
        let within = || {
            self.at(left)
                .map(|(place, kind)| (place - edge, kind))
                .filter(|stop| (1..=width).contains(&stop.0))
        };
        let mut next = HALF_INCH;
        let is_plain = within().all(|(place, kind)| {
            let is_next = place == next && kind == 0;
            next += HALF_INCH;
            is_next
        });
        if is_plain && next > width - HALF_INCH / 2 {
            return Vec::new();
        }
        within().map(|(place, kind)| tab_stop(place, kind_of_tab(kind), kind & 4 != 0)).collect()
    }
}

/// How far the stops are apart if nothing is said.
pub(super) const HALF_INCH: i32 = 600;

fn kind_of_tab(kind: u8) -> TabKind {
    [TabKind::Left, TabKind::Center, TabKind::Right, TabKind::Decimal][usize::from(kind & 3)]
}

pub(super) fn tab_stop(place: i32, kind: TabKind, has_dots: bool) -> TabStop {
    let leader = if has_dots { TabLeader::Dots } else { TabLeader::None };
    TabStop { position: length(place), kind, leader }
}

/// What holds at a place.
#[derive(Clone, Debug)]
pub(super) struct State {
    pub(super) attributes: u16,
    /// Those of the cell that the text is in.
    pub(super) cell: u16,
    pub(super) font: Rc<BaseFont>,
    pub(super) color: Color,
    pub(super) language: Option<Arc<str>>,
    /// Bit 0: spaces are underlined too.
    pub(super) underlines: u8,
    /// The left one from the paper's left edge, the right one from its right edge.
    pub(super) margins: [i32; 2],
    pub(super) alignment: Alignment,
    /// In 256ths of a line.
    pub(super) spacing: u16,
    /// 0 for as high as the letters.
    pub(super) height: u16,
    /// What a hard return adds below its line.
    pub(super) leading: i16,
    pub(super) no_lone_lines: bool,
    pub(super) ruler: Rc<Ruler>,
    /// In a block that stays on one page.
    pub(super) is_block: bool,
}

impl State {
    /// What holds where nothing is said.
    pub(super) fn new(version: Version, font: BaseFont) -> State {
        State {
            attributes: 0,
            cell: 0,
            font: Rc::new(font),
            color: Color::Auto,
            language: None,
            underlines: 1,
            margins: [2 * HALF_INCH; 2],
            alignment: Alignment::Justify,
            spacing: 256,
            height: 0,
            leading: 0,
            no_lone_lines: false,
            ruler: Rc::new(Ruler::plain(version)),
            is_block: false,
        }
    }

    /// How characters look here.
    pub(super) fn chars(&self) -> CharProps {
        let has = |bit: u16| (self.attributes | self.cell) & bit != 0;
        let flag = |bit: u8| self.font.flags & bit != 0;
        let size = (0..5).find(|&i| has(1 << i)).map_or(self.font.size, |i| self.font.sizes[i]);
        let underline = match (has(DOUBLE_UNDERLINE), has(UNDERLINE), self.underlines & 1) {
            (true, ..) => Underline::Double,
            (_, true, 0) => Underline::Words,
            (_, true, _) => Underline::Single,
            _ => Underline::None,
        };
        let position = match (has(SUPERSCRIPT), has(SUBSCRIPT)) {
            (true, _) => Position::Super,
            (_, true) => Position::Sub,
            _ => Position::Normal,
        };
        let is_small = has(SMALL_CAPS) || flag(packets::SMALL_CAPS);
        CharProps {
            font: self.font.name.clone(),
            size: (size > 0).then(|| Length::new(i64::from(size), FONT_UNIT)),
            bold: Some(has(BOLD) || self.font.flags & packets::WEIGHT >= packets::DEMI_BOLD),
            italic: Some(has(ITALIC) || flag(packets::ITALIC)),
            underline: Some(underline),
            strike: Some(if has(STRIKEOUT) { Strike::Single } else { Strike::None }),
            outline: Some(has(OUTLINE) || flag(packets::OUTLINE)),
            shadow: Some(has(SHADOW) || flag(packets::SHADOW)),
            capitals: Some(if is_small { Capitals::Small } else { Capitals::None }),
            color: Some(self.color),
            position: Some(position),
            language: self.language.clone(),
            ..CharProps::default()
        }
    }

    /// How paragraphs stand here, but for their edges and tab stops.
    pub(super) fn paras(&self) -> ParaProps {
        let line_spacing = match self.height {
            0 => LineSpacing::Multiple(Lines::new(u32::from(self.spacing), 256)),
            height => LineSpacing::Exactly(length(height.into()).scaled(self.spacing.into(), 256)),
        };
        ParaProps {
            alignment: Some(self.alignment),
            left: Some(Length::ZERO),
            right: Some(Length::ZERO),
            first_line: Some(Length::ZERO),
            below: Some(length(i32::from(self.leading).max(0))),
            line_spacing: Some(line_spacing),
            tabs: Some(Vec::new()),
            keep_together: Some(self.is_block),
            keep_with_next: Some(false),
            widow_control: Some(self.no_lone_lines),
            ..ParaProps::default()
        }
    }

    /// Takes over what a code says, if it is one of those that hold for the text or the paragraphs after it.
    pub(super) fn change(&mut self, group: u8, which: u8, data: &[u8]) -> bool {
        let word = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        match (group, which) {
            (0xd0, 0) => self.height = word(2).unwrap_or(self.height),
            (0xd0, 1) => {
                if let (Some(left), Some(right)) = (word(4), word(6)) {
                    self.margins = [left.into(), right.into()];
                }
            }
            (0xd0, 2) => self.spacing = word(2).filter(|&spacing| spacing > 0).unwrap_or(self.spacing),
            (0xd0, 4) => self.ruler = Ruler::of_code(data).map_or_else(|| self.ruler.clone(), Rc::new),
            (0xd0, 6) => {
                self.alignment = match data.get(1) {
                    Some(1) => Alignment::Justify,
                    Some(2) => Alignment::Center,
                    Some(3) => Alignment::Right,
                    _ => Alignment::Left,
                }
            }
            (0xd1, 0) => {
                if let Some(&[red, green, blue]) = data.get(3..6) {
                    let rgb = Rgb::from_bytes([red, green, blue]);
                    self.color = if rgb == Rgb::BLACK { Color::Auto } else { Color::Rgb(rgb) };
                }
            }
            (0xd3, 1) => self.underlines = data.get(1).copied().unwrap_or(self.underlines),
            (0xd3, 17) => self.language = data.get(2..4).and_then(language).map(Arc::from),
            (0xd9, 5) => self.leading = word(6).map_or(self.leading, |leading| leading as i16),
            _ => return false,
        }
        true
    }
}

/// The name of today for a language of WordPerfect's.
fn language(name: &[u8]) -> Option<&'static str> {
    Some(match name {
        b"CA" => "ca-ES",
        b"HR" => "hr-HR",
        b"CZ" => "cs-CZ",
        b"DK" => "da-DK",
        b"NL" => "nl-NL",
        b"OZ" => "en-AU",
        b"UK" => "en-GB",
        b"US" => "en-US",
        b"SU" => "fi-FI",
        b"CF" => "fr-CA",
        b"FR" => "fr-FR",
        b"GA" => "gl-ES",
        b"DE" => "de-DE",
        b"SD" => "de-CH",
        b"GR" => "el-GR",
        b"MA" => "hu-HU",
        b"IS" => "is-IS",
        b"IT" => "it-IT",
        b"NO" => "nb-NO",
        b"BR" => "pt-BR",
        b"PO" => "pt-PT",
        b"RU" => "ru-RU",
        b"SL" => "sk-SK",
        b"ES" => "es-ES",
        b"SV" => "sv-SE",
        b"YK" => "uk-UA",
        _ => return None,
    })
}

/// The name of a font's family: what the printer's file calls it, without its size, its weight and what is in brackets.
pub(super) fn family(name: &str) -> Arc<str> {
    let mut bare = String::new();
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    let is_number = |word: &str| !word.is_empty() && word.chars().all(|c| c.is_ascii_digit() || c == '.');
    let is_size = |word: &str| {
        let word = word.to_ascii_lowercase();
        word.strip_suffix("cpi").or_else(|| word.strip_suffix("pt")).is_some_and(is_number)
    };
    let is_look = |word: &str| {
        ["bold", "italic", "oblique", "bolditalic", "boldoblique", "demibold"]
            .iter()
            .any(|look| look.eq_ignore_ascii_case(word))
    };
    let mut words: Vec<&str> = Vec::new();
    for word in bare.split_whitespace() {
        if word.eq_ignore_ascii_case("pitch") && words.last().is_some_and(|last| is_number(last)) {
            words.pop();
        } else if !is_size(word) && !is_look(word) {
            words.push(word);
        }
    }
    let mut family = words.join(" ");
    // PostScript's names have it after a hyphen.
    if let Some((first, look)) = family.rsplit_once('-')
        && !first.is_empty()
        && (is_look(look) || look.eq_ignore_ascii_case("roman"))
    {
        family.truncate(first.len());
    }
    if family.is_empty() { Arc::from(name.trim()) } else { Arc::from(family) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_families() {
        for (name, expected) in [
            ("Courier 10cpi", "Courier"),
            ("Courier 10 Pitch", "Courier"),
            ("CG Times Bold (Scalable)", "CG Times"),
            ("TmsRmn  8pt (B)", "TmsRmn"),
            ("Times-Roman", "Times"),
            ("Helvetica-BoldOblique", "Helvetica"),
            ("Bits Charter Roman 12pt (HP Roman 8) (FW)", "Bits Charter Roman"),
            ("Line Printer 16.67cpi", "Line Printer"),
            ("Times New Roman  (TT)", "Times New Roman"),
            ("Bold", "Bold"),
            ("", ""),
        ] {
            assert_eq!(&*family(name), expected);
        }
    }

    #[test]
    fn stops_from_the_edge() {
        let old = Ruler::plain(Version::V50);
        assert_eq!(old.stops(1200, 1200, 7800), []);
        // With another margin the stops of WordPerfect 5.0 stay where they are, and those of 5.1 go along.
        let places = |ruler: &Ruler| {
            ruler.stops(1560, 1560, 1000).iter().map(|stop| stop.position).collect::<Vec<_>>()
        };
        assert_eq!(places(&old), [length(240), length(840)]);
        assert_eq!(places(&Ruler::plain(Version::V51)), []);
        assert_eq!(
            (old.after(1200, 1200), old.after(1200, 1799), old.before(1200, 1800)),
            (1800, 1800, 1200)
        );
        assert_eq!(old.after(1200, 20_000), 20_400);
    }
}
