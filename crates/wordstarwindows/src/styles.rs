//! Fonts, and the styles of paragraphs and of frames.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Rgb, Unit, What};
use docmeleon_packing::charset::{self, WINDOWS_WEST};
use docmeleon_packing::windows_font;
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, CharProps, Font, FontFamily, LineSpacing, ParaProps, Sides,
    Strike, StyleId, TabKind, TabLeader, TabStop, Underline,
};

use crate::codes::NO_TRACKING;
use crate::file::{File, Group, byte, until_nought, word};
use crate::read::Reader;

/// All lengths are in this unit, but for the sizes of letters: those are in tenths of a point, which is the same.
pub(crate) const UNIT: Unit = Unit::per_inch(720);
/// Without own stops there is one at each half inch.
pub(crate) const DEFAULT_TAB: i64 = 360;
/// From this weight on letters are bold.
const BOLD: u16 = 600;

/// The entry of a style in the list of them, the record of a paragraph style and that of a frame style.
const ENTRY: usize = 14;
const PARAGRAPH: usize = 232;
const FRAME: usize = 87;
/// How long the name of a style may be, and the entry of a font.
const NAME: usize = 17;
const FONT: usize = 42;
/// The character sets of a font that say that its letters are signs, and that they are those of the PC.
const SIGNS: u8 = 2;
const PC: u8 = 254;
const PC_SET: u16 = 437;

pub(crate) fn length(n: u16) -> Length {
    Length::new(i64::from(n), UNIT)
}

/// The groups that styles and fonts are in.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Sheet<'a> {
    /// The list of the styles, their names, and their records.
    list: &'a [u8],
    names: &'a [u8],
    styles: Group<'a>,
    /// Where the names of the fonts are, those names, and what is said of each font.
    font_places: &'a [u8],
    font_names: &'a [u8],
    fonts: &'a [u8],
}

/// A paragraph style: its number, its name and its record.
type Named<'a> = (u16, &'a [u8], &'a [u8; PARAGRAPH]);

/// A font that a text has.
#[derive(Clone, Debug)]
pub(crate) struct Letters {
    name: Arc<str>,
    pub(crate) set: u16,
    pub(crate) has_signs: bool,
}

/// What a paragraph style says.
#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    /// The style of the document that it is, or a change of.
    pub(crate) id: Option<StyleId>,
    pub(crate) chars: CharProps,
    pub(crate) paras: ParaProps,
    /// The size of the letters in tenths of a point, and the room between them in thousandths of that.
    pub(crate) size: u16,
    pub(crate) tracking: i16,
    pub(crate) font: u8,
    /// The sign or the number that stands before a paragraph.
    pub(crate) mark: Option<Mark>,
    /// Large letters at the start.
    pub(crate) has_drop_cap: bool,
    /// Its lines do not go from its left edge to its right one.
    pub(crate) has_other_line: bool,
    pub(crate) starts_column: bool,
}

/// What stands before a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Mark {
    pub(crate) kind: MarkKind,
    /// Between it and the text is room, for it does not stand where the text begins.
    pub(crate) has_room: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MarkKind {
    Bullet(char),
    /// The number style, and the level counted from 0.
    Number(u16, u8),
}

/// What a frame style says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameStyle {
    pub(crate) margins: Sides<Length>,
    pub(crate) columns: u16,
    pub(crate) gap: Length,
    /// It has a line around it or a colour.
    pub(crate) is_drawn: bool,
}

