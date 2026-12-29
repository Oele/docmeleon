//! Looks, rulers and styles as properties.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, Place as Where, Rgb, What};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::{
    Alignment, CharProps, LineSpacing, Lines, ParaProps, Position, Strike, Style, StyleId, TabKind,
    TabLeader, TabStop, Underline,
};

use super::{Paras, Reader, shared};
use crate::colors::BLACK;
use crate::file::Version;
use crate::looks::{Font, Look, Ruler};
use crate::text::Text;

/// The bits of a look.
const CONDENSED: u16 = 0x20;
const EXTENDED: u16 = 0x40;
const SUPERSCRIPT: u16 = 0x100;
const SUBSCRIPT: u16 = 0x200;
const SUPERIOR: u16 = 0x400;
const INFERIOR: u16 = 0x800;
const DOUBLE: u16 = 0x2000;

/// A font as text has it.
#[derive(Clone, Debug)]
pub(super) struct FontUse {
    pub name: Arc<str>,
    /// How its codes are to be read.
    pub letters: Letters,
}

/// What the codes of a font are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Letters {
    /// Letters of the Macintosh, in most of the world.
    Roman,
    /// Those, and signs for keys where others have none.
    Chicago,
    /// Signs that only the font can show.
    Signs,
    /// Those of another script, by the number of a code page.
    Page(u16),
}

/// The size and the font that most text has.
#[derive(Clone, Debug, Default)]
pub(super) struct Plain {
    pub chars: CharProps,
    pub size: u8,
    pub font: u16,
}

impl Letters {
    /// The letters of a font, by its number: from 0x4000 on 512 numbers are for each script after the Roman one.
    fn of(number: u16) -> Option<Letters> {
        let Some(script) = number.checked_sub(0x4000).map(|above| above / 512 + 1) else {
            return Some(Letters::Roman);
        };
        Some(Letters::Page(match script {
            1 => 932,
            2 => 950,
            3 => 949,
            7 => 10_007,
            25 => 936,
            _ => return None,
        }))
    }
}

