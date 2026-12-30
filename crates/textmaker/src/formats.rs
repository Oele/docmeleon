//! What the tables with formats say: how letters look and how paragraphs stand, both by number.

use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, Length, Unit};
use docmeleon_packing::{charset, language, windows_font};
use docmeleon_text::{
    Alignment, Borders, Capitals, CharProps, Font, FontFamily, LineSpacing, Lines as Share, ParaProps,
    Position, TabKind, TabLeader, TabStop, Underline,
};

use crate::bytes::{nth, wide_text, word, words};
use crate::file::{File, Version, id};
use crate::letters::Script;
use crate::lines::{Colors, Lines};

/// How letters look, with what the codes in a text change of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    /// The number of the font, how large the letters are, whether they are bold and slanted, and their language: for each [`Script`].
    fonts: [u16; 3],
    sizes: [i16; 3],
    is_bold: [bool; 3],
    is_italic: [bool; 3],
    languages: [u16; 3],
    color: u16,
    background: u16,
    /// How much higher they stand, in percents of their size, and how large they are then; nought and more than 250 say nothing.
    raise: i8,
    scale: u8,
    underline: u16,
    /// How large small capitals are, in percents.
    capitals: u16,
    /// The number of the style for letters.
    pub(crate) style: u16,
    /// Something is said of them that is not known.
    pub(crate) has_more: bool,
}

/// What a code changes that is known, by its number.
pub(crate) mod part {
    pub(super) const FONT: u16 = 1;
    pub(super) const SIZE: u16 = 2;
    pub(super) const COLOR: u16 = 3;
    pub(super) const RAISE: u16 = 6;
    pub(super) const SCALE: u16 = 7;
    pub(super) const WEIGHT: u16 = 8;
    pub(super) const UNDERLINE: u16 = 9;
    pub(super) const ITALIC: u16 = 12;
    pub(super) const CAPITALS: u16 = 15;
    pub(super) const BACKGROUND: u16 = 17;
    pub(crate) const STYLE: u16 = 19;
    pub(super) const OLD_LANGUAGE: u16 = 22;
    pub(super) const LANGUAGE: u16 = 26;
    pub(super) const ASIAN_LANGUAGE: u16 = 27;
    pub(super) const ASIAN_FONT: u16 = 28;
    pub(super) const ASIAN_SIZE: u16 = 29;
    pub(super) const COMPLEX_LANGUAGE: u16 = 30;
    pub(super) const COMPLEX_FONT: u16 = 31;
    pub(super) const COMPLEX_SIZE: u16 = 32;
    pub(super) const ASIAN_WEIGHT: u16 = 33;
    pub(super) const ASIAN_ITALIC: u16 = 34;
    pub(super) const COMPLEX_WEIGHT: u16 = 35;
    pub(super) const COMPLEX_ITALIC: u16 = 36;
}

/// Letters with this weight and more are bold: 4 is how they mostly are, and 7 bold.
const BOLD: u16 = 6;
/// In the bits of a look: the weight, the kind of line below, and slanted. What the others mean is not known.
const WEIGHT_BITS: u16 = 0x000f;
const UNDERLINE_BITS: u16 = 0x0070;
const ITALIC_BIT: u16 = 0x0080;
/// A code with this as its value takes back what another one said.
pub(crate) const AS_BEFORE: u16 = 0x8000;

