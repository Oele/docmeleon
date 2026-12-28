//! What a file says of characters and of paragraphs ([MS-DOC] 2.6.1 and 2.6.2).

use std::sync::Arc;

use docmeleon_core::{Color, How, Length, Rgb, Unit, What};
use docmeleon_packing::language;
use docmeleon_text::{
    Alignment, Border, Borders, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position, Sides, Strike,
    TabStop,
};

use crate::bytes::{long, short, word};
use crate::names::{SIGN_FONTS, border_kind, color_of, pattern, tab_of, underline};
use crate::prl::Prl;
use crate::records::Records;

/// What was lost of what the file says.
pub(super) type Lost = Vec<(What, How)>;

/// What Word shows for "as a browser would have it" above and below a paragraph.
const BROWSER: Length = Length::points(14);

/// The fonts of a file.
#[derive(Debug, Default)]
pub(super) struct Fonts {
    names: Vec<Option<Arc<str>>>,
    signs: Vec<bool>,
}

impl Fonts {
    pub(super) fn new(records: &Records) -> Fonts {
        let is_sign = |name: &str| SIGN_FONTS.iter().any(|own| own.eq_ignore_ascii_case(name));
        let mut fonts = Fonts::default();
        for font in &records.fonts {
            fonts.names.push(Some(font.name.as_str()).filter(|name| !name.is_empty()).map(Arc::from));
            fonts.signs.push(font.charset == 2 || is_sign(&font.name));
        }
        fonts
    }

    pub(super) fn name(&self, number: u16) -> Option<Arc<str>> {
        self.names.get(usize::from(number)).cloned().flatten()
    }

    /// Whether the letters of a font are signs. Text in it says them by the codes that letters have elsewhere.
    pub(super) fn has_signs(&self, number: u16) -> bool {
        self.signs.get(usize::from(number)).copied().unwrap_or(false)
    }
}

/// Which letters text is in, as Word sees it: each can have a font of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Script {
    West,
    East,
    /// Arabic, Hebrew, the scripts of India: Word calls them complex.
    Complex,
}

/// What is said of letters in one of the other two scripts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Other {
    pub(super) font: Option<Arc<str>>,
    pub(super) size: Option<Length>,
    bold: Option<bool>,
    italic: Option<bool>,
    language: Option<Arc<str>>,
}

impl Other {
    fn over(&self, base: &Other) -> Other {
        Other {
            font: self.font.clone().or_else(|| base.font.clone()),
            size: self.size.or(base.size),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            language: self.language.clone().or_else(|| base.language.clone()),
        }
    }

    /// Takes the weight and the slant that text comes to.
    pub(super) fn bold_and_italic(&mut self, props: &CharProps) {
        (self.bold, self.italic) = (props.bold, props.italic);
    }
}

/// What is said of characters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Chars {
    pub(super) props: CharProps,
    /// The number of the font.
    pub(super) font: Option<u16>,
    pub(super) east: Other,
    pub(super) complex: Other,
    /// The text counts as that of a complex script, whatever its letters.
    pub(super) is_complex: Option<bool>,
}

impl Chars {
    pub(super) fn over(&self, base: &Chars) -> Chars {
        Chars {
            props: self.props.over(&base.props),
            font: self.font.or(base.font),
            east: self.east.over(&base.east),
            complex: self.complex.over(&base.complex),
            is_complex: self.is_complex.or(base.is_complex),
        }
    }

    /// What it says of text in a script.
    pub(super) fn of(&self, script: Script) -> CharProps {
        let props = self.props.clone();
        match script {
            Script::West => props,
            // The size and the weight are those of all text.
            Script::East => {
                CharProps { font: self.east.font.clone(), language: self.east.language.clone(), ..props }
            }
            Script::Complex => {
                let Other { font, size, bold, italic, language } = self.complex.clone();
                CharProps { font, size, bold, italic, language, ..props }
            }
        }
    }
}

/// What is said of text beyond how it looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Marks {
    /// The character style.
    pub(super) style: Option<u16>,
    /// The characters are no letters.
    pub(super) is_special: bool,
    /// Where the picture is in the stream with the data.
    pub(super) picture: Option<u32>,
    /// That is no picture, but what a field says of itself.
    pub(super) is_data: bool,
    /// It is the number of an object.
    pub(super) is_object: bool,
    /// A sign: the font, and its code.
    pub(super) sign: Option<(u16, u16)>,
    /// A tracked change took it out.
    pub(super) is_gone: bool,
    /// A tracked change brought it, or changed how it looks.
    pub(super) is_changed: bool,
}

