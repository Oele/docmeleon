//! How characters and paragraphs look: from WriteNow's records to the model's properties.

use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, Length, Rgb, Unit};
use docmeleon_packing::mac_font;
use docmeleon_text::{
    CharProps, Document, LineSpacing, Own, ParaProps, Position, Strike, Style, StyleId, StyleKind, TabKind,
    TabStop, Underline,
};

use super::{KEY, Most, color};
use crate::file::{self, Parts, says};
use crate::items::{self, Alignment, Look, Ruler, Space};
use crate::style::{STYLES, TABLE};

/// The room between a cell's edge and its text, and how much less the text of a cell has than from line to line.
pub(super) const PADDING: i64 = 3;
pub(super) const LINE: i64 = 1;

pub(super) struct Font {
    pub(super) name: Arc<str>,
    /// Apple's number for it, by its name; that of the file may be another.
    pub(super) number: u16,
}

pub(super) struct Shapes {
    fonts: Vec<Font>,
    /// What is there instead of a font that is not in the file.
    no_font: Font,
    colors: Vec<Color>,
    fills: Vec<Color>,
    /// The points of lengths from left to right.
    pub(super) across: Unit,
    /// From where the model counts, seen from the edges that WriteNow counts from: the margins of the page.
    pub(super) origin: [Length; 2],
    /// By the number of a style, from 1 on: what it is in the document, and what it comes to there.
    ids: Vec<Option<(StyleId, StyleKind)>>,
    full: Vec<(CharProps, ParaProps)>,
    /// What is so without a style.
    plain: (CharProps, ParaProps),
}

/// What a character is where nothing is said of it.
fn unsaid_chars() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        color: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        kerning: Some(Length::ZERO),
        ..CharProps::default()
    }
}

