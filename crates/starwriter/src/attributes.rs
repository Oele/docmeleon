//! What a file says of how its characters, paragraphs, frames and pages look.
//!
//! What each number means was found by changing files and looking at what LibreOffice then shows.

use docmeleon_core::{Color, How, Length, Rgb, What};
use docmeleon_packing::language;
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Capitals, CharProps, Font, FontFamily, LineSpacing, Lines,
    ParaProps, Position, Sides, Strike, TabKind, TabLeader, TabStop, Underline,
};

use crate::bytes::Bytes;
use crate::letters::{self, Names};
use crate::pool::Attribute;

/// Numbers of what attributes are about, where more than one place needs them.
pub(crate) mod id {
    pub(crate) const FONT: u16 = 0x1006;
    pub(crate) const LINK: u16 = 0x2000;
    pub(crate) const REFERENCE: u16 = 0x2002;
    pub(crate) const INDEX: u16 = 0x2003;
    pub(crate) const CHARACTER_STYLE: u16 = 0x2004;
    pub(crate) const FIELD: u16 = 0x3000;
    pub(crate) const FRAME: u16 = 0x3001;
    pub(crate) const NOTE: u16 = 0x3002;
    pub(crate) const SOFT_HYPHEN: u16 = 0x3003;
    pub(crate) const HARD_SPACE: u16 = 0x3004;
    pub(crate) const TABS: u16 = 0x4005;
    pub(crate) const SIZE: u16 = 0x5001;
    pub(crate) const BESIDE: u16 = 0x5003;
    pub(crate) const ABOVE: u16 = 0x5004;
    pub(crate) const TEXT: u16 = 0x5007;
    pub(crate) const HEADER: u16 = 0x5008;
    pub(crate) const FOOTER: u16 = 0x5009;
    pub(crate) const DOWN: u16 = 0x500e;
    pub(crate) const ACROSS: u16 = 0x500f;
    pub(crate) const ANCHOR: u16 = 0x5010;
    pub(crate) const BACKGROUND: u16 = 0x5011;
    pub(crate) const BORDERS: u16 = 0x5012;
    pub(crate) const COLUMNS: u16 = 0x5015;
    pub(crate) const CROP: u16 = 0x6000;
}

/// The text goes on with pages of another style, or not if it names none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NewPage {
    pub(crate) style: Option<String>,
    /// The number of its first page.
    pub(crate) number: Option<u32>,
}

/// What a style, a paragraph or a stretch of text says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) chars: CharProps,
    pub(crate) paras: ParaProps,
    /// Whether its font has signs instead of letters, if it says which font.
    pub(crate) has_signs: Option<bool>,
    /// How much higher letters are, in percents of their size.
    pub(crate) raised: Option<i64>,
    /// Whether a column starts here.
    pub(crate) column: Option<bool>,
    /// Which style pages have from here on.
    pub(crate) page: Option<NewPage>,
    /// The name of its numbering, which is empty for none.
    pub(crate) numbering: Option<String>,
}

impl Look {
    /// What is said here, and where nothing is, what `base` says.
    pub(crate) fn over(&self, base: &Look) -> Look {
        Look {
            chars: self.chars.over(&base.chars),
            paras: self.paras.over(&base.paras),
            has_signs: self.has_signs.or(base.has_signs),
            raised: self.raised.or(base.raised),
            column: self.column.or(base.column),
            page: self.page.clone().or_else(|| base.page.clone()),
            numbering: self.numbering.clone().or_else(|| base.numbering.clone()),
        }
    }
}

impl Look {
    /// What it says of paragraphs, with the places of tab stops counted from the edge of the text. Files count them from where
    /// the paragraph begins.
    pub(crate) fn paras_from_edge(&self) -> ParaProps {
        let mut paras = self.paras.clone();
        if let (Some(tabs), Some(left)) = (&mut paras.tabs, paras.left) {
            for tab in tabs {
                tab.position = tab.position + left;
            }
        }
        paras
    }
}

/// What came of an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// It says something that a document can say.
    Yes,
    /// It does not, or not wholly.
    Lost(What, How),
    /// This library does not know it.
    Unknown,
    /// It is shorter than it should be.
    Broken,
}