/// Whether something is on that can be on, off, as below it, or the other way round.
fn toggled(prl: &Prl, below: Option<bool>) -> Option<bool> {
    match prl.byte() {
        0 => Some(false),
        0x80 => None,
        0x81 => Some(!below.unwrap_or(false)),
        _ => Some(true),
    }
}

/// A colour in four bytes; the last says whether it is what the program takes.
pub(super) fn color(bytes: &[u8]) -> Color {
    match *bytes {
        [red, green, blue, 0, ..] => Color::Rgb(Rgb::from_bytes([red, green, blue])),
        _ => Color::Auto,
    }
}

/// The colour that a shade comes to: so much of one on another; none within if the shade says that there is none.
fn mix(fore: Color, back: Color, kind: u16) -> Color {
    let part = pattern(kind);
    if part == 0 {
        return back;
    }
    let rgb = |color, usual| match color {
        Color::Auto => usual,
        Color::Rgb(rgb) => rgb,
    };
    let (fore, back) = (rgb(fore, Rgb::BLACK).to_bytes(), rgb(back, Rgb::WHITE).to_bytes());
    let mix = |at: usize| {
        let sum = u32::from(fore[at]) * part + u32::from(back[at]) * (1000 - part);
        ((sum + 500) / 1000) as u8
    };
    Color::Rgb(Rgb::from_bytes([mix(0), mix(1), mix(2)]))
}

/// A shade in two bytes.
pub(super) fn old_shade(bits: u16) -> Color {
    if bits == 0xffff {
        return Color::Auto;
    }
    mix(color_of((bits & 31) as u8), color_of((bits >> 5 & 31) as u8), bits >> 10)
}

/// A shade in ten bytes.
pub(super) fn shade(bytes: &[u8]) -> Option<Color> {
    let kind = word(bytes, 8)?;
    Some(if kind == 0xffff { Color::Auto } else { mix(color(&bytes[..4]), color(&bytes[4..8]), kind) })
}

/// A line around something, with the room before it, as a file says it: also that there is none.
pub(super) type Side = (Option<Border>, Length);

fn side(width: u8, kind: u8, color: Color, bits: u8, lost: &mut Lost, of: What) -> Side {
    if matches!(kind, 0 | 0xff) {
        return (None, Length::ZERO);
    }
    // Frames of pictures count their width in points, and we have no such lines.
    let (number, width) = if kind >= 0x40 { (0x40, i64::from(width) * 8) } else { (kind, i64::from(width)) };
    let (kind, is_same) = border_kind(number);
    if !is_same {
        lost.push((of, How::Approximated));
    }
    // None is thinner than a quarter of a point.
    let width = Length::new(width.max(2), Unit::per_inch(8 * 72));
    (Some(Border { kind, width, color }), Length::points(i64::from(bits & 31)))
}

/// A line in four bytes.
pub(super) fn old_border(bytes: &[u8], lost: &mut Lost, of: What) -> Option<Side> {
    let &[width, kind, color, bits, ..] = bytes else { return None };
    if [width, kind, color, bits] == [0xff; 4] {
        return Some((None, Length::ZERO));
    }
    Some(side(width, kind, color_of(color), bits, lost, of))
}

/// A line in eight bytes.
pub(super) fn border(bytes: &[u8], lost: &mut Lost, of: What) -> Option<Side> {
    let &[_, _, _, _, width, kind, bits, _, ..] = bytes else { return None };
    if bytes[4..8] == [0xff; 4] {
        return Some((None, Length::ZERO));
    }
    Some(side(width, kind, color(&bytes[..4]), bits, lost, of))
}