impl Look {
    fn new(record: &[u8], version: Version) -> Look {
        let byte = |at: usize| record.get(at).copied().unwrap_or(0);
        let size = |at| nth(record, at) as i16;
        let mut look = Look { fonts: [nth(record, 1); 3], sizes: [size(2); 3], ..Look::default() };
        let bits = match version {
            Version::First | Version::Second => {
                (look.color, look.capitals) = (byte(10).into(), byte(9).into());
                (look.scale, look.raise) = (byte(13), byte(14) as i8);
                nth(record, 3)
            }
            Version::Third | Version::Fourth => {
                (look.color, look.background, look.capitals) =
                    (nth(record, 3), nth(record, 4), byte(15).into());
                if version == Version::Third {
                    (look.scale, look.raise) = (byte(18), byte(19) as i8);
                } else {
                    look.style = nth(record, 5);
                    (look.scale, look.raise) = (byte(19), byte(21) as i8);
                    look.languages = [byte(20).into(); 3];
                }
                nth(record, 6)
            }
            _ => {
                (look.color, look.background, look.style) = (nth(record, 3), nth(record, 4), nth(record, 5));
                look.languages = [6, 7, 10].map(|at| nth(record, at));
                look.fonts = [1, 8, 11].map(|at| nth(record, at));
                look.sizes = [2, 9, 12].map(size);
                (look.scale, look.raise) = (byte(43), byte(45) as i8);
                nth(record, 16)
            }
        };
        look.is_bold = [bits & WEIGHT_BITS >= BOLD; 3];
        look.is_italic = [bits & ITALIC_BIT != 0; 3];
        look.underline = (bits & UNDERLINE_BITS) >> 4;
        look.has_more = bits & !(WEIGHT_BITS | UNDERLINE_BITS | ITALIC_BIT) != 0;
        if version.is_wide() {
            let others = nth(record, 18);
            (look.is_bold[1], look.is_italic[1]) = (others & 1 != 0, others & 2 != 0);
            (look.is_bold[2], look.is_italic[2]) = (others & 4 != 0, others & 8 != 0);
            // Where the size of small capitals would be; it was always nought.
            look.has_more |= byte(44) != 0;
        }
        look
    }

    /// Changes what a code says. Whether it is known.
    pub(crate) fn set(&mut self, what: u16, value: u16) -> bool {
        match what {
            part::FONT => self.fonts[0] = value,
            part::ASIAN_FONT => self.fonts[1] = value,
            part::COMPLEX_FONT => self.fonts[2] = value,
            part::SIZE => self.sizes[0] = value as i16,
            part::ASIAN_SIZE => self.sizes[1] = value as i16,
            part::COMPLEX_SIZE => self.sizes[2] = value as i16,
            part::WEIGHT => self.is_bold[0] = value >= BOLD,
            part::ASIAN_WEIGHT => self.is_bold[1] = value != 0,
            part::COMPLEX_WEIGHT => self.is_bold[2] = value != 0,
            part::ITALIC => self.is_italic[0] = value != 0,
            part::ASIAN_ITALIC => self.is_italic[1] = value != 0,
            part::COMPLEX_ITALIC => self.is_italic[2] = value != 0,
            part::OLD_LANGUAGE => self.languages = [value; 3],
            part::LANGUAGE => self.languages[0] = value,
            part::ASIAN_LANGUAGE => self.languages[1] = value,
            part::COMPLEX_LANGUAGE => self.languages[2] = value,
            part::COLOR => self.color = value,
            part::BACKGROUND => self.background = value,
            part::RAISE => self.raise = value as i8,
            part::SCALE => self.scale = value as u8,
            part::UNDERLINE => self.underline = value,
            part::CAPITALS => self.capitals = value,
            part::STYLE => self.style = value,
            _ => return false,
        }
        true
    }

    /// Takes one thing from another look. Whether it is known.
    pub(crate) fn copy(&mut self, what: u16, other: &Look) -> bool {
        match what {
            part::FONT => self.fonts[0] = other.fonts[0],
            part::ASIAN_FONT => self.fonts[1] = other.fonts[1],
            part::COMPLEX_FONT => self.fonts[2] = other.fonts[2],
            part::SIZE => self.sizes[0] = other.sizes[0],
            part::ASIAN_SIZE => self.sizes[1] = other.sizes[1],
            part::COMPLEX_SIZE => self.sizes[2] = other.sizes[2],
            part::WEIGHT => self.is_bold[0] = other.is_bold[0],
            part::ASIAN_WEIGHT => self.is_bold[1] = other.is_bold[1],
            part::COMPLEX_WEIGHT => self.is_bold[2] = other.is_bold[2],
            part::ITALIC => self.is_italic[0] = other.is_italic[0],
            part::ASIAN_ITALIC => self.is_italic[1] = other.is_italic[1],
            part::COMPLEX_ITALIC => self.is_italic[2] = other.is_italic[2],
            part::OLD_LANGUAGE => self.languages = other.languages,
            part::LANGUAGE => self.languages[0] = other.languages[0],
            part::ASIAN_LANGUAGE => self.languages[1] = other.languages[1],
            part::COMPLEX_LANGUAGE => self.languages[2] = other.languages[2],
            part::COLOR => self.color = other.color,
            part::BACKGROUND => self.background = other.background,
            part::RAISE => self.raise = other.raise,
            part::SCALE => self.scale = other.scale,
            part::UNDERLINE => self.underline = other.underline,
            part::CAPITALS => self.capitals = other.capitals,
            part::STYLE => self.style = other.style,
            _ => return false,
        }
        true
    }
}

