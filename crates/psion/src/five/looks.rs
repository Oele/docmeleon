//! How characters look and paragraphs stand: lists of codes, each with what it says.

use std::borrow::Cow;

use docmeleon_core::{Color, Length, Rgb};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, CharProps, LineSpacing, ParaProps, Position, Sides, Strike,
    TabKind, TabStop, Underline,
};

use crate::bytes::Bytes;

/// The letters of the program are those of Windows in Western Europe.
pub(crate) const LETTERS: u16 = 1252;

/// Letters as text. Those of a font with signs are what programs have for them, by their numbers.
pub(crate) fn decode(letters: &[u8], has_signs: bool) -> Cow<'_, str> {
    if !has_signs {
        return charset::decode(LETTERS, letters);
    }
    let sign = |&byte: &u8| char::from_u32(0xf000 + u32::from(byte)).filter(|_| byte > b' ');
    Cow::Owned(letters.iter().map(|byte| sign(byte).unwrap_or(' ')).collect())
}

/// How far tab stops are apart where nothing says it.
pub(crate) const USUAL_TABS: Length = Length::twips(360);

/// How paragraphs stand, as far as one place in the file says it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stands {
    background: Option<Color>,
    left: Option<Length>,
    right: Option<Length>,
    first_line: Option<Length>,
    alignment: Option<Alignment>,
    line: Option<Length>,
    is_exact: Option<bool>,
    above: Option<Length>,
    below: Option<Length>,
    keep_together: Option<bool>,
    keep_with_next: Option<bool>,
    starts_page: Option<bool>,
    has_widows: Option<bool>,
    /// The room between the lines around it and the text.
    room: Option<Length>,
    /// Above, below, left and right.
    borders: [Option<Option<Border>>; 4],
    pub(crate) bullet: Option<Option<Bullet>>,
    pub(crate) tab_width: Option<Length>,
    /// Tab stops; one without a kind takes one of the style away.
    tabs: Vec<(Length, Option<TabKind>)>,
}

/// A sign before a paragraph.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Bullet {
    pub(crate) size: Length,
    pub(crate) sign: u8,
    /// The text stands beside it.
    pub(crate) is_beside: bool,
    pub(crate) color: Color,
    pub(crate) font: String,
}

/// A list that has been read.
#[derive(Clone, Debug, Default)]
pub(crate) struct Said<T> {
    pub(crate) what: T,
    /// Something in it is not known, and what came after it was not read.
    pub(crate) is_cut: bool,
}

/// The most that a letter is high.
const MOST_SIZE: i64 = 1638 * 20;

fn length(code: &mut Bytes<'_>) -> Option<Length> {
    // Those below zero are written as such.
    code.long().map(|twips| Length::twips((twips as i32).into()))
}

fn size(code: &mut Bytes<'_>) -> Option<Length> {
    code.long().map(|twips| Length::twips(i64::from(twips).clamp(1, MOST_SIZE)))
}

fn color(code: &mut Bytes<'_>) -> Option<Color> {
    code.take(3).map(|rgb| Color::Rgb(Rgb::from_bytes([rgb[0], rgb[1], rgb[2]])))
}

/// The colour of letters and lines, of which black is what is meant without one.
fn ink(code: &mut Bytes<'_>) -> Option<Color> {
    color(code).map(|color| if color == Color::Rgb(Rgb::BLACK) { Color::Auto } else { color })
}

/// The colour behind something, of which white is what is meant without one.
fn paper(code: &mut Bytes<'_>) -> Option<Color> {
    color(code).map(|color| if color == Color::Rgb(Rgb::WHITE) { Color::Auto } else { color })
}

fn is_on(code: &mut Bytes<'_>) -> Option<bool> {
    code.byte().map(|on| on != 0)
}

/// The name of a font, and the number of the one on the screen for it.
fn font(code: &mut Bytes<'_>) -> Option<(String, u8)> {
    let len = usize::from(code.byte()?);
    let (screen, name) = code.take(len)?.split_last()?;
    Some((charset::decode(LETTERS, name).into_owned(), *screen))
}

fn border(code: &mut Bytes<'_>) -> Option<Option<Border>> {
    let kind = code.byte()?;
    let width = code.long()?;
    let color = ink(code)?;
    code.byte()?;
    let kind = match kind {
        0 => return Some(None),
        2 => BorderKind::Double,
        3 => BorderKind::Dotted,
        4..=6 => BorderKind::Dashed,
        _ => BorderKind::Single,
    };
    Some(Some(Border { kind, width: Length::twips(i64::from(width).clamp(1, 120)), color }))
}