impl<'a> Sheet<'a> {
    pub(crate) fn new(file: &'a File<'_>, groups: &HashMap<&[u8], Group<'a>>) -> Sheet<'a> {
        let group = |name: &[u8]| groups.get(name).copied().unwrap_or_default();
        let (styles, fonts) = (group(b"STYLES"), group(b"FONTS"));
        let item = |group: &Group<'a>, number| group.item(number).map_or(&[][..], |item| item.data);
        // The start of the file says which items have the fonts.
        let [font_places, font_names, fonts] =
            [0xe1, 0xe7, 0x13f].map(|at| item(&fonts, word(file.to_bytes(), at)));
        Sheet {
            list: item(&group(b"styinfo"), 3),
            names: item(&styles, 1),
            styles,
            font_places,
            font_names,
            fonts,
        }
    }

    fn entry(&self, id: u16) -> Option<&'a [u8; ENTRY]> {
        let entry = self.list.as_chunks::<ENTRY>().0.get(usize::from(id))?;
        entry.iter().any(|&byte| byte != 0).then_some(entry)
    }

    fn name(&self, entry: &[u8; ENTRY]) -> &'a [u8] {
        let name = self.names.get(usize::from(entry[11]) * NAME..).unwrap_or_default();
        until_nought(&name[..NAME.min(name.len())])
    }

    fn record(&self, entry: &[u8; ENTRY]) -> Option<&'a [u8; PARAGRAPH]> {
        self.styles.item(word(entry, 8)).filter(|_| word(entry, 8) != 0)?.data.first_chunk()
    }

    /// The record of a paragraph style. One without a record is as the first of the same name that has one.
    fn paragraph(&self, id: u16, budget: &mut Budget) -> Result<Option<Named<'a>>, Error> {
        let Some(entry) = self.entry(id) else { return Ok(None) };
        let name = self.name(entry);
        if let Some(record) = self.record(entry) {
            return Ok(Some((id, name, record)));
        }
        budget.work(self.list.len())?;
        let mut others = (0..=u16::MAX).zip(self.list.as_chunks::<ENTRY>().0);
        Ok(others.find_map(|(id, other)| {
            let record = self.record(other).filter(|_| other[11] == entry[11])?;
            Some((id, name, record))
        }))
    }

    /// The frame style with this number, which is that of its item.
    pub(crate) fn frame(&self, item: u16) -> Option<FrameStyle> {
        let data: &[u8; FRAME] = self.styles.item(item)?.data.first_chunk()?;
        let [left, top, right, bottom] = [10, 12, 14, 16].map(|at| length(word(data, at)));
        // The lines at the four sides, the first of a pair only.
        let has_line = (0..4).any(|side| word(data, 32 + 10 * side) != 0);
        Some(FrameStyle {
            margins: Sides { top, right, bottom, left },
            columns: u16::from(data[26] & 0x3f).max(1),
            gap: length(word(data, 81)),
            is_drawn: has_line || data[18..21] != [0xff; 3] && data[21] >> 4 != 0,
        })
    }

    /// What is said of a font.
    fn letters(&self, number: u8) -> Option<(Letters, Font)> {
        let place = self.font_places.get(2 * usize::from(number)..).filter(|rest| rest.len() >= 2)?;
        let bytes = until_nought(self.font_names.get(usize::from(word(place, 0))..)?);
        let (name, set) = windows_font::name(bytes);
        let name = name.trim();
        if name.is_empty() || name.contains(char::is_control) {
            return None;
        }
        let entries = self.fonts.get(4..).unwrap_or_default().as_chunks::<FONT>().0;
        let known = entries.iter().take(256).find(|entry| entry[41] == number);
        let (family, kind) = known.map_or((0, 0), |entry| (entry[39], entry[40]));
        let has_signs = kind == SIGNS || windows_font::has_signs(name);
        let set = if kind == PC { PC_SET } else { set.unwrap_or(WINDOWS_WEST) };
        let name: Arc<str> = name.into();
        let font = Font {
            name: name.clone(),
            family: FontFamily::from_windows(family >> 4),
            is_fixed: match family & 3 {
                1 => Some(true),
                2 => Some(false),
                _ => None,
            },
            other: None,
        };
        Some((Letters { name, set, has_signs }, font))
    }
}