/// A colour: one of the sixteen, or its three parts.
pub(crate) fn color(bytes: &mut Bytes<'_>) -> Option<Rgb> {
    const DARK: u8 = 0x80;
    const SIXTEEN: [[u8; 3]; 16] = [
        [0, 0, 0],
        [0, 0, DARK],
        [0, DARK, 0],
        [0, DARK, DARK],
        [DARK, 0, 0],
        [DARK, 0, DARK],
        [DARK, DARK, 0],
        [DARK; 3],
        [0xc0; 3],
        [0, 0, 0xff],
        [0, 0xff, 0],
        [0, 0xff, 0xff],
        [0xff, 0, 0],
        [0xff, 0, 0xff],
        [0xff, 0xff, 0],
        [0xff; 3],
    ];
    let name = bytes.word()?;
    if name & 0x8000 == 0 {
        return Some(Rgb::from_bytes(SIXTEEN.get(usize::from(name)).copied().unwrap_or_default()));
    }
    // Parts of eight bits are stored in both ways: with the lower eight empty, or the same as the upper.
    let part = |word: u16| if word & 0xff == 0 { (word >> 8) * 257 } else { word };
    let parts = [bytes.word()?, bytes.word()?, bytes.word()?];
    let [red, green, blue] = parts.map(part);
    Some(Rgb { red, green, blue })
}

/// The colour behind something. None if it says something that is not known; `Some(None)` if there is nothing behind it.
pub(crate) fn background(attribute: &Attribute<'_>) -> Option<Option<Rgb>> {
    let mut bytes = Bytes(attribute.data);
    let is_clear = bytes.byte()? != 0;
    let front = color(&mut bytes)?;
    color(&mut bytes)?;
    // Other numbers are patterns and pictures.
    match bytes.byte()? {
        1 if !is_clear => Some(Some(front)),
        0 | 1 => Some(None),
        _ => None,
    }
}

/// The lines around something, and the room between them and what is in them.
pub(crate) fn borders(attribute: &Attribute<'_>) -> Option<(Sides<Option<Border>>, Sides<Length>)> {
    const END: u8 = 4;
    const ROOM_OF_EACH: u8 = 0x10;
    let mut bytes = Bytes(attribute.data);
    let mut sides = Sides::default();
    let mut room = [i64::from(bytes.word()?); 4];
    loop {
        let side = bytes.byte()?;
        if side & 15 >= END {
            if side & ROOM_OF_EACH != 0 {
                for own in &mut room {
                    *own = bytes.word()?.into();
                }
            }
            break;
        }
        let color = Color::Rgb(color(&mut bytes)?);
        let [outer, inner, _] = [bytes.word()?, bytes.word()?, bytes.word()?];
        let kind = if inner > 0 { BorderKind::Double } else { BorderKind::Single };
        let line = (outer > 0).then_some(Border { kind, width: Length::twips(outer.into()), color });
        match side & 15 {
            0 => sides.top = line,
            1 => sides.left = line,
            2 => sides.right = line,
            _ => sides.bottom = line,
        }
    }
    let [top, left, right, bottom] = room.map(Length::twips);
    Some((sides, Sides { top, right, bottom, left }))
}

/// Left and right edges, and where a first line starts from there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Beside {
    pub(crate) left: i64,
    pub(crate) right: i64,
    pub(crate) first: i64,
}

pub(crate) fn beside(attribute: &Attribute<'_>) -> Option<Beside> {
    let mut bytes = Bytes(attribute.data);
    // Each length has a part of what the style below it says after it.
    let mut length = || {
        let length = bytes.word()?;
        bytes.word()?;
        Some(length)
    };
    let (edge, right, first) = (length()?, length()?, length()?);
    let first = i64::from(first as i16);
    // Where the text is, which is further in than the edge if the first line hangs out.
    let left = bytes.word().map_or_else(|| i64::from(edge) - first.min(0), i64::from);
    Some(Beside { left, right: right.into(), first })
}