/// Takes what is said of characters. `below` is what they are where nothing is said.
pub(super) fn read_chars<'b>(
    prls: impl Iterator<Item = Prl<'b>>,
    below: &Chars,
    fonts: &Fonts,
    lost: &mut Lost,
) -> (Chars, Marks) {
    let (mut chars, mut marks) = (Chars::default(), Marks::default());
    for prl in prls.filter(Prl::is_of_chars) {
        let props = &mut chars.props;
        let under = &below.props;
        let on = prl.byte() != 0;
        match prl.code {
            0x0835 => props.bold = toggled(&prl, under.bold),
            0x0836 => props.italic = toggled(&prl, under.italic),
            0x085c => chars.complex.bold = toggled(&prl, below.complex.bold),
            0x085d => chars.complex.italic = toggled(&prl, below.complex.italic),
            0x0837 | 0x2a53 => {
                let own = if prl.code == 0x0837 { Strike::Single } else { Strike::Double };
                match toggled(&prl, under.strike.map(|strike| strike == own)) {
                    Some(true) => props.strike = Some(own),
                    Some(false) if props.strike.is_none_or(|strike| strike == own) => {
                        props.strike = Some(Strike::None);
                    }
                    _ => {}
                }
            }
            0x083a | 0x083b => {
                let own = if prl.code == 0x083a { Capitals::Small } else { Capitals::All };
                match toggled(&prl, under.capitals.map(|capitals| capitals == own)) {
                    Some(true) => props.capitals = Some(own),
                    Some(false) if props.capitals.is_none_or(|capitals| capitals == own) => {
                        props.capitals = Some(Capitals::None);
                    }
                    _ => {}
                }
            }
            0x0838 => props.outline = toggled(&prl, under.outline),
            0x0839 => props.shadow = toggled(&prl, under.shadow),
            0x083c => props.hidden = toggled(&prl, under.hidden),
            0x0854 | 0x0858 if on && prl.byte() != 0x80 => lost.push((What::CharacterFormat, How::Dropped)),
            0x2859 | 0x2a34 if on => lost.push((What::CharacterFormat, How::Dropped)),
            0x4852 if !matches!(prl.word(), 100 | 0) => lost.push((What::CharacterFormat, How::Dropped)),
            0xca76 if prl.operand.iter().any(|&byte| byte != 0) => {
                lost.push((What::CharacterFormat, How::Dropped));
            }
            0x6865 | 0xca72 => {
                let line = if prl.code == 0x6865 { old_border } else { border };
                if line(prl.operand, &mut Lost::new(), What::CharacterFormat)
                    .is_some_and(|line| line.0.is_some())
                {
                    lost.push((What::CharacterFormat, How::Dropped));
                }
            }
            0x4a43 => props.size = size(prl.word()).or(props.size),
            0x4a61 => chars.complex.size = size(prl.word()).or(chars.complex.size),
            0x4a4f => {
                props.font = fonts.name(prl.word());
                chars.font = Some(prl.word());
            }
            0x4a50 => chars.east.font = fonts.name(prl.word()),
            0x4a5e => chars.complex.font = fonts.name(prl.word()),
            0x2a42 => props.color = Some(color_of(prl.byte())),
            0x6870 => props.color = Some(color(prl.operand)),
            0x2a3e => props.underline = Some(underline(prl.byte())),
            0x6877 if color(prl.operand) != Color::Auto => {
                lost.push((What::CharacterFormat, How::Approximated));
            }
            0x8840 => props.spacing = Some(Length::twips(i64::from(prl.short()))),
            0x4845 => {
                let by = Length::new(i64::from(prl.short()), Unit::HALF_POINT);
                let is_none = by == Length::ZERO;
                if !matches!(props.position, Some(Position::Super | Position::Sub)) {
                    props.position = Some(if is_none { Position::Normal } else { Position::Raised(by) });
                } else if !is_none {
                    // In Word both hold.
                    lost.push((What::CharacterFormat, How::Approximated));
                }
            }
            0x2a48 => match prl.byte() {
                script @ (1 | 2) => {
                    if matches!(props.position, Some(Position::Raised(_))) {
                        lost.push((What::CharacterFormat, How::Approximated));
                    }
                    props.position = Some(if script == 1 { Position::Super } else { Position::Sub });
                }
                _ if matches!(props.position, Some(Position::Raised(_))) => {}
                _ => props.position = Some(Position::Normal),
            },
            0x2a0c => props.background = Some(color_of(prl.byte())),
            // A marker pen lies over a shade.
            0x4866 => props.background = Some(old_shade(prl.word())),
            0xca71 => props.background = shade(prl.operand).or(props.background),
            0x486d | 0x4873 => {
                props.language = language_of(prl.word());
                // Two numbers say that it is in no language.
                if props.language.is_none() && !matches!(prl.word(), 0 | 0x00ff | 0x0400) {
                    lost.push((What::Language, How::Dropped));
                }
            }
            0x486e | 0x4874 => chars.east.language = language_of(prl.word()),
            0x485f => chars.complex.language = language_of(prl.word()),
            0x085a | 0x0882 => {
                chars.is_complex = Some(on && prl.byte() != 0x80 || chars.is_complex == Some(true));
            }
            0x4a30 => {
                // What stood before it was for another style, but for what is no look.
                marks.style = Some(prl.word());
                chars = Chars::default();
            }
            0x2a33 => chars = Chars::default(),
            0x0855 => marks.is_special = on,
            0x6a03 => {
                (marks.picture, marks.is_special) = (Some(prl.long()), true);
            }
            0x0806 => marks.is_data = on,
            0x080a => marks.is_object = on,
            0x6a09 => {
                marks.sign = Some((prl.word(), word(prl.operand, 2).unwrap_or(0)));
                marks.is_special = true;
            }
            0x0800 => marks.is_gone = on,
            0x0801 => marks.is_changed |= on,
            0xca57 | 0xca89 | 0xca62 => marks.is_changed |= on,
            _ => {}
        }
    }
    (chars, marks)
}

