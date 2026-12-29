//! Fonts, what characters look like, and lines and colours around text.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Color, How, Length, Rgb, Unit, What};
use docmeleon_packing::mac_font::rough_width;
use docmeleon_text::{
    Border, BorderKind, Borders, Capitals, CharProps, Font, FontFamily, Position, Strike, Underline,
};

use super::inlines::word_string;
use super::{Writer, units};
use crate::looks::*;
use crate::six::packets::{BORDER, FILL, FONT, LANGUAGES, LINE};

/// The unit of fonts.
const FONT_UNIT: Unit = Unit::per_inch(3600);
/// The size if a document says none: 12 points.
const USUAL: u16 = 600;

/// A font in a size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Face {
    pub(super) name: Arc<str>,
    /// The packet that says which font it is.
    pub(super) packet: u16,
    /// In 3600ths of an inch.
    pub(super) size: u16,
    /// What it looks like, by its name or by what the document says of it.
    pub(super) look: &'static Look,
}

impl Face {
    pub(super) fn new(font: &Font, packet: u16, size: u16) -> Face {
        Face { look: look_of(font), name: font.name.clone(), packet, size }
    }

    /// About how wide a character is, in thousandths of 1/1200 inch.
    pub(super) fn wide(&self, c: char, is_bold: bool) -> i64 {
        let byte = u8::try_from(c).ok().filter(u8::is_ascii).unwrap_or(b'n');
        i64::from(rough_width(byte, self.look.is_typed(), is_bold)) * i64::from(self.size) / 3
    }
}

/// How characters look: all that codes say of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Dress {
    pub(super) face: Rc<Face>,
    pub(super) color: Rgb,
    pub(super) background: Option<Rgb>,
    pub(super) language: Option<[u8; 2]>,
    /// What is underlined, if anything is.
    pub(super) underlines: Option<u8>,
    /// Of each attribute a bit.
    pub(super) attributes: u16,
    /// Letters are written as capitals.
    pub(super) is_upper: bool,
    pub(super) is_hidden: bool,
}

impl Dress {
    pub(super) fn is_bold(&self) -> bool {
        self.attributes & 1 << BOLD != 0
    }
}

/// Spaces and tabs are underlined, or only words.
pub(super) const ALL: u8 = 3;
const WORDS: u8 = 0;

fn rgb(color: Color) -> Option<Rgb> {
    match color {
        Color::Auto => None,
        Color::Rgb(rgb) => Some(Rgb::from_bytes(rgb.to_bytes())),
    }
}