/// Room above and below.
pub(crate) fn above(attribute: &Attribute<'_>) -> Option<[i64; 2]> {
    let mut bytes = Bytes(attribute.data);
    let above = bytes.word()?;
    bytes.word()?;
    Some([above.into(), bytes.word()?.into()])
}

/// How wide and high something is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Size {
    pub(crate) is_exact: bool,
    /// Its height is that of what is in it, whatever is said here.
    pub(crate) is_open: bool,
    pub(crate) width: i64,
    pub(crate) height: i64,
}

pub(crate) fn size(attribute: &Attribute<'_>) -> Option<Size> {
    let mut bytes = Bytes(attribute.data);
    let kind = bytes.byte()?;
    let most = |n: i64| n.clamp(0, 200_000);
    Some(Size {
        is_exact: kind == 1,
        is_open: kind == 0,
        width: most(bytes.int()?),
        height: most(bytes.int()?),
    })
}

/// Where something stands: how far, and what that is counted from.
pub(crate) fn place(attribute: &Attribute<'_>) -> Option<(i64, u8)> {
    let mut bytes = Bytes(attribute.data);
    Some((bytes.int()?, bytes.byte()?))
}

/// The tab stops, and how far those are apart that are there by themselves.
fn tabs(data: &[u8]) -> Option<(Vec<TabStop>, Option<Length>)> {
    /// One that is there by itself.
    const USUAL: u8 = 4;
    let mut bytes = Bytes(data);
    let mut tabs = Vec::new();
    let mut usual = None;
    for _ in 0..bytes.byte()? {
        let (position, kind) = (Length::twips(bytes.int()?), bytes.byte()?);
        let (_, fill) = (bytes.byte()?, bytes.byte()?);
        let kind = match kind {
            0 => TabKind::Left,
            1 => TabKind::Right,
            2 => TabKind::Center,
            3 => TabKind::Decimal,
            USUAL => {
                usual.get_or_insert(position);
                continue;
            }
            _ => TabKind::Left,
        };
        let leader = match fill {
            b'.' => TabLeader::Dots,
            b'-' => TabLeader::Hyphens,
            b'_' => TabLeader::Line,
            b'=' => TabLeader::Equals,
            0xb7 => TabLeader::MiddleDots,
            _ => TabLeader::None,
        };
        tabs.push(TabStop { position, kind, leader });
    }
    Some((tabs, usual.filter(|&step| step > Length::ZERO)))
}

/// How far tab stops are apart that are there by themselves.
pub(crate) fn usual_tab(attribute: &Attribute<'_>) -> Option<Length> {
    tabs(attribute.data)?.1
}

/// A font: its name and what else is said of it, and whether it has signs.
pub(crate) fn font(attribute: &Attribute<'_>, set: u8) -> Option<(Font, bool)> {
    let mut bytes = Bytes(attribute.data);
    let (family, pitch, own_set) = (bytes.byte()?, bytes.byte()?, bytes.byte()?);
    // More than one may be named, the best one first.
    let names = letters::text(set, bytes.words()?);
    let name = names.split(';').next().unwrap_or_default().trim();
    let mut font = Font::by_name(name);
    let family = match family {
        1 => FontFamily::Decorative,
        2 => FontFamily::Modern,
        3 => FontFamily::Roman,
        4 => FontFamily::Script,
        5 => FontFamily::Swiss,
        _ => FontFamily::Unknown,
    };
    // Files often say it wrong of fonts that everybody knows.
    if font.family == FontFamily::Unknown && family != FontFamily::Unknown {
        font.family = family;
        font.is_fixed = Some(pitch).filter(|pitch| matches!(pitch, 1 | 2)).map(|pitch| pitch == 1);
    }
    let has_signs = letters::has_signs(name, own_set);
    Some((font, has_signs))
}

/// What an attribute is read with.
#[derive(Clone, Copy)]
pub(crate) struct With<'a> {
    /// The set of characters of the names in it.
    pub(crate) set: u8,
    pub(crate) names: &'a Names,
}

impl Look {
    /// Takes an attribute of characters or of a paragraph.
    pub(crate) fn take(&mut self, attribute: &Attribute<'_>, with: With<'_>) -> Taken {
        self.try_take(attribute, with).unwrap_or(Taken::Broken)
    }