fn size(half_points: u16) -> Option<Length> {
    (half_points > 0).then(|| Length::new(i64::from(half_points), Unit::HALF_POINT))
}

fn language_of(number: u16) -> Option<Arc<str>> {
    language::name(number).map(Arc::from)
}

/// The list that a paragraph is in, by its number, and the level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ItemOf {
    pub(super) list: Option<u16>,
    pub(super) level: Option<u8>,
}

impl ItemOf {
    /// The list, if it is one, counted from 1. The number 0 says that there is none, and so does one of old numbers.
    pub(super) fn list(&self) -> Option<u16> {
        self.list.filter(|list| (1..0xf801).contains(list))
    }
}

/// What is said of paragraphs. Left is where lines start, also in a text that goes from right to left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Paras {
    /// Without tab stops and lines, and with an alignment for text that goes from left to right.
    pub(super) props: ParaProps,
    /// Tab stops that it adds or takes away.
    tabs: Vec<(Length, Option<TabStop>)>,
    /// The lines above, at the right, below, at the left and between.
    borders: [Option<Side>; 5],
}

/// What is said of a paragraph beyond how it stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) item: ItemOf,
    /// How many tables it is in.
    pub(super) depth: u32,
    /// It ends a cell of a table that is in another.
    pub(super) ends_cell: bool,
    /// It ends a row.
    pub(super) ends_row: bool,
    /// It is one large letter for the text of the next one.
    pub(super) is_initial: bool,
    /// It stands beside the text.
    pub(super) is_framed: bool,
    pub(super) is_changed: bool,
}