/// How a paragraph stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stand {
    pub(crate) flags: u16,
    level: u8,
    pub(crate) left: i16,
    right: i16,
    first: i16,
    above: u16,
    below: u16,
    lines: u16,
    pub(crate) style: u16,
    /// How its letters look.
    pub(crate) look: u16,
    pub(crate) tabs: u16,
    pub(crate) list: u16,
    borders: u16,
}

impl Stand {
    /// In its flags: it begins in a new column, or on a new page if there is one column.
    const BEGINS_COLUMN: u16 = 0x0010;
    const WITH_NEXT: u16 = 0x0080;
    const HYPHENS: u16 = 0x0300;
    /// Bits that nearly all paragraphs have and that show nothing, as far as could be seen.
    const COMMON: u16 = 0x8004;

    fn new(record: &[u8], version: Version) -> Stand {
        let words: [u16; 15] = std::array::from_fn(|n| nth(record, n));
        // The later ones have a word more before the level, and one before the borders.
        let [flags, level, left, right, first, above, below, lines, style, look, tabs, list, borders] =
            if version.is_wide() {
                [0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14].map(|n| words[n])
            } else {
                [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13].map(|n| words[n])
            };
        let level = match version {
            // Half of all have a bit in the same word that is not a level.
            Version::First => 0,
            version if version.is_wide() => level,
            _ => level >> 8,
        };
        Stand {
            flags,
            level: if level <= 9 { level as u8 } else { 0 },
            left: left as i16,
            right: right as i16,
            first: first as i16,
            above,
            below,
            lines,
            style,
            look,
            tabs,
            list,
            borders,
        }
    }

    pub(crate) fn begins_column(&self) -> bool {
        self.flags & Stand::BEGINS_COLUMN != 0
    }

    pub(crate) fn has_more(&self) -> bool {
        const KNOWN: u16 = 3 | Stand::BEGINS_COLUMN | Stand::WITH_NEXT | Stand::HYPHENS | Stand::COMMON;
        self.flags & !KNOWN != 0
    }
}

/// The tab stops of paragraphs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tabs {
    /// How far those are apart that come after the others.
    pub(crate) usual: Length,
    pub(crate) stops: Vec<TabStop>,
    /// Something leads to one of them. There are three kinds, and which is which is not known.
    has_leader: bool,
}

/// What stands before a paragraph of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Before {
    pub(crate) kind: Kind,
    /// How far it hangs out.
    pub(crate) width: Length,
    /// Its size is not that of the text, or it does not stand on the line.
    pub(crate) is_near: bool,
    /// The number of its look, and the letter that it is, if its font has signs.
    pub(crate) look: Option<u16>,
    pub(crate) sign: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Nothing,
    Bullet,
    /// A bullet of the font with signs that Windows has, whatever its look says.
    Sign,
    Number,
}

/// A font as text needs it.
#[derive(Clone, Debug)]
pub(crate) struct Letters {
    pub(crate) name: Option<Arc<str>>,
    /// The character set of letters of one byte.
    pub(crate) set: u16,
    pub(crate) has_signs: bool,
}