    fn try_take(&mut self, attribute: &Attribute<'_>, with: With<'_>) -> Option<Taken> {
        let mut bytes = Bytes(attribute.data);
        let (chars, paras) = (&mut self.chars, &mut self.paras);
        let mut taken = Taken::Yes;
        let near = |what| Taken::Lost(what, How::Approximated);
        let gone = |what| Taken::Lost(what, How::Dropped);
        match attribute.id {
            0x1000 => {
                let case = bytes.byte()?;
                chars.capitals = Some(match case {
                    1 => Capitals::All,
                    4 => Capitals::Small,
                    _ => Capitals::None,
                });
                if case == 2 || case == 3 {
                    taken = gone(What::CharacterFormat);
                }
            }
            0x1002 => {
                // Black is what letters have of themselves.
                let own = color(&mut bytes)?;
                chars.color = Some(if own == Rgb::BLACK { Color::Auto } else { Color::Rgb(own) });
            }
            0x1003 => chars.outline = Some(bytes.byte()? != 0),
            0x1004 => {
                chars.strike = Some(match bytes.byte()? {
                    0 | 3 => Strike::None,
                    2 => Strike::Double,
                    kind => {
                        if kind > 3 {
                            taken = near(What::CharacterFormat);
                        }
                        Strike::Single
                    }
                });
            }
            0x1005 => {
                /// More than all of it is as high as the program likes.
                const BY_ITSELF: i64 = 100;
                let (size, rise) = (bytes.byte()?, bytes.short()?);
                self.raised = None;
                chars.position = Some(match rise {
                    0 => Position::Normal,
                    _ if rise > BY_ITSELF => Position::Super,
                    _ if rise < -BY_ITSELF => Position::Sub,
                    _ if size == 100 => {
                        self.raised = Some(rise);
                        Position::Normal
                    }
                    _ => {
                        taken = near(What::CharacterFormat);
                        if rise > 0 { Position::Super } else { Position::Sub }
                    }
                });
            }
            id::FONT => {
                let (font, has_signs) = font(attribute, with.set)?;
                if !font.name.is_empty() {
                    chars.font = Some(font.name);
                    self.has_signs = Some(has_signs);
                }
            }
            0x1007 => chars.size = Some(Length::twips(bytes.word()?.into())),
            0x1008 => chars.spacing = Some(Length::twips(bytes.short()?)),
            0x1009 => match bytes.word()? {
                0 | 0xff | 0x3ff => {}
                number => match language::name(number) {
                    Some(name) => chars.language = Some(name.into()),
                    None => taken = gone(What::Language),
                },
            },
            0x100a => chars.italic = Some(matches!(bytes.byte()?, 1 | 2)),
            0x100c => chars.shadow = Some(bytes.byte()? != 0),
            0x100d => {
                let (line, is_near) = underline(bytes.byte()?);
                chars.underline = Some(line);
                if is_near {
                    taken = near(What::CharacterFormat);
                }
            }
            0x100e => {
                /// The weight of letters that are neither thin nor bold, and the first that is bold.
                const BOLD: u8 = 7;
                chars.bold = Some(bytes.byte()? >= BOLD);
            }
            0x100f => {
                if bytes.byte()? != 0 && chars.underline == Some(Underline::Single) {
                    chars.underline = Some(Underline::Words);
                }
            }
            0x1010 => chars.kerning = (bytes.byte()? == 0).then_some(Length::ZERO),
            0x1011 => {
                if bytes.byte()? != 0 {
                    taken = gone(What::CharacterFormat);
                }
            }
            0x1014 => match background(attribute) {
                Some(behind) => chars.background = Some(behind.map_or(Color::Auto, Color::Rgb)),
                None => taken = gone(What::CharacterFormat),
            },
            0x4000 => {
                let (percent, leading) = (bytes.byte()?, i64::from(bytes.byte()? as i8));
                bytes.byte()?;
                let height = bytes.word()?;
                let (rule, between) = (bytes.byte()?, bytes.byte()?);
                paras.line_spacing = Some(match (rule, between) {
                    (1, _) if height > 0 => LineSpacing::Exactly(Length::twips(height.into())),
                    (_, 1) if percent > 0 => LineSpacing::Multiple(Lines::new(percent.into(), 100)),
                    (_, 2) if leading != 0 => {
                        // More room, as part of a line of twelve points.
                        taken = near(What::ParagraphFormat);
                        LineSpacing::Multiple(Lines::new((276 + leading).max(1) as u32, 276))
                    }
                    _ => LineSpacing::default(),
                });
            }
            0x4001 => {
                paras.alignment = Some(match bytes.byte()? {
                    1 => Alignment::Right,
                    2 | 4 => Alignment::Justify,
                    3 => Alignment::Center,
                    _ => Alignment::Left,
                });
            }
            0x4002 => paras.keep_together = Some(bytes.byte()? == 0),
            0x4003 | 0x4004 => paras.widow_control = Some(bytes.byte()? > 1),
            id::TABS => paras.tabs = Some(tabs(attribute.data)?.0),
            0x4006 => paras.hyphenation = Some(bytes.byte()? & 1 != 0),
            0x4007 => {
                // A first letter that is higher than its line.
                bytes.take(2)?;
                if bytes.word()? > 1 {
                    taken = gone(What::ParagraphFormat);
                }
            }
            0x4009 => self.numbering = Some(letters::text(with.set, bytes.words()?)),
            id::BESIDE => {
                let Beside { left, right, first } = beside(attribute)?;
                paras.left = Some(Length::twips(left));
                paras.right = Some(Length::twips(right));
                paras.first_line = Some(Length::twips(first));
            }
            id::ABOVE => {
                let [above, below] = above(attribute)?;
                paras.above = Some(Length::twips(above));
                paras.below = Some(Length::twips(below));
            }
            0x5005 => {
                let number = if attribute.version == 0 {
                    bytes.byte()?;
                    bytes.word()?
                } else if attribute.data.len() > 3 {
                    // Large numbers have two bytes.
                    bytes.word()?.swap_bytes() & 0x7fff
                } else {
                    bytes.byte()?.into()
                };
                let style = bytes.word().and_then(|name| with.names.get(name)).map(ToOwned::to_owned);
                let number = Some(u32::from(number)).filter(|&number| number > 0);
                self.page = Some(NewPage { style, number });
            }
            0x5006 => match bytes.byte()? {
                0 => (paras.page_break_before, self.column) = (Some(false), Some(false)),
                1 => self.column = Some(true),
                4 => paras.page_break_before = Some(true),
                _ => taken = gone(What::ParagraphFormat),
            },
            id::BACKGROUND => match background(attribute) {
                Some(behind) => paras.background = Some(behind.map_or(Color::Auto, Color::Rgb)),
                None => taken = gone(What::ParagraphFormat),
            },
            id::BORDERS => {
                let (sides, room) = borders(attribute)?;
                paras.borders = Some(Borders { sides, between: None, room });
            }
            0x5013 => {
                if bytes.byte()? != 0 {
                    taken = gone(What::ParagraphFormat);
                }
            }
            0x5016 => paras.keep_with_next = Some(bytes.byte()? != 0),
            0x100b => {
                if bytes.word()? != 100 {
                    taken = gone(What::CharacterFormat);
                }
            }
            // On which lines letters are, and signs that hang out.
            0x4008 | 0x400a..=0x400c => {}
            _ => return Some(Taken::Unknown),
        }
        Some(taken)
    }
}

/// A line below letters, and whether it is only nearly that.
fn underline(kind: u8) -> (Underline, bool) {
    let line = match kind {
        0 | 4 => Underline::None,
        1 => Underline::Single,
        2 => Underline::Double,
        3 => Underline::Dotted,
        5 | 6 => Underline::Dashed,
        7 => Underline::DashDot,
        8 => Underline::DashDotDot,
        9..=11 => Underline::Wave,
        12 => Underline::Thick,
        13 => Underline::Dotted,
        14 | 15 => Underline::Dashed,
        16 => Underline::DashDot,
        17 => Underline::DashDotDot,
        _ => Underline::Wave,
    };
    (line, matches!(kind, 6 | 9 | 10 | 13..))
}