/// Takes what is said of a paragraph. `below` is what it is where nothing is said.
pub(super) fn read_paras<'b>(
    prls: impl Iterator<Item = Prl<'b>> + Clone,
    below: &Paras,
    lost: &mut Lost,
) -> (Paras, Place) {
    let mut place = Place::default();
    let mut paras = Paras::default();
    let is_right = prls.clone().filter(|prl| prl.code == 0x2441).last().map(|prl| prl.byte() != 0);
    paras.props.right_to_left = is_right;
    let is_right = is_right.or(below.props.right_to_left) == Some(true);
    let (mut is_in_table, mut depth, mut change) = (false, None, 0);
    for prl in prls.filter(|prl| prl.code >> 10 & 7 == 1) {
        let props = &mut paras.props;
        let on = prl.byte() != 0;
        let twips = Length::twips(i64::from(prl.short()));
        match prl.code {
            0x2403 => {
                let alignment = alignment(prl.byte());
                props.alignment = Some(if is_right { mirrored(alignment) } else { alignment });
            }
            0x2461 => props.alignment = Some(alignment(prl.byte())),
            0x2405 => props.keep_together = Some(on),
            0x2406 => props.keep_with_next = Some(on),
            0x2407 => props.page_break_before = Some(on),
            0x2431 => props.widow_control = Some(on),
            0x242a => props.hyphenation = Some(!on),
            0x246d => props.none_between_same = Some(on),
            0x2640 => props.outline_level = Some(if prl.byte() < 9 { prl.byte() + 1 } else { 0 }),
            // The older ones say left and right as they are on the paper.
            0x840e | 0x840f if is_right != (prl.code == 0x840f) => props.left = Some(twips),
            0x840e | 0x840f => props.right = Some(twips),
            0x845d => props.right = Some(twips),
            0x845e => props.left = Some(twips),
            0x4610 | 0x465f => {
                let left = props.left.or(below.props.left).unwrap_or_default() + twips;
                props.left = Some(left.max(Length::ZERO));
            }
            0x8411 | 0x8460 => props.first_line = Some(twips),
            0xa413 => props.above = Some(room(&prl)),
            0xa414 => props.below = Some(room(&prl)),
            0x245b | 0x245c if on => {
                let side = if prl.code == 0x245b { &mut props.above } else { &mut props.below };
                *side = Some(BROWSER);
                lost.push((What::ParagraphFormat, How::Approximated));
            }
            // In hundredths of a line.
            0x4458 | 0x4459 if prl.short() != 0 => {
                let lines = Length::new(i64::from(prl.short()) * 12, Unit::per_inch(1440 * 5));
                *(if prl.code == 0x4458 { &mut props.above } else { &mut props.below }) = Some(lines);
            }
            0x6412 => props.line_spacing = Some(line_spacing(&prl)),
            0xc60d | 0xc615 => paras.add_tabs(prl.operand, prl.code == 0xc615),
            0x6424..=0x6428 | 0xc64e..=0xc652 => {
                let is_old = prl.code < 0x7000;
                let at = usize::from(if is_old { prl.code - 0x6424 } else { prl.code - 0xc64e });
                let line = if is_old { old_border } else { border };
                let line = line(prl.operand, lost, What::ParagraphFormat);
                let is_mirrored = is_old && is_right;
                let to = match at {
                    1 if !is_mirrored => 3,
                    3 if !is_mirrored => 1,
                    at => at,
                };
                paras.borders[to] = line.or(paras.borders[to]);
            }
            0x442d => props.background = Some(old_shade(prl.word())),
            0xc64d => props.background = shade(prl.operand).or(props.background),
            0x460b => place.item.list = Some(prl.word()),
            0x260a => place.item.level = Some(prl.byte()),
            0x2416 => is_in_table = on,
            0x2417 => place.ends_row = on,
            0x6649 => depth = Some(prl.long()),
            0x664a => change = prl.long() as i32,
            0x244b => place.ends_cell = on,
            0x244c => place.ends_row |= on,
            0x442c => place.is_initial = matches!(prl.byte() & 7, 1 | 2),
            0x2423 | 0x8418 | 0x8419 | 0x841a => place.is_framed |= prl.operand.iter().any(|&byte| byte != 0),
            0xc63f | 0xc66f => place.is_changed |= on,
            _ => {}
        }
    }
    let depth = depth.unwrap_or(u32::from(is_in_table)).max(u32::from(is_in_table));
    place.depth = depth.saturating_add_signed(change);
    (paras, place)
}

fn room(prl: &Prl) -> Length {
    Length::twips(i64::from(prl.word().min(31_680)))
}

fn alignment(number: u8) -> Alignment {
    match number {
        0 => Alignment::Left,
        1 => Alignment::Center,
        2 => Alignment::Right,
        _ => Alignment::Justify,
    }
}

fn mirrored(alignment: Alignment) -> Alignment {
    match alignment {
        Alignment::Left => Alignment::Right,
        Alignment::Right => Alignment::Left,
        other => other,
    }
}

fn line_spacing(prl: &Prl) -> LineSpacing {
    let (line, is_multiple) = (i64::from(prl.short()), word(prl.operand, 2).unwrap_or(0) != 0);
    match line {
        0 => LineSpacing::default(),
        line if is_multiple => LineSpacing::Multiple(Lines::new(line.unsigned_abs() as u32, 240)),
        ..0 => LineSpacing::Exactly(Length::twips(-line)),
        _ => LineSpacing::AtLeast(Length::twips(line)),
    }
}