impl Writer<'_> {
    /// The font with this name in this size.
    pub(super) fn face(&mut self, name: Option<&Arc<str>>, size: u16) -> Rc<Face> {
        let name = name.filter(|name| !name.trim().is_empty()).unwrap_or(&self.plain_font);
        let key = (name.clone(), size);
        if let Some(face) = self.faces.get(&key) {
            return face.clone();
        }
        let name = key.0.clone();
        let font = self.known_fonts.get(&name);
        let mut face = Face::new(&font, 0, size);
        let look = face.look;
        // The number of WordPerfect's own for fonts of this kind, and which kind that is.
        let (width, own, general) = match look.family {
            142 | 91 | 188 => (40, [0x11, 9], [0x18, 0x11]),
            177 => (47, [0x16, 0x41], [0x14, 0x10]),
            _ => (60, [1, 0x39], [0x28, 0x15]),
        };
        // Of a font whose name tells nothing, only what the document says of it.
        let general = match font.family {
            FontFamily::Script => [0x1c, 0],
            FontFamily::Decorative => [0x12, 0],
            FontFamily::Unknown if !look.is_named() => [0, 0],
            _ => general,
        };
        let mut data = vec![width, 0];
        data.extend(&look.looks[..6]);
        data.extend([0, 0]);
        data.extend(own);
        // The weight of letters that are not bold.
        data.extend([0, 0, 0, 0x60, 0]);
        data.extend(general);
        data.extend([0, 0, 0x10]);
        let (mut words, is_so) = word_string(&format!("{} Regular", name.trim()));
        if !is_so {
            self.lose_all(What::Font, How::Approximated);
        }
        words.extend([0; 6]);
        data.extend((words.len().min(0xffff) as u16).to_le_bytes());
        data.extend(words);
        face.packet = self.store.once(FONT, 0, data);
        let face = Rc::new(face);
        self.faces.insert(key, face.clone());
        face
    }

    /// What characters with these properties look like. What they do not have is counted if they are to be seen.
    pub(super) fn dress(&mut self, props: &CharProps, is_shown: bool) -> Dress {
        let size = props.size.map_or(USUAL.into(), |size| size.in_units(FONT_UNIT));
        let face = self.face(props.font.as_ref(), size.clamp(1, 60_000) as u16);
        let mut attributes = 0;
        let mut on = |is_on: bool, number: u8| attributes |= u16::from(is_on) << number;
        on(props.bold == Some(true), BOLD);
        on(props.italic == Some(true), ITALIC);
        on(props.outline == Some(true), OUTLINE);
        on(props.shadow == Some(true), SHADOW);
        let strike = props.strike.unwrap_or_default();
        on(strike != Strike::None, STRIKEOUT);
        let capitals = props.capitals.unwrap_or_default();
        on(capitals == Capitals::Small, SMALL_CAPS);
        let underline = props.underline.unwrap_or_default();
        on(!matches!(underline, Underline::None | Underline::Double), UNDERLINE);
        on(underline == Underline::Double, DOUBLE_UNDERLINE);
        let position = props.position.unwrap_or_default();
        let raised = if let Position::Raised(by) = position { by } else { Length::ZERO };
        on(position == Position::Super || raised > Length::ZERO, SUPERSCRIPT);
        on(position == Position::Sub || raised < Length::ZERO, SUBSCRIPT);
        let language = props.language.as_deref().map(|name| language(name, &LANGUAGES));
        if is_shown {
            self.count(
                [
                    size != i64::from(face.size),
                    strike == Strike::Double,
                    !matches!(
                        underline,
                        Underline::None | Underline::Single | Underline::Double | Underline::Words
                    ),
                    raised != Length::ZERO,
                ],
                How::Approximated,
            );
            self.count([capitals == Capitals::All], How::Replaced);
            self.count([props.spacing.is_some_and(|spacing| spacing != Length::ZERO)], How::Dropped);
            match language {
                Some((None, _)) => self.lose(What::Language, How::Dropped),
                Some((_, false)) => self.lose(What::Language, How::Approximated),
                _ => {}
            }
        }
        Dress {
            face,
            color: rgb(props.color.unwrap_or_default()).unwrap_or(Rgb::BLACK),
            background: props.background.and_then(rgb),
            language: language.and_then(|language| language.0),
            underlines: match underline {
                Underline::None => None,
                Underline::Words => Some(WORDS),
                _ => Some(ALL),
            },
            attributes,
            is_upper: capitals == Capitals::All,
            is_hidden: props.hidden == Some(true),
        }
    }

    fn count<const N: usize>(&mut self, what: [bool; N], how: How) {
        for _ in what.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, how);
        }
    }

    /// The packet for a line, or 0 for WordPerfect's single one.
    pub(super) fn line_packet(&mut self, border: Border) -> u16 {
        let color = rgb(border.color).unwrap_or(Rgb::BLACK);
        let width = super::held::word(units(border.width).max(1));
        // A line that has the kind of the program's own has the number of that one for a name.
        let (kind, pattern): (i16, u8) = match border.kind {
            BorderKind::Single if width == SINGLE && color == Rgb::BLACK => return 0,
            BorderKind::Double => (-1, 0),
            BorderKind::Dashed => (-2, 4),
            BorderKind::Dotted => (-3, 5),
            _ => (0, 0),
        };
        let [red, green, blue] = color.to_bytes();
        let is_double = border.kind == BorderKind::Double;
        let one = |room: u16| {
            let mut data = vec![11, 0, 0];
            data.extend([width, room].map(u16::to_le_bytes).concat());
            data.extend([red, green, blue, 100, 0, pattern]);
            data
        };
        let mut lines = vec![0];
        lines.extend((if is_double { width.saturating_mul(3) } else { width }).to_le_bytes());
        lines.push(1 + u8::from(is_double));
        if is_double {
            // The room between the two is as wide as each.
            lines.extend(one(width));
        }
        lines.extend(one(0));
        self.store.parent(LINE, &[], &named(kind, &lines))
    }

    /// The packet for lines around paragraphs, or 0 for none.
    pub(super) fn border_packet(&mut self, borders: &Borders) -> u16 {
        let Borders { sides, between, room } = borders;
        let mut children = Vec::new();
        let mut flags = 0;
        for (bit, line) in
            [sides.left, sides.right, sides.top, sides.bottom, *between].into_iter().enumerate()
        {
            let Some(line) = line else { continue };
            flags |= 1 << bit;
            // Here 0 would be no line, so that the single one needs a packet too.
            children.push(match self.line_packet(line) {
                0 => self.store.parent(LINE, &[], &named(0, &SINGLE_LINE)),
                packet => packet,
            });
        }
        if children.is_empty() {
            return 0;
        }
        let room = [room.left, room.right, room.top, room.bottom].map(|room| super::held::word(units(room)));
        self.store.parent(BORDER, &children, &border(-1, flags, room))
    }

    /// The packet for a colour behind something, or 0 for none.
    pub(super) fn fill_packet(&mut self, color: Color) -> u16 {
        let Some(color) = rgb(color) else { return 0 };
        let [red, green, blue] = color.to_bytes();
        // All of the first colour and nothing of the second.
        let data = [0, red, green, blue, 100, 255, 255, 255, 100, 0, 2, 0, 0, 0];
        self.store.parent(FILL, &[], &named(-9, &data))
    }
}

/// How wide WordPerfect's single line is.
const SINGLE: u16 = 16;
const SINGLE_LINE: [u8; 17] = [0, 16, 0, 1, 11, 0, 0, 16, 0, 0, 0, 0, 0, 0, 100, 0, 0];

/// The data of a border with the lines of these bits, after the packets of its lines: a name, and how far the lines are from what
/// is inside, at the left, the right, above and below.
pub(super) fn border(name: i16, lines: u8, room: [u16; 4]) -> Vec<u8> {
    let mut data = vec![lines, 0, 0, 0];
    data.extend(room.map(u16::to_le_bytes).concat());
    // No room outside it; a colour for all lines and one for a shadow, that are not used.
    data.extend([0; 8]);
    data.extend([0, 0, 0, 100, 0, 120, 0, 0, 0, 0, 100]);
    named(name, &data)
}

/// The data of a line, a border or a fill, after the number that stands for the name of the program's own that it is like, and
/// after their length.
fn named(kind: i16, data: &[u8]) -> Vec<u8> {
    let mut all = Vec::with_capacity(data.len() + 10);
    all.extend((data.len() as u16 + 8).to_le_bytes());
    all.extend([4, 0, 0, 0]);
    all.extend(kind.to_le_bytes());
    all.extend((data.len() as u16).to_le_bytes());
    all.extend(data);
    all
}