impl Stands {
    /// Reads a list with its length.
    pub(crate) fn read(from: &mut Bytes<'_>) -> Option<Said<Stands>> {
        let mut list = from.part()?;
        let mut what = Stands::default();
        while !list.is_empty() {
            let rest = list.rest();
            if what.take(&mut list).is_none() {
                // Some programs count more bytes than they fill.
                return Some(Said { what, is_cut: rest.iter().any(|&byte| byte != 0) });
            }
        }
        Some(Said { what, is_cut: false })
    }

    fn take(&mut self, list: &mut Bytes<'_>) -> Option<()> {
        match list.byte()? {
            0x01 => self.background = Some(paper(list)?),
            0x02 => self.left = Some(length(list)?),
            0x03 => self.right = Some(length(list)?),
            0x04 => self.first_line = Some(length(list)?),
            0x05 => {
                self.alignment = Some(match list.byte()? {
                    1 => Alignment::Center,
                    2 => Alignment::Right,
                    3 => Alignment::Justify,
                    _ => Alignment::Left,
                })
            }
            // Where it stands in a cell of a spreadsheet, and whether its lines are filled there.
            0x06 | 0x0f => _ = list.byte()?,
            0x07 => self.line = Some(length(list)?.max(Length::ZERO)),
            0x08 => self.is_exact = Some(is_on(list)?),
            0x09 => self.above = Some(length(list)?.max(Length::ZERO)),
            0x0a => self.below = Some(length(list)?.max(Length::ZERO)),
            0x0b => self.keep_together = Some(is_on(list)?),
            0x0c => self.keep_with_next = Some(is_on(list)?),
            0x0d => self.starts_page = Some(is_on(list)?),
            0x0e => self.has_widows = Some(is_on(list)?),
            0x10 => self.room = Some(length(list)?.max(Length::ZERO)),
            code @ 0x11..=0x14 => self.borders[usize::from(code - 0x11)] = Some(border(list)?),
            0x15 => {
                let len = usize::from(list.byte()?);
                let bullet = list.take(len)?;
                self.bullet = Some(Bytes::at(bullet, 0).and_then(Bullet::read));
            }
            0x16 => self.tab_width = Some(length(list)?),
            0x17 => {
                let position = length(list)?;
                let kind = match list.byte()? {
                    0 => None,
                    2 => Some(TabKind::Center),
                    3 => Some(TabKind::Right),
                    _ => Some(TabKind::Left),
                };
                self.tabs.push((position, kind));
            }
            _ => return None,
        }
        Some(())
    }

    /// How many bytes a copy takes.
    pub(crate) fn len(&self) -> usize {
        let font = self.bullet.iter().flatten().map(|bullet| bullet.font.len()).sum::<usize>();
        size_of::<Stands>() + self.tabs.len() * size_of::<(Length, TabStop)>() + font
    }

    /// What is said here, and where nothing is, what `base` says.
    pub(crate) fn over(&self, base: &Stands) -> Stands {
        let mut tabs: Vec<_> = base.tabs.clone();
        tabs.retain(|(at, _)| !self.tabs.iter().any(|(own, _)| own == at));
        tabs.extend(&self.tabs);
        tabs.sort_unstable_by_key(|(at, _)| *at);
        let borders = [0, 1, 2, 3].map(|side| self.borders[side].or(base.borders[side]));
        Stands {
            background: self.background.or(base.background),
            left: self.left.or(base.left),
            right: self.right.or(base.right),
            first_line: self.first_line.or(base.first_line),
            alignment: self.alignment.or(base.alignment),
            line: self.line.or(base.line),
            is_exact: self.is_exact.or(base.is_exact),
            above: self.above.or(base.above),
            below: self.below.or(base.below),
            keep_together: self.keep_together.or(base.keep_together),
            keep_with_next: self.keep_with_next.or(base.keep_with_next),
            starts_page: self.starts_page.or(base.starts_page),
            has_widows: self.has_widows.or(base.has_widows),
            room: self.room.or(base.room),
            borders,
            bullet: self.bullet.clone().or_else(|| base.bullet.clone()),
            tab_width: self.tab_width.or(base.tab_width),
            tabs,
        }
    }

    /// The sign before the paragraph, if this with all that it is over has one.
    pub(crate) fn sign(&self) -> Option<&Bullet> {
        self.bullet.as_ref()?.as_ref()
    }