impl Paras {
    fn add_tabs(&mut self, bytes: &[u8], has_reach: bool) {
        let gone = usize::from(bytes.first().copied().unwrap_or(0));
        let length = |at: usize| short(bytes, at).map(|n| Length::twips(i64::from(n)));
        let mut put = |place: Length, stop: Option<TabStop>| {
            self.tabs.retain(|(own, _)| *own != place);
            self.tabs.push((place, stop));
        };
        for place in (0..gone).filter_map(|k| length(1 + 2 * k)) {
            put(place, None);
        }
        let from = 1 + gone * if has_reach { 4 } else { 2 };
        let new = usize::from(bytes.get(from).copied().unwrap_or(0));
        for k in 0..new {
            let (Some(position), Some(byte)) = (length(from + 1 + 2 * k), bytes.get(from + 1 + 2 * new + k))
            else {
                break;
            };
            let (kind, leader) = tab_of(*byte);
            put(position, Some(TabStop { position, kind, leader }));
        }
    }

    /// With all that it does not say as `base` has it.
    pub(super) fn over(&self, base: &Paras) -> Paras {
        let mut tabs = base.tabs.clone();
        tabs.retain(|(place, _)| !self.tabs.iter().any(|(own, _)| own == place));
        tabs.extend(self.tabs.iter().cloned());
        let mut borders = self.borders;
        borders.iter_mut().zip(base.borders).for_each(|(own, base)| *own = own.or(base));
        Paras { props: self.props.over(&base.props), tabs, borders }
    }

    /// How many tab stops it says something of.
    pub(super) fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// What it says, in the model's terms, over what is `below` it: `full` is both together.
    pub(super) fn beyond(&self, below: &Paras, full: &Paras) -> ParaProps {
        let mut props = self.props.clone();
        if !self.tabs.is_empty() {
            props.tabs = Some(full.tab_stops());
        }
        if self.borders != [None; 5] {
            props.borders = Some(full.lines());
        }
        let [is_right, was_right] = [full, below].map(|paras| paras.props.right_to_left == Some(true));
        if is_right != was_right {
            // What is below it holds for the other side.
            let ParaProps { left, right, alignment, .. } = full.props.clone();
            props.left = Some(left.unwrap_or_default());
            props.right = Some(right.unwrap_or_default());
            props.alignment = Some(alignment.unwrap_or_default());
        }
        if is_right {
            std::mem::swap(&mut props.left, &mut props.right);
            props.alignment = props.alignment.map(mirrored);
        }
        props
    }

    fn tab_stops(&self) -> Vec<TabStop> {
        let mut stops: Vec<TabStop> = self.tabs.iter().filter_map(|(_, stop)| *stop).collect();
        stops.sort_by_key(|stop| stop.position);
        stops.dedup_by_key(|stop| stop.position);
        stops
    }

    fn lines(&self) -> Borders {
        let [top, right, bottom, left, between] = self.borders.map(Option::unwrap_or_default);
        Borders {
            sides: Sides { top: top.0, right: right.0, bottom: bottom.0, left: left.0 },
            between: between.0,
            room: Sides { top: top.1, right: right.1, bottom: bottom.1, left: left.1 },
        }
    }
}

/// Which stretches of changes are said of a paragraph: those with it, and those that were too long for that and are in the stream with
/// the data ([MS-DOC] 2.6.2, sprmPHugePapx and sprmPTableProps).
pub(super) fn with_long_ones<'r>(records: &'r Records, own: &'r [u8]) -> Vec<&'r [u8]> {
    let mut all = vec![own];
    for prl in crate::prl::prls(own) {
        if matches!(prl.code, 0x6645 | 0x6646 | 0x646b) {
            let at = prl.long() as usize;
            let len = usize::from(word(&records.data, at).unwrap_or(0));
            all.push(crate::bytes::part(&records.data, at.saturating_add(2), len));
        }
    }
    all
}

/// Four bytes that say how large something is: what they count in, and how much.
pub(super) fn width(bytes: &[u8], at: usize) -> Option<Length> {
    let (unit, n) = (bytes.get(at)?, short(bytes, at + 1)?);
    (*unit == 3).then(|| Length::twips(i64::from(n)))
}

/// Whether something is there that is no zero.
pub(super) fn is_said(bytes: &[u8], at: usize) -> bool {
    long(bytes, at).is_some_and(|n| n != 0)
}