impl Reader<'_> {
    /// Takes the fonts that the file has the names of.
    pub(super) fn fonts(&mut self) -> Result<(), Error> {
        let is_old = self.version <= Version::Two;
        let fonts = if is_old { &self.parts.fonts } else { &self.parts.styles.fonts };
        for (at, font) in fonts.iter().enumerate() {
            self.budget.memory(size_of::<FontUse>() + 2 * font.name.len())?;
            let number = if is_old { font.number } else { at as u16 };
            self.fonts.entry(number).or_insert_with(|| font_use(font));
        }
        Ok(())
    }

    /// The font with a number of a look.
    fn font(&mut self, number: u16) -> &FontUse {
        if !self.fonts.contains_key(&number) {
            let name = mac_font::name(number).filter(|_| self.version <= Version::Two);
            if name.is_none() {
                self.lose(What::Font, How::Replaced);
            }
            let font = Font { number, name: name.unwrap_or("Geneva").into() };
            self.fonts.insert(number, font_use(&font));
        }
        &self.fonts[&number]
    }

    /// How the codes of a font are to be read.
    pub(super) fn letters(&mut self, font: u16) -> Letters {
        self.font(font).letters
    }

    /// Finds out in what most of the text is: that is what the document says for all of it.
    pub(super) fn plain(&mut self, text: &Text<'_>) -> Result<(), Error> {
        self.budget.work(text.looks.len())?;
        let mut counts: HashMap<(u16, u8), usize> = HashMap::new();
        for (at, (from, look)) in text.looks.iter().enumerate() {
            let to = text.looks.get(at + 1).map_or(text.text.len(), |next| next.0 as usize);
            *counts.entry((look.font, size(look))).or_default() += to.saturating_sub(*from as usize);
        }
        let most = counts.iter().max_by_key(|&(&key, &count)| (count, std::cmp::Reverse(key)));
        let (font, size) = most.map_or((mac_font::GENEVA, 12), |most| *most.0);
        let name = self.font(font).name.clone();
        let size_of_most = Some(Length::points(size.into()));
        let chars = CharProps { font: Some(name), size: size_of_most, ..CharProps::default() };
        self.document.default_chars = chars.clone();
        self.plain = Plain { chars, size, font };
        Ok(())
    }

    /// What a look says beyond a style, or beyond the plain look.
    pub(super) fn chars(&mut self, look: Look, style: Option<StyleId>) -> CharProps {
        let mut chars = self.full_chars(look);
        if (look.font, size(&look)) == (self.plain.font, self.plain.size) {
            (chars.font, chars.size) = (None, None);
        }
        let base = style.and_then(|id| self.full_styles.get(id.0 as usize));
        let nothing = CharProps::default();
        let unsaid = CharProps {
            bold: Some(false),
            italic: Some(false),
            underline: Some(Underline::None),
            strike: Some(Strike::None),
            outline: Some(false),
            shadow: Some(false),
            color: Some(Color::Auto),
            position: Some(Position::Normal),
            spacing: Some(Length::ZERO),
            ..self.plain.chars.clone()
        };
        chars.beyond(base.map_or(&nothing, |base| &base.0), &unsaid)
    }

    /// All that a look says, where it is not what is usual.
    fn full_chars(&mut self, look: Look) -> CharProps {
        let on = |bit: u16| (look.style & bit != 0).then_some(true);
        let points = i64::from(size(&look));
        // A part of its size higher or lower, and as large as before.
        let raised = |sign: i64| Position::Raised(Length::points(sign * points).scaled(1, 5));
        let position = match look.style {
            style if style & SUPERIOR != 0 => Some(Position::Super),
            style if style & INFERIOR != 0 => Some(Position::Sub),
            style if style & SUPERSCRIPT != 0 => Some(raised(1)),
            style if style & SUBSCRIPT != 0 => Some(raised(-1)),
            _ => None,
        };
        let spacing = match look.style & (CONDENSED | EXTENDED) {
            CONDENSED => Some(Length::points(-1)),
            EXTENDED => Some(Length::points(1)),
            _ => None,
        };
        let double = on(DOUBLE).map(|_| Underline::Double);
        let color = Color::Rgb(Rgb::from_bytes(self.colors[usize::from(look.color)]));
        CharProps {
            font: Some(self.font(look.font).name.clone()),
            size: Some(Length::points(points)),
            bold: on(1),
            italic: on(2),
            underline: double.or(on(4).map(|_| Underline::Single)),
            outline: on(8),
            shadow: on(0x10),
            strike: on(0x80).map(|_| Strike::Single),
            position,
            spacing,
            color: (look.color != BLACK).then_some(color),
            ..CharProps::default()
        }
    }

    /// The properties of paragraphs with a ruler, by the number that the text has for it.
    pub(super) fn paras(&mut self, number: u16) -> Result<Paras, Error> {
        if let Some(paras) = self.paras.get(&number) {
            self.budget.memory(tabs_len(&paras.1))?;
            return Ok(paras.clone());
        }
        let parts = self.parts;
        let (style, ruler) = if self.version <= Version::Two {
            (None, parts.rulers.get(usize::from(number)))
        } else {
            let place = parts.styles.places.get(usize::from(number)).copied();
            let look = place.and_then(|place| parts.styles.styles.get(usize::from(place)));
            let ruler = look.and_then(|look| parts.styles.rulers.get(usize::from(look.ruler)));
            (place.map(|place| self.style_of(place)).transpose()?.flatten(), ruler)
        };
        if ruler.is_none() {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        let props = ruler.map_or_else(ParaProps::default, |ruler| para_props(ruler, self.version));
        let base = style.and_then(|id| self.full_styles.get(id.0 as usize));
        let nothing = ParaProps::default();
        let props = props.beyond(base.map_or(&nothing, |base| &base.1), &plain_paras());
        self.budget.memory(size_of::<Paras>() + 2 * tabs_len(&props))?;
        self.paras.insert(number, (style, props.clone()));
        Ok((style, props))
    }

    /// The style with a name that is nearest to one of the file.
    fn style_of(&mut self, mut number: u16) -> Result<Option<StyleId>, Error> {
        for _ in 0..DEEPEST {
            self.budget.work(1)?;
            let Some(style) = self.parts.styles.styles.get(usize::from(number)) else { break };
            if style.name.is_some() {
                return self.style(number, 0);
            }
            let Some(parent) = style.parent else { break };
            number = parent;
        }
        Ok(None)
    }

    /// A style of the document, made if it is not there yet. What all others are based on is none.
    fn style(&mut self, number: u16, depth: usize) -> Result<Option<StyleId>, Error> {
        if let Some(style) = self.styles.get(&number) {
            return Ok(*style);
        }
        // One that is based on itself ends here.
        self.styles.insert(number, None);
        let parts = self.parts;
        let Some(style) = parts.styles.styles.get(usize::from(number)) else { return Ok(None) };
        let (Some(name), Some(parent), true) = (&style.name, style.parent, depth < DEEPEST) else {
            return Ok(None);
        };
        let base = self.style(parent, depth + 1)?;
        let mut out = Style { name: decode_name(name), based_on: base, ..Style::default() };
        if let Some(&(look, says)) = parts.styles.looks.get(usize::from(style.look)) {
            out.chars = self.said_chars(look, says);
        }
        if let Some(ruler) = parts.styles.rulers.get(usize::from(style.ruler)) {
            out.paras = said_paras(ruler, self.version);
        }
        let above = base.and_then(|id| self.full_styles.get(id.0 as usize)).cloned().unwrap_or_default();
        self.budget.memory(size_of::<Style>() * 2 + out.name.len() + 3 * tabs_len(&out.paras))?;
        self.full_styles.push((out.chars.over(&above.0), out.paras.over(&above.1)));
        let id = StyleId(self.document.styles.len() as u32);
        self.document.styles.push(out);
        self.styles.insert(number, Some(id));
        Ok(Some(id))
    }

    /// What a style says of characters.
    fn said_chars(&mut self, look: Look, says: u32) -> CharProps {
        let full = self.full_chars(look);
        let says = |bits: u32| says & bits != 0;
        let flag = |bits: u32, on: Option<bool>| says(bits | 2).then_some(on.unwrap_or(false));
        CharProps {
            font: full.font.filter(|_| says(1)),
            size: full.size.filter(|_| says(4)),
            color: says(8).then_some(full.color.unwrap_or(Color::Auto)),
            bold: flag(0x10, full.bold),
            italic: flag(0x20, full.italic),
            underline: says(0xc0 | 2).then_some(full.underline.unwrap_or_default()),
            strike: says(0x100 | 2).then_some(full.strike.unwrap_or_default()),
            outline: flag(0x200, full.outline),
            shadow: flag(0x400, full.shadow),
            spacing: says(0x1800 | 2).then_some(full.spacing.unwrap_or(Length::ZERO)),
            position: says(0x1_e000 | 2).then_some(full.position.unwrap_or_default()),
            ..CharProps::default()
        }
    }

    /// Says that something of the whole document was lost.
    pub(super) fn lose_of_document(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Document);
    }
}