    /// The properties of which something is said here. `full` is this over all that it is over.
    pub(crate) fn props(&self, full: &Stands) -> ParaProps {
        let has_line = self.line.is_some() || self.is_exact.is_some();
        let has_borders = self.room.is_some() || self.borders.iter().any(Option::is_some);
        let has_bullet = self.bullet.is_some();
        let has_edge = self.left.is_some() || self.first_line.is_some() || has_bullet;
        let [left, first_line] = full.edges();
        ParaProps {
            alignment: self.alignment,
            left: has_edge.then_some(left),
            right: self.right,
            first_line: has_edge.then_some(first_line),
            above: self.above,
            below: self.below,
            line_spacing: has_line.then(|| match full.line {
                Some(line) if line > Length::ZERO && full.is_exact == Some(true) => {
                    LineSpacing::Exactly(line)
                }
                Some(line) if line > Length::ZERO => LineSpacing::AtLeast(line),
                _ => LineSpacing::default(),
            }),
            tabs: (!self.tabs.is_empty()).then(|| full.stops()),
            keep_together: self.keep_together,
            keep_with_next: self.keep_with_next,
            page_break_before: self.starts_page,
            widow_control: self.has_widows.map(|has| !has),
            borders: has_borders.then(|| {
                let [top, bottom, left, right] = full.borders.map(Option::flatten);
                let sides = Sides { top, right, bottom, left };
                let room = full.room.unwrap_or(Length::ZERO);
                Borders { sides, between: None, room: sides.map(|side| side.map_or(Length::ZERO, |_| room)) }
            }),
            background: self.background,
            ..ParaProps::default()
        }
    }

    /// Its own tab stops.
    pub(crate) fn stops(&self) -> Vec<TabStop> {
        let of = |kind, position| TabStop { position, kind, ..TabStop::default() };
        self.tabs.iter().filter_map(|&(position, kind)| Some(of(kind?, position))).collect()
    }

    /// The left edge and the start of the first line, from that. The text beside a sign starts where the more indented of the two
    /// is, and the sign where the other one is.
    fn edges(&self) -> [Length; 2] {
        let [left, first] = [self.left, self.first_line].map(Option::unwrap_or_default);
        if self.sign().is_some_and(|bullet| bullet.is_beside) && first > Length::ZERO {
            [left + first, Length::ZERO - first]
        } else {
            [left, first]
        }
    }
}

impl Bullet {
    fn read(mut code: Bytes<'_>) -> Option<Bullet> {
        let size = size(&mut code)?;
        let sign = code.byte()?;
        let is_beside = is_on(&mut code)?;
        let color = ink(&mut code)?;
        let (font, _) = font(&mut code)?;
        Some(Bullet { size, sign, is_beside, color, font })
    }
}

/// Reads a list of how characters look, with its length. Fonts that it names are told, with the number of the one on the screen.
pub(crate) fn chars(from: &mut Bytes<'_>, mut tell: impl FnMut(&str, u8)) -> Option<Said<CharProps>> {
    let mut list = from.part()?;
    let mut what = CharProps::default();
    while !list.is_empty() {
        let rest = list.rest();
        if take_look(&mut what, &mut list, &mut tell).is_none() {
            return Some(Said { what, is_cut: rest.iter().any(|&byte| byte != 0) });
        }
    }
    Some(Said { what, is_cut: false })
}

fn take_look(look: &mut CharProps, list: &mut Bytes<'_>, tell: &mut impl FnMut(&str, u8)) -> Option<()> {
    match list.byte()? {
        0x19 => look.color = Some(ink(list)?),
        0x1c => look.size = Some(size(list)?),
        0x1d => look.italic = Some(is_on(list)?),
        0x1e => look.bold = Some(is_on(list)?),
        0x1f => {
            look.position = Some(match list.byte()? {
                1 => Position::Super,
                2 => Position::Sub,
                _ => Position::Normal,
            })
        }
        0x20 => look.underline = Some(if is_on(list)? { Underline::Single } else { Underline::None }),
        0x21 => look.strike = Some(if is_on(list)? { Strike::Single } else { Strike::None }),
        0x22 => {
            let (name, screen) = font(list)?;
            tell(&name, screen);
            look.font = Some(name.into());
        }
        // What comes with text of other programs, such as a colour behind it. Word shows nothing of it.
        0x1a => _ = list.take(3)?,
        0x18 | 0x1b | 0x23 | 0x24 => _ = list.byte()?,
        _ => return None,
    }
    Some(())
}