/// All tables with formats.
#[derive(Debug)]
pub(crate) struct Formats<'a> {
    pub(crate) version: Version,
    pub(crate) unit: Unit,
    pub(crate) fonts: Vec<Letters>,
    /// What is known of the fonts.
    pub(crate) known_fonts: Vec<Font>,
    pub(crate) looks: Vec<Look>,
    pub(crate) stands: Vec<Stand>,
    pub(crate) tabs: Vec<Tabs>,
    pub(crate) lists: Vec<Before>,
    pub(crate) colors: Colors,
    borders: &'a [u8],
    cells: &'a [u8],
}

/// How long one thing is in tables of which that depends on the version.
fn len(version: Version, of: [usize; 7]) -> usize {
    of[version as usize]
}

/// The font that is taken where a number is that of none.
const ANY_FONT: Letters = Letters { name: None, set: charset::WINDOWS_WEST, has_signs: false };

impl<'a> Formats<'a> {
    pub(crate) fn new(file: &'a File<'_>, budget: &mut Budget) -> Result<Formats<'a>, Error> {
        let version = file.version();
        let unit = Unit::per_inch(if version < Version::Sixth { 1200 } else { 1440 });
        let records = |id, of| {
            let table = file.table(id);
            table.data.chunks_exact(len(version, of)).take(table.count.into())
        };
        let looks = records(id::LOOKS, [16, 16, 21, 23, 48, 48, 48]);
        let stands = records(id::PARAGRAPHS, [28, 28, 28, 28, 40, 40, 40]);
        let lists = records(id::LISTS, [14, 14, 58, 58, 100, 100, 100]);
        let fonts = records(id::FONTS, [32, 32, 32, 32, 64, 64, 132]);
        // What is kept of a record is not much more than the record. Of a font that is its name, twice.
        let size = looks.len() * size_of::<Look>()
            + stands.len() * size_of::<Stand>()
            + lists.len() * size_of::<Before>()
            + fonts.len() * (size_of::<Letters>() + size_of::<Font>() + 200);
        budget.memory(size)?;
        budget.work(size)?;
        let (fonts, known) = fonts.map(|record| font(record, version)).unzip();
        Ok(Formats {
            version,
            unit,
            fonts,
            known_fonts: known,
            looks: looks.map(|record| Look::new(record, version)).collect(),
            stands: stands.map(|record| Stand::new(record, version)).collect(),
            tabs: tabs(file, unit, budget)?,
            lists: lists.map(|record| before(record, version, unit)).collect(),
            colors: Colors::new(file),
            borders: file.table(id::BORDERS).data,
            cells: file.table(id::CELLS).data,
        })
    }

    pub(crate) fn lines(&self) -> Lines<'_> {
        Lines { colors: &self.colors, version: self.version, unit: self.unit }
    }

    pub(crate) fn length(&self, n: i64) -> Length {
        Length::new(n, self.unit)
    }

    pub(crate) fn look(&self, number: u16) -> Look {
        self.looks.get(usize::from(number)).copied().unwrap_or_default()
    }

    pub(crate) fn stand(&self, number: u16) -> Option<Stand> {
        self.stands.get(usize::from(number)).copied()
    }

    pub(crate) fn font(&self, look: &Look, script: Script) -> &Letters {
        self.fonts.get(usize::from(look.fonts[script as usize])).unwrap_or(&ANY_FONT)
    }

    /// The lines and the shade of a cell.
    pub(crate) fn cell(&self, number: u16) -> &'a [u8] {
        record(self.cells, number, len(self.version, [38, 38, 50, 50, 50, 50, 50]))
    }

    /// What a look comes to for letters of a script, and whether all of it is as it was.
    pub(crate) fn chars(&self, look: &Look, script: Script) -> (CharProps, bool) {
        let at = script as usize;
        let mut is_whole = !look.has_more;
        let mut size = self.length(look.sizes[at].unsigned_abs().into());
        let position = match look.raise {
            0 => Position::Normal,
            raise => Position::Raised(size.scaled(raise.into(), 100)),
        };
        if (1..=250).contains(&look.scale) {
            size = size.scaled(look.scale.into(), 100);
        }
        let mut color = |number: u16| match self.colors.get(number) {
            _ if number == 0 => Color::Auto,
            Some(color) => Color::Rgb(color),
            None => {
                is_whole &= number == u16::MAX;
                Color::Auto
            }
        };
        let (color, background) = (color(look.color), color(look.background));
        let language = look.languages[at];
        // In the fourth version this is a language without its country.
        let language = language::name(language).or_else(|| language::name(language | 0x400));
        let underline = match look.underline {
            0 => Underline::None,
            1 => Underline::Single,
            2 => Underline::Double,
            3 => Underline::Words,
            _ => {
                is_whole = false;
                Underline::Double
            }
        };
        let props = CharProps {
            font: self.font(look, script).name.clone(),
            size: Some(size).filter(|&size| size != Length::ZERO),
            bold: Some(look.is_bold[at]),
            italic: Some(look.is_italic[at]),
            underline: Some(underline),
            capitals: Some(if look.capitals > 0 { Capitals::Small } else { Capitals::None }),
            color: Some(color),
            background: Some(background),
            position: Some(position),
            language: language.filter(|_| look.languages[at] != 0).map(Arc::from),
            ..CharProps::default()
        };
        (props, is_whole)
    }

    /// What a paragraph's format comes to, and whether its lines and its shade are as they were.
    pub(crate) fn paras(&self, stand: &Stand) -> (ParaProps, bool) {
        const EXACT: u16 = 0x8000;
        let mut borders = Borders::default();
        let mut background = Color::Auto;
        let tabs = self.tabs.get(usize::from(stand.tabs));
        let mut is_whole = !(stand.has_more() || tabs.is_some_and(|tabs| tabs.has_leader));
        if stand.borders > 0 {
            let len = len(self.version, [54, 56, 70, 70, 70, 70, 70]);
            let around;
            (borders, around) = self.lines().of_paragraph(record(self.borders, stand.borders, len));
            background = around.fill.map_or(Color::Auto, Color::Rgb);
            is_whole &= !around.is_near;
        }
        let list = self.lists.get(usize::from(stand.list)).copied().unwrap_or_default();
        let first = match list.kind {
            Kind::Nothing => self.length(stand.first.into()),
            // What stands before it begins so much further out, and the text itself at the left edge.
            _ => -list.width,
        };
        let props = ParaProps {
            alignment: Some(match stand.flags & 3 {
                0 => Alignment::Left,
                1 => Alignment::Right,
                2 => Alignment::Center,
                _ => Alignment::Justify,
            }),
            left: Some(self.length(stand.left.into())),
            right: Some(self.length(stand.right.into())),
            first_line: Some(first),
            above: Some(self.length(stand.above.into())),
            below: Some(self.length(stand.below.into())),
            line_spacing: Some(match stand.lines {
                0 => LineSpacing::default(),
                lines if lines >= EXACT => LineSpacing::AtLeast(self.length((lines - EXACT).into())),
                percent => LineSpacing::Multiple(Share::new(percent.into(), 100)),
            }),
            tabs: Some(tabs.map_or(Vec::new(), |tabs| tabs.stops.clone())),
            keep_with_next: Some(stand.flags & Stand::WITH_NEXT != 0),
            outline_level: Some(stand.level),
            borders: Some(borders),
            background: Some(background),
            // The first version always did it, and has no bit for it.
            hyphenation: Some(self.version == Version::First || stand.flags & Stand::HYPHENS != 0),
            ..ParaProps::default()
        };
        (props, is_whole)
    }

    /// How far tab stops are apart where a paragraph says nothing of them.
    pub(crate) fn usual_tab(&self, stand: &Stand) -> Length {
        self.tabs.get(usize::from(stand.tabs)).map_or(Length::ZERO, |tabs| tabs.usual)
    }

    /// Which things a style for letters says, as the numbers of codes: there is one bit for each.
    pub(crate) fn parts(mask: u32) -> impl Iterator<Item = u16> {
        (0..32).filter(move |bit| mask >> bit & 1 != 0).map(|bit| bit + 1)
    }
}