/// How many styles may be based on each other.
const DEEPEST: usize = 40;

/// The size of a look: 12 if it has none.
fn size(look: &Look) -> u8 {
    if look.size == 0 { 12 } else { look.size }
}

fn tabs_len(props: &ParaProps) -> usize {
    props.tabs.as_ref().map_or(0, |tabs| size_of_val(&tabs[..]))
}

fn decode_name(name: &[u8]) -> String {
    charset::mac_roman_text(name)
}

fn font_use(font: &Font) -> FontUse {
    let letters = Letters::of(font.number);
    let name = match letters {
        Some(Letters::Page(page)) => charset::decode(page, &font.name).into_owned(),
        _ => charset::mac_roman_text(&font.name),
    };
    // A font's number is another on another Macintosh, but for those of Apple's own.
    let known = mac_font::number(&name).filter(|(_, is_same)| *is_same).map(|(number, _)| number);
    let letters = match (letters, known) {
        (Some(Letters::Roman), Some(number)) if mac_font::has_signs(number) => Letters::Signs,
        (Some(Letters::Roman), Some(mac_font::CHICAGO)) => Letters::Chicago,
        (letters, _) => letters.unwrap_or(Letters::Roman),
    };
    let name = if name.is_empty() { mac_font::name(font.number).unwrap_or("Geneva") } else { &name };
    FontUse { name: shared(name), letters }
}