impl Reader<'_> {
    /// The font with this number.
    pub(crate) fn font(&mut self, number: u8) -> Result<Option<Letters>, Error> {
        if let Some(known) = self.fonts.get(&number) {
            return Ok(known.clone());
        }
        self.budget.work(self.sheet.fonts.len().min(256 * FONT))?;
        let found = self.sheet.letters(number).map(|(letters, font)| {
            if !self.document.fonts.iter().any(|known| known.name == font.name) {
                self.document.fonts.push(font);
            }
            letters
        });
        if found.is_none() {
            self.lose(What::Font, How::Dropped);
        }
        self.fonts.insert(number, found.clone());
        Ok(found)
    }

    /// What the paragraph style with this number says.
    pub(crate) fn look(&mut self, id: u16) -> Result<Arc<Look>, Error> {
        if let Some(known) = self.looks.get(&id) {
            return Ok(known.clone());
        }
        self.budget.memory(size_of::<Look>() + 64 * size_of::<TabStop>())?;
        let mut look = Look::default();
        match self.sheet.paragraph(id, &mut self.budget)? {
            Some((id, name, record)) => {
                look = self.read_look(record)?;
                // A change of a style has the same name, and says which one it is of.
                let base = word(record, 2);
                let is_change = base != id
                    && self
                        .sheet
                        .entry(base)
                        .is_some_and(|entry| !name.is_empty() && self.sheet.name(entry) == name);
                look.id = self.named_style(if is_change { base } else { id }, true)?;
            }
            None => self.lose(What::Style, How::Dropped),
        }
        let look = Arc::new(look);
        self.looks.insert(id, look.clone());
        Ok(look)
    }

    /// The style of the document for a style with a name. `is_first` is whether it may say what it is based on.
    fn named_style(&mut self, id: u16, is_first: bool) -> Result<Option<StyleId>, Error> {
        let Some((id, name, record)) = self.sheet.paragraph(id, &mut self.budget)? else { return Ok(None) };
        if let Some(&known) = self.named.get(&id) {
            return Ok(Some(known));
        }
        let look = self.read_look(record)?;
        let base = word(record, 2);
        // Only one step, for that is all there is, and so there is no circle.
        let is_based = is_first
            && base != id
            && self
                .sheet
                .paragraph(base, &mut self.budget)?
                .is_some_and(|(_, _, record)| word(record, 2) == base);
        let based_on = if is_based { self.named_style(base, false)? } else { None };
        let (chars, paras) = match based_on {
            Some(base) => {
                (self.document.chars_of_style(Some(base)), self.document.paras_of_style(Some(base)))
            }
            None => Default::default(),
        };
        self.budget.memory(2 * size_of::<docmeleon_text::Style>())?;
        let own = StyleId(self.document.styles.len() as u32);
        self.document.styles.push(docmeleon_text::Style {
            name: clean(&charset::decode(WINDOWS_WEST, name)),
            based_on,
            chars: look.chars.without(&chars),
            paras: look.paras.without(&paras),
            ..docmeleon_text::Style::default()
        });
        self.named.insert(id, own);
        Ok(Some(own))
    }

    fn read_look(&mut self, record: &[u8; PARAGRAPH]) -> Result<Look, Error> {
        let (size, font) = (word(record, 0x18), record[0x21]);
        let tracking = match word(record, 4) as i16 {
            NO_TRACKING => 0,
            tracking => tracking,
        };
        let name = self.font(font)?.map(|letters| letters.name);
        let chars = CharProps {
            font: name,
            size: (size != 0).then(|| length(size)),
            bold: Some(word(record, 0x1c) >= BOLD),
            italic: Some(record[0x1e] >> 3 & 3 == 2),
            underline: Some(underline(record[0x1e] & 7)),
            color: Some(color([record[0x14], record[0x15], record[0x16]])),
            spacing: Some(spacing(size, tracking)),
            ..CharProps::default()
        };
        let place = word(record, 0x46);
        let has_room = word(record, 0x44) > place;
        let kind = match (record[0x4b] & 0x0f, record[0x3b] & 2) {
            (1, _) => Some(MarkKind::Bullet('•')),
            (2, _) => Some(MarkKind::Bullet('◦')),
            (3, _) => Some(MarkKind::Bullet('▪')),
            (4, _) => Some(MarkKind::Bullet('▫')),
            (5, _) => Some(MarkKind::Bullet('–')),
            (_, 2) => Some(MarkKind::Number(word(record, 0x30), (record[0x3b] >> 4 & 7).saturating_sub(1))),
            _ => None,
        };
        // They are as wide as the column, as the paragraph, or have a length of their own.
        let is_indented = word(record, 0x40) != 0 || word(record, 0x42) != 0;
        let is_other = |line: &[u8]| {
            word(line, 4) != 0
                && match line[10] & 0x0f {
                    0 => is_indented,
                    1 => false,
                    _ => true,
                }
        };
        Ok(Look {
            id: None,
            chars,
            paras: paras(record, kind.map(|_| place)),
            size,
            tracking,
            font,
            mark: kind.map(|kind| Mark { kind, has_room }),
            has_drop_cap: record[0x36] & 0x0f != 0,
            has_other_line: is_other(&record[0x4d..0x5a]) || is_other(&record[0x5a..0x67]),
            starts_column: record[0x38] & 1 != 0,
        })
    }
}