/// How letters look and paragraphs stand of which nothing is said.
pub(crate) fn plain_chars() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        capitals: Some(Capitals::None),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        ..CharProps::default()
    }
}

pub(crate) fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        below: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        outline_level: Some(0),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        hyphenation: Some(false),
        ..ParaProps::default()
    }
}

fn record(table: &[u8], number: u16, len: usize) -> &[u8] {
    table.chunks_exact(len).nth(number.into()).unwrap_or_default()
}

/// The character set that Windows numbers so for a font.
fn set_of(number: u8) -> Option<u16> {
    Some(match number {
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        255 => 850,
        _ => return None,
    })
}

fn font(record: &[u8], version: Version) -> (Letters, Font) {
    /// The number of the character set of a font with signs.
    const SIGNS: u8 = 2;
    let (name, set, bytes);
    if version.is_wide() {
        (name, set) = (wide_text(record), None);
        bytes = &record[record.len() - 4..];
    } else {
        bytes = &record[record.len() - 2..];
        let own = record[..record.len() - 2].split(|&byte| byte == 0).next().unwrap_or_default();
        (name, set) = windows_font::name(own);
    }
    let name: Arc<str> = name.trim().into();
    let has_signs = bytes[1] == SIGNS || windows_font::has_signs(&name);
    let mut known = Font::by_name(&name);
    let family = FontFamily::from_windows(bytes[0] & 0x0f);
    if family != FontFamily::Unknown && family != known.family {
        (known.family, known.is_fixed) = (family, None);
    }
    let set = set_of(bytes[1]).or(set).unwrap_or(charset::WINDOWS_WEST);
    (Letters { name: (!name.is_empty()).then_some(name), set, has_signs }, known)
}