/// What paragraphs look like that say nothing.
fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        below: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        ..ParaProps::default()
    }
}

/// All that a ruler says.
fn para_props(ruler: &Ruler, version: Version) -> ParaProps {
    // The alignment has a bit more in the last version, and the spacing one less.
    let bits = if version == Version::Six { 13 } else { 14 };
    let (alignment, spacing) = (ruler.flags >> bits, ruler.flags & ((1 << bits) - 1));
    let alignment = match alignment {
        1 => Alignment::Center,
        2 => Alignment::Right,
        3 => Alignment::Justify,
        _ => Alignment::Left,
    };
    let half_lines = |n: u16| LineSpacing::Multiple(Lines::new(2 + u32::from(n), 2));
    let line_spacing = match (version, spacing) {
        (Version::One, n) if n & 0x2000 == 0 => half_lines(n),
        (Version::One, n) => LineSpacing::Exactly(Length::points((n & 0x1fff).into())),
        // The unit is in the lowest bits. It is only what is shown: all but lines are in points.
        (_, n) if n & 7 == 0 => half_lines(n >> 3),
        (_, n) => LineSpacing::Exactly(Length::points((n >> 3).into())),
    };
    let points = |n: i16| Some(Length::points(n.into()));
    let mut tabs: Vec<TabStop> = Vec::new();
    for tab in &ruler.tabs {
        let position = Length::points(tab.at.into());
        let (kind, leader) = match version {
            Version::One => (tab.kind & 3, 0),
            _ => (tab.kind >> 6, tab.kind & 3),
        };
        if tabs.iter().all(|other| other.position != position) {
            tabs.push(TabStop {
                position,
                kind: [TabKind::Left, TabKind::Center, TabKind::Right, TabKind::Decimal][usize::from(kind)],
                leader: [TabLeader::None, TabLeader::Dots, TabLeader::Hyphens, TabLeader::Line]
                    [usize::from(leader)],
            });
        }
    }
    tabs.sort_by_key(|tab| tab.position);
    ParaProps {
        alignment: Some(alignment),
        left: points(ruler.left),
        right: points(ruler.right),
        first_line: points(ruler.first),
        above: points((ruler.above >> 8) as i16),
        below: points((ruler.below >> 8) as i16),
        line_spacing: Some(line_spacing).filter(|spacing| *spacing != LineSpacing::Exactly(Length::ZERO)),
        tabs: Some(tabs),
        ..ParaProps::default()
    }
}

/// What a style says of paragraphs.
fn said_paras(ruler: &Ruler, version: Version) -> ParaProps {
    let full = para_props(ruler, version);
    let says = |bit: u16| ruler.says & bit != 0;
    ParaProps {
        line_spacing: full.line_spacing.filter(|_| says(1)),
        alignment: full.alignment.filter(|_| says(2)),
        first_line: full.first_line.filter(|_| says(4)),
        left: full.left.filter(|_| says(8)),
        right: full.right.filter(|_| says(0x10)),
        above: full.above.filter(|_| says(0x20)),
        below: full.below.filter(|_| says(0x40)),
        tabs: full.tabs.filter(|_| says(0x80)),
        ..ParaProps::default()
    }
}