/// How a paragraph stands. One with a mark before it begins at the mark.
fn paras(record: &[u8; PARAGRAPH], mark: Option<u16>) -> ParaProps {
    let at = |at| length(word(record, at));
    let left = at(0x40);
    let first = mark.unwrap_or(word(record, 0x44));
    let (size, line) = (word(record, 0x18), word(record, 0x1a));
    let line_spacing = match line {
        0 => LineSpacing::default(),
        // The program makes a line 1.2 times as high as the letters. What is set closer has to be so.
        _ if u32::from(line) * 10 < u32::from(size) * 12 => LineSpacing::Exactly(length(line)),
        _ => LineSpacing::AtLeast(length(line)),
    };
    ParaProps {
        alignment: Some(alignment(record[0x38] >> 4 & 3)),
        left: Some(left),
        right: Some(at(0x42)),
        first_line: Some(length(first) - left),
        above: Some(at(0x3c)),
        below: Some(at(0x3e)),
        line_spacing: Some(line_spacing),
        tabs: Some(tabs(&record[0x70..])),
        keep_together: Some(record[0x38] & 8 == 0),
        keep_with_next: Some(record[0x38] & 2 != 0),
        page_break_before: Some(record[0x38] & 4 != 0),
        borders: Some(borders(record)),
        ..ParaProps::default()
    }
}

/// The own stops of a style. The usual ones, at each half inch, need not be said.
fn tabs(record: &[u8]) -> Vec<TabStop> {
    let stops = record.as_chunks::<4>().0.iter().filter(|stop| stop[2] & 0x0f != 0);
    let tabs: Vec<TabStop> = stops
        .map(|stop| TabStop {
            position: length(word(stop, 0)),
            kind: match stop[2] & 0x0f {
                2 => TabKind::Right,
                3 => TabKind::Center,
                4 => TabKind::Decimal,
                _ => TabKind::Left,
            },
            leader: match stop[2] >> 4 {
                0 => TabLeader::None,
                1 => TabLeader::Dots,
                _ => TabLeader::Line,
            },
        })
        .collect();
    let usual = (1..).map(|n| TabStop { position: Length::new(n * DEFAULT_TAB, UNIT), ..TabStop::default() });
    if tabs.iter().zip(usual).all(|(own, usual)| *own == usual) { Vec::new() } else { tabs }
}