/// How a paragraph stands where nothing is said of it.
fn unsaid_paras() -> ParaProps {
    ParaProps {
        alignment: Some(docmeleon_text::Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        ..said_space(&Space::default())
    }
}

/// The space around a paragraph.
pub(super) fn said_space(space: &Space) -> ParaProps {
    ParaProps {
        above: Some(Length::twips(space.above.into())),
        below: Some(Length::twips(space.below.into())),
        none_between_same: Some(space.none_between),
        ..ParaProps::default()
    }
}

impl Shapes {
    /// Puts the styles in the document, or, if there are none, what most of the text has.
    pub(super) fn new(
        parts: &Parts<'_>,
        most: &Most,
        document: &mut Document,
        budget: &mut Budget,
    ) -> Result<Shapes, Error> {
        let font = |font: &file::Font| {
            let name = match &font.name[..] {
                "" => mac_font::name(font.number).unwrap_or("Geneva"),
                name => name,
            };
            // One that Apple gave no number has letters.
            Font {
                name: name.into(),
                number: mac_font::number(name).map_or(mac_font::GENEVA, |found| found.0),
            }
        };
        let across = Unit::per_inch(parts.setup.across.into());
        let mut shapes = Shapes {
            fonts: parts.fonts.iter().map(font).collect(),
            no_font: Font { name: "Geneva".into(), number: mac_font::GENEVA },
            colors: parts.colors.iter().map(|of| color(of.rgb)).collect(),
            fills: parts
                .colors
                .iter()
                .map(|of| if of.rgb == Rgb::WHITE { Color::Auto } else { Color::Rgb(of.rgb) })
                .collect(),
            across,
            origin: [most.ruler.left, most.ruler.right].map(|n| Length::new(n.into(), across)),
            ids: Vec::new(),
            full: Vec::new(),
            plain: Default::default(),
        };
        if parts.styles.iter().all(Option::is_none) {
            let CharProps { font, size, .. } = shapes.chars(&most.look);
            let paras = shapes.paras(&most.ruler, &Space::default(), false);
            document.default_chars = CharProps { font, size, ..CharProps::default() };
            document.default_paras = ParaProps { line_spacing: paras.line_spacing, ..ParaProps::default() };
            shapes.plain = (document.default_chars.clone(), document.default_paras.clone());
            return Ok(shapes);
        }
        for style in &parts.styles {
            let kind = |style: &file::Style| match style.ruler {
                Some(_) => StyleKind::Paragraph,
                None => StyleKind::Character,
            };
            let id = StyleId(shapes.ids.iter().flatten().count() as u32);
            shapes.ids.push(style.as_ref().map(|style| (id, kind(style))));
        }
        for (i, style) in parts.styles.iter().enumerate() {
            let Some(style) = style else { continue };
            let tabs = style.ruler.as_ref().map_or(0, |ruler| ruler.tabs.len());
            budget.memory(size_of::<Style>() + 256 + 2 * tabs * size_of::<TabStop>())?;
            document.styles.push(shapes.style(i + 1, style, &parts.styles));
        }
        shapes.full = document.styles_in_full(budget)?;
        Ok(shapes)
    }

    pub(super) fn font(&self, number: u16) -> &Font {
        self.fonts.get(usize::from(number)).unwrap_or(&self.no_font)
    }

    /// A size that letters can have. WriteNow takes all, but no page has room for the largest.
    pub(super) fn size(&self, points: u16) -> u16 {
        match points {
            0 => 12,
            1..=473 => points,
            _ => 127,
        }
    }

    pub(super) fn fill(&self, number: u8) -> Color {
        self.fills.get(usize::from(number)).copied().unwrap_or_default()
    }

    /// All that a look says.
    fn chars(&self, look: &Look) -> CharProps {
        let on = |bit: u8| Some(look.style & bit != 0);
        let wider = i64::from(look.style & 0x40 != 0) - i64::from(look.style & 0x20 != 0);
        CharProps {
            font: Some(self.font(look.font).name.clone()),
            size: Some(Length::points(self.size(look.size).into())),
            bold: on(1),
            italic: on(2),
            underline: Some(match look.underline {
                _ if look.style & 4 != 0 => Underline::Single,
                2 => Underline::Double,
                4 | 16 => Underline::Thick,
                8 => Underline::Single,
                32 => Underline::Dashed,
                64 => Underline::Dotted,
                _ => Underline::None,
            }),
            strike: Some(if look.strike & 0x80 != 0 { Strike::Single } else { Strike::None }),
            outline: on(8),
            shadow: on(16),
            color: Some(self.colors.get(usize::from(look.color)).copied().unwrap_or_default()),
            position: Some(match look.shift {
                0 => Position::Normal,
                n => Position::Raised(Length::points(n.into())),
            }),
            spacing: Some(Length::points(wider)),
            ..CharProps::default()
        }
    }

    /// All that a ruler says, of text on the page or in a cell, and the space around it.
    pub(super) fn paras(&self, ruler: &Ruler, space: &Space, in_cell: bool) -> ParaProps {
        use docmeleon_text::Alignment as Is;
        let across = |n: i64| Length::new(n, self.across);
        let origin = if in_cell { [Length::ZERO, Length::points(LINE)] } else { self.origin };
        let [left, right, first] = [ruler.left, ruler.right, ruler.first].map(|n| across(n.into()));
        let mut tabs: Vec<TabStop> = Vec::new();
        for tab in &ruler.tabs {
            let kind = match tab.kind {
                items::TabKind::Left => TabKind::Left,
                items::TabKind::Center => TabKind::Center,
                items::TabKind::Right => TabKind::Right,
                items::TabKind::Decimal => TabKind::Decimal,
            };
            tabs.push(TabStop {
                position: across(tab.position.into()) - origin[0],
                kind,
                ..TabStop::default()
            });
        }
        // Of two at one place the first counts.
        tabs.sort_by_key(|tab| tab.position);
        tabs.dedup_by_key(|tab| tab.position);
        let spacing = Length::points(ruler.spacing.into());
        ParaProps {
            alignment: Some(match ruler.alignment {
                Alignment::Left => Is::Left,
                Alignment::Justify => Is::Justify,
                Alignment::Center => Is::Center,
                Alignment::Right => Is::Right,
            }),
            left: Some(left - origin[0]),
            right: Some(right - origin[1]),
            first_line: Some(first - left),
            line_spacing: Some(match ruler.fixed && ruler.spacing > 0 {
                true => LineSpacing::Exactly(spacing),
                false => LineSpacing::AtLeast(spacing),
            }),
            tabs: Some(tabs),
            ..said_space(space)
        }
    }

    fn style(&self, number: usize, style: &file::Style, all: &[Option<file::Style>]) -> Style {
        let kind = if style.ruler.is_some() { StyleKind::Paragraph } else { StyleKind::Character };
        let of = |number: u8| all.get(usize::from(number).checked_sub(1)?)?.as_ref();
        // One of the same kind, and not itself.
        let id = |other: u8| {
            let (id, is) = (*self.ids.get(usize::from(other).checked_sub(1)?)?)?;
            (is == kind && usize::from(other) != number).then_some(id)
        };
        let base = of(style.base).filter(|base| base.ruler.is_some() == style.ruler.is_some());
        let mut chars = self.chars(&style.look);
        let mut paras = ParaProps::default();
        let set = |bits: u32| style.sets.chars & bits == bits;
        if kind == StyleKind::Paragraph {
            chars = match base {
                None => chars.beyond(&CharProps::default(), &unsaid_chars()),
                Some(base) => {
                    // What it says, and whatever else is not as in the style below.
                    let others = chars.without(&self.chars(&base.look));
                    chars.where_said(&said_chars(&chars, set), &others)
                }
            };
        } else {
            let on = |value: Option<bool>, bit: u8| value.filter(|&on| on || style.takes[0] & bit != 0);
            let is_looks = set(says::LOOK);
            let said = said_chars(&chars, set);
            let takes_line = style.takes[0] & 4 != 0 || style.takes[2] != 0;
            chars = CharProps {
                bold: on(said.bold, 1),
                italic: on(said.italic, 2),
                outline: on(said.outline, 8),
                shadow: on(said.shadow, 16),
                underline: said.underline.filter(|&line| line != Underline::None || takes_line),
                strike: said.strike.filter(|&line| line != Strike::None || style.takes[1] & 0x80 != 0),
                spacing: said
                    .spacing
                    .filter(|&n| is_looks && (n != Length::ZERO || style.takes[0] & 0x60 != 0)),
                ..said
            };
        }
        if let Some(ruler) = &style.ruler {
            let in_cell = is_in_cells(number, all);
            let full = self.paras(ruler, &style.space, in_cell);
            let base_is_in_cell = is_in_cells(style.base.into(), all);
            paras = match base.and_then(|base| Some((base.ruler.as_ref()?, &base.space))) {
                None => full.beyond(&ParaProps::default(), &unsaid_paras()),
                Some((base, space)) => {
                    let set = |bits: u16| style.sets.paras & bits == bits;
                    let others = full.without(&self.paras(base, space, base_is_in_cell));
                    full.where_said(&said_paras(&full, set), &others)
                }
            };
        }
        let name = match &style.name {
            Some(name) => name.clone(),
            None => STYLES.get(number - 1).map(|&name| name.to_owned()).unwrap_or_default(),
        };
        Style {
            name: if name.is_empty() { format!("Style {number}") } else { name },
            kind,
            based_on: id(style.base),
            next: id(style.next)
                .filter(|_| usize::from(style.next) != number && kind == StyleKind::Paragraph),
            chars,
            paras,
            item: None,
            own: match style.key {
                0 => Vec::new(),
                key => vec![Own { format: crate::NAME, key: KEY, data: Arc::from([key]) }],
            },
        }
    }

    /// The number of a paragraph's style, if the file has it, or else of the style of its text.
    pub(super) fn paragraph_style(&self, number: u8, own: u8) -> u8 {
        let is_there = |number: u8| {
            let known = self.ids.get(usize::from(number).wrapping_sub(1));
            matches!(known, Some(Some((_, StyleKind::Paragraph))))
        };
        if is_there(number) {
            number
        } else if is_there(own) {
            own
        } else {
            0
        }
    }

    pub(super) fn id(&self, number: u8) -> Option<StyleId> {
        self.ids.get(usize::from(number).checked_sub(1)?)?.map(|known| known.0)
    }

    fn full(&self, id: Option<StyleId>) -> &(CharProps, ParaProps) {
        id.and_then(|id| self.full.get(id.0 as usize)).unwrap_or(&self.plain)
    }

    /// The style of characters with this look in a paragraph with this style, and what the look says beyond both.
    pub(super) fn dress(&self, look: &Look, paragraph: u8) -> (Option<StyleId>, CharProps) {
        let is_of_chars = |number: &u8| {
            let known = self.ids.get(usize::from(*number).wrapping_sub(1));
            matches!(known, Some(Some((_, StyleKind::Character))))
        };
        let style = [look.char_style, look.note_style].into_iter().find(is_of_chars).and_then(|n| self.id(n));
        let below = &self.full(self.id(paragraph)).0;
        let base = match style {
            Some(_) => &self.full(style).0.over(below),
            None => below,
        };
        (style, self.chars(look).beyond(base, &unsaid_chars()))
    }

    /// The same for a paragraph's mark, which has no style of its own.
    pub(super) fn mark(&self, look: &Look, paragraph: u8) -> CharProps {
        self.chars(look).beyond(&self.full(self.id(paragraph)).0, &unsaid_chars())
    }

    pub(super) fn beyond_style(&self, props: &ParaProps, style: u8) -> ParaProps {
        props.beyond(&self.full(self.id(style)).1, &unsaid_paras())
    }
}

/// Whether a style is for text in cells, whose places count from the cell: Table Style and those that are based on it.
fn is_in_cells(number: usize, all: &[Option<file::Style>]) -> bool {
    let base = |&number: &usize| {
        let style = all.get(number.checked_sub(1)?)?.as_ref()?;
        Some(usize::from(style.base)).filter(|&n| n > 0)
    };
    std::iter::successors(Some(number), base).take(all.len()).any(|n| n == usize::from(TABLE))
}

/// Of all properties those that a style says, by its bits.
fn said_chars(full: &CharProps, set: impl Fn(u32) -> bool) -> CharProps {
    let mut said = full.clone();
    if !set(says::FONT) {
        said.font = None;
    }
    if !set(says::SIZE) {
        said.size = None;
    }
    if !set(says::COLOR) {
        said.color = None;
    }
    if !set(says::SHIFT) {
        said.position = None;
    }
    if !set(says::LOOK) {
        let CharProps { font, size, color, position, .. } = said;
        said = CharProps { font, size, color, position, ..CharProps::default() };
    }
    said
}

fn said_paras(full: &ParaProps, set: impl Fn(u16) -> bool) -> ParaProps {
    let of = |bits: u16| set(bits).then_some(());
    ParaProps {
        alignment: of(says::ALIGNMENT).and(full.alignment),
        left: of(says::LEFT).and(full.left),
        right: of(says::RIGHT).and(full.right),
        first_line: of(says::FIRST).and(full.first_line),
        line_spacing: of(says::SPACING).and(full.line_spacing),
        tabs: of(says::TABS).and(full.tabs.clone()),
        ..ParaProps::default()
    }
}