/// Tab stops have no length of their own: each entry says how many it has.
fn tabs(file: &File<'_>, unit: Unit, budget: &mut Budget) -> Result<Vec<Tabs>, Error> {
    /// In the number of stops: there are none, whatever it is.
    const NONE: u16 = 0x8000;
    let table = file.table(id::TABS);
    let mut rest = table.data;
    let mut all = Vec::new();
    for _ in 0..table.count {
        let count = match word(rest, 0) {
            count if count & NONE != 0 => 0,
            count => usize::from(count),
        };
        let Some((entry, behind)) = rest.split_at_checked(4 + 4 * count) else { break };
        rest = behind;
        budget.memory(size_of::<Tabs>() + count * size_of::<TabStop>())?;
        let stops = entry[4..].as_chunks::<4>().0.iter().map(|stop| TabStop {
            position: Length::new(word(stop, 2).into(), unit),
            kind: match stop[0] {
                1 => TabKind::Right,
                2 => TabKind::Center,
                3 => TabKind::Decimal,
                _ => TabKind::Left,
            },
            leader: if stop[1] == 0 { TabLeader::None } else { TabLeader::Dots },
        });
        let stops: Vec<TabStop> = stops.collect();
        let has_leader = stops.iter().any(|stop| stop.leader != TabLeader::None);
        all.push(Tabs { usual: Length::new(word(entry, 2).into(), unit), stops, has_leader });
    }
    Ok(all)
}

fn before(record: &[u8], version: Version, unit: Unit) -> Before {
    let words: Vec<u16> = words(record).take(7).collect();
    let kind = match words[0] & 0x0f {
        2 => Kind::Bullet,
        4 if version < Version::Third => Kind::Sign,
        4 => Kind::Bullet,
        0x0a => Kind::Number,
        _ => Kind::Nothing,
    };
    let (width, look, sign) = if version < Version::Third {
        (words[2], words[6], words[5])
    } else {
        (words[1], words[3], words[4])
    };
    Before {
        kind,
        width: Length::new(width.into(), unit),
        is_near: version < Version::Third && (words[1], words[3]) != (100, 0),
        look: Some(look).filter(|&look| look != u16::MAX),
        sign,
    }
}