fn borders(record: &[u8; PARAGRAPH]) -> Borders {
    let color = color([record[0x6b], record[0x6c], record[0x6d]]);
    let line = |at: usize| border(word(record, at), word(record, at + 4), color);
    let around = border(word(record, 0x67), 0, color);
    let (above, below) = (line(0x51), line(0x5e));
    let room = |at: usize, line: Option<Border>| line.map_or(Length::ZERO, |_| length(word(record, at)));
    Borders {
        sides: Sides { top: above.or(around), right: around, bottom: below.or(around), left: around },
        between: None,
        room: Sides { top: room(0x53, above), bottom: room(0x60, below), ..Sides::default() },
    }
}

/// A line of this thickness, or two of them.
pub(crate) fn border(first: u16, second: u16, color: Color) -> Option<Border> {
    let kind = if second == 0 { BorderKind::Single } else { BorderKind::Double };
    (first != 0).then(|| Border { kind, width: length(first.saturating_add(second)), color })
}

pub(crate) fn alignment(kind: u8) -> Alignment {
    match kind {
        1 => Alignment::Right,
        2 => Alignment::Justify,
        3 => Alignment::Center,
        _ => Alignment::Left,
    }
}

pub(crate) fn underline(kind: u8) -> Underline {
    match kind {
        2 => Underline::Single,
        3 => Underline::Double,
        _ => Underline::None,
    }
}

/// Black is the colour of what has none.
pub(crate) fn color(parts: [u8; 3]) -> Color {
    if parts == [0; 3] { Color::Auto } else { Color::Rgb(Rgb::from_bytes(parts)) }
}

/// Room between letters of a size in tenths of a point, in thousandths of it.
fn spacing(size: u16, tracking: i16) -> Length {
    Length::new(i64::from(size) * i64::from(tracking), Unit::per_inch(720_000))
}

/// Text without characters that are no letters.
pub(crate) fn clean(text: &str) -> String {
    text.trim().chars().filter(|c| !c.is_control()).collect()
}

/// What codes in the text say beyond the style of the paragraph. They go on until others come, also in the next paragraph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) font: Option<u8>,
    pub(crate) size: Option<u16>,
    pub(crate) italic: Option<bool>,
    pub(crate) weight: Option<u16>,
    pub(crate) underline: Option<u8>,
    pub(crate) tracking: Option<i16>,
    pub(crate) strike: Option<bool>,
    pub(crate) color: Option<[u8; 3]>,
    pub(crate) alignment: Option<u8>,
    /// How often up, or down if negative.
    pub(crate) raised: i8,
}

impl Said {
    /// How letters look with it in a paragraph of this style; `name` is the font's.
    pub(crate) fn over(&self, look: &Look, letters: Option<&Letters>) -> CharProps {
        let mut chars = look.chars.clone();
        if self.font.is_some() {
            chars.font = letters.map(|letters| letters.name.clone());
        }
        if let Some(size) = self.size {
            chars.size = Some(length(size));
        }
        if self.size.is_some() || self.tracking.is_some() {
            let tracking = self.tracking.unwrap_or(look.tracking);
            chars.spacing = Some(spacing(self.size.unwrap_or(look.size), tracking));
        }
        chars.italic = self.italic.or(chars.italic);
        chars.bold = self.weight.map(|weight| weight >= BOLD).or(chars.bold);
        chars.underline = self.underline.map(underline).or(chars.underline);
        chars.color = self.color.map(color).or(chars.color);
        chars.strike = self.strike.map(|on| if on { Strike::Single } else { Strike::None });
        chars.position = match self.raised {
            0 => None,
            1.. => Some(docmeleon_text::Position::Super),
            _ => Some(docmeleon_text::Position::Sub),
        };
        chars
    }
}

/// The colour behind the cells of a row or a column.
pub(crate) fn fill(data: &[u8], at: usize) -> Color {
    let parts = [byte(data, at), byte(data, at + 1), byte(data, at + 2)];
    // White is what is behind everything.
    if parts == [0xff; 3] || data.len() < at + 3 { Color::Auto } else { Color::Rgb(Rgb::from_bytes(parts)) }
}
