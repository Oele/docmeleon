//! The style sheet ([MS-DOC] 2.9.271), and what text comes to that has these styles.
//!
//! Word puts together what it says of a text otherwise than the model does. A property such as bold is off again where both the
//! paragraph's and the character style have it; the style of a table lies below that of a paragraph; and letters of East Asia, of
//! Hebrew and the like have fonts and sizes of their own. What the model would come to otherwise is said at the text itself.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{
    Capitals, CharProps, Document, Item, ParaProps, Strike, Style, StyleId, StyleKind, TabStop,
};

use super::lists::Lists;
use super::properties::{Chars, Fonts, ItemOf, Lost, Paras, Script, read_chars, read_paras, with_long_ones};
use super::tables::TableStyles;
use crate::names::{NO_STYLE, name_of, shown_name};
use crate::prl::prls;
use crate::records::{Records, StyleOf};

/// How far styles that are based on others are followed.
const DEEPEST: usize = 100;
/// The number of the character style that says nothing, which all text has, and its place in the sheet.
const NO_CHARACTER_STYLE: (u16, usize) = (65, 10);

/// What a style comes to with those it is based on, without what the document says of all text.
#[derive(Clone, Debug, Default)]
pub(super) struct Full {
    pub(super) chars: Chars,
    pub(super) paras: Paras,
    /// The same without what the levels of lists say.
    pub(super) bare: Paras,
    pub(super) item: ItemOf,
}

/// What a table says of the text in a cell.
#[derive(Debug, Default)]
pub(super) struct Look {
    /// Looks that are the same have the same number; 0 is none.
    pub(super) number: usize,
    pub(super) chars: Chars,
    pub(super) paras: Paras,
}

/// Text in a paragraph style and a character style, with the number of what a table says of it, in letters of a script.
type Styled = (Option<StyleId>, Option<StyleId>, usize, Script);

/// The styles of a file.
#[derive(Debug, Default)]
pub(super) struct Sheet {
    /// Which style of the document each one of the file is, and what kind.
    ids: Vec<Option<(StyleKind, StyleId)>>,
    /// The one for paragraphs that have none, and what it says: they say that themselves in the model.
    none: Option<usize>,
    full_none: Full,
    /// What each style of the document comes to.
    full: Vec<Full>,
    /// What is said of all text.
    pub(super) chars: Chars,
    pub(super) paras: Paras,
    pub(super) tables: TableStyles,
    known: HashMap<Styled, Rc<CharProps>>,
}

impl Sheet {
    /// Reads the styles into the document, with what is so of all text.
    pub(super) fn read(
        records: &Records,
        fonts: &Fonts,
        lists: &mut Lists,
        document: &mut Document,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Sheet, Error> {
        let mut sheet = Sheet::default();
        sheet.defaults(records, fonts);
        document.default_chars = sheet.chars.props.clone();
        document.default_paras = sheet.paras.beyond(&Paras::default(), &sheet.paras);
        budget.memory(records.styles.len().saturating_mul(size_of::<Style>() + 2 * size_of::<Full>()))?;
        let mut raw: Vec<(usize, &StyleOf)> = Vec::new();
        for (number, style) in records.styles.iter().enumerate() {
            let mut id = None;
            if let Some(style) = style {
                let (known, place) = NO_CHARACTER_STYLE;
                let is_nothing = style.known == known || number == place && style.kind == 2;
                let kind = match style.kind {
                    1 => Some(StyleKind::Paragraph),
                    2 => Some(StyleKind::Character),
                    _ => None,
                };
                if style.kind == 3 {
                    sheet.tables.add(number as u16, style, records, fonts, lost);
                } else if is_none(style) {
                    sheet.none = Some(number);
                    let said =
                        |which: usize| records.table.get(style.said[which].clone()).unwrap_or_default();
                    sheet.full_none.chars = read_chars(prls(said(2)), &Chars::default(), fonts, lost).0;
                    for said in with_long_ones(records, said(1)) {
                        let (more, _) = read_paras(prls(said), &Paras::default(), lost);
                        sheet.full_none.paras = more.over(&sheet.full_none.paras);
                    }
                } else if let Some(kind) = kind.filter(|_| !is_nothing) {
                    id = Some((kind, StyleId(raw.len() as u32)));
                    raw.push((number, style));
                }
            }
            sheet.ids.push(id);
        }
        sheet.full.resize_with(raw.len(), Full::default);
        document.styles.resize_with(raw.len(), Style::default);
        let mut is_done = vec![false; raw.len()];
        for start in 0..raw.len() {
            // Down to a style that is done or is based on none, and back.
            let mut path = Vec::new();
            let mut next = Some(start);
            while let Some(at) = next.filter(|&at| !is_done[at] && path.len() < DEEPEST) {
                is_done[at] = true;
                path.push(at);
                next = sheet.base(raw[at].1).map(|id| id.0 as usize);
            }
            for at in path.into_iter().rev() {
                let base = sheet.base(raw[at].1).filter(|base| base.0 as usize != at);
                let source = Source { records, fonts, number: raw[at].0, style: raw[at].1 };
                let style = sheet.style(&source, at, base, lists, document, lost, budget)?;
                document.styles[at] = style;
            }
        }
        sheet.break_circles(document);
        Ok(sheet)
    }

    /// Without a word on it text is of 10 points, and no line of a paragraph stands alone on a page.
    fn defaults(&mut self, records: &Records, fonts: &Fonts) {
        let [west, east, _, complex] = records.usual_fonts;
        let Chars { props, east: of_east, complex: of_complex, font, .. } = &mut self.chars;
        props.font = Some(fonts.name(west).unwrap_or_else(|| "Times New Roman".into()));
        *font = Some(west);
        of_east.font = fonts.name(east);
        of_complex.font = fonts.name(complex).or_else(|| props.font.clone());
        props.size = Some(Length::points(10));
        of_complex.size = Some(Length::points(10));
        self.paras.props.widow_control = Some(true);
    }

    /// Styles that are based on each other in a circle are based on none.
    fn break_circles(&self, document: &mut Document) {
        for start in 0..document.styles.len() {
            let (mut at, mut steps) = (Some(StyleId(start as u32)), 0);
            while let Some(id) = at {
                at = document.styles.get(id.0 as usize).and_then(|style| style.based_on);
                steps += 1;
                if steps > document.styles.len() || at == Some(StyleId(start as u32)) {
                    document.styles[start].based_on = None;
                    break;
                }
            }
        }
    }

    /// The style of the document that a number of the file means, if it is of this kind.
    fn id(&self, number: u16, kind: StyleKind) -> Option<StyleId> {
        let (own, id) = self.ids.get(usize::from(number)).copied().flatten()?;
        (own == kind).then_some(id)
    }

    /// The style that one is based on.
    fn base(&self, style: &StyleOf) -> Option<StyleId> {
        let kind = if style.kind == 1 { StyleKind::Paragraph } else { StyleKind::Character };
        self.id(style.base?, kind)
    }

    #[expect(clippy::too_many_arguments, reason = "all that a style can say something of")]
    fn style(
        &mut self,
        source: &Source,
        at: usize,
        base: Option<StyleId>,
        lists: &mut Lists,
        document: &mut Document,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Style, Error> {
        let &Source { records, fonts, number, style: raw } = source;
        let said = |which: usize| records.table.get(raw.said[which].clone()).unwrap_or_default();
        budget.work(said(1).len() + said(2).len())?;
        let nothing = Full::default();
        let under = base.map_or(&nothing, |base| &self.full[base.0 as usize]);
        let (own, _) = read_chars(prls(said(2)), &under.chars, fonts, lost);
        let mut full = Full { chars: own.over(&under.chars), ..Full::default() };
        let kind = if raw.kind == 1 { StyleKind::Paragraph } else { StyleKind::Character };
        let mut style = Style {
            name: name_of(raw.known).unwrap_or_else(|| shown_name(&raw.name)),
            kind,
            based_on: base,
            chars: own.props.clone(),
            ..Style::default()
        };
        if kind == StyleKind::Paragraph {
            style.next = self.id(raw.next, kind).filter(|next| next.0 as usize != at);
            let mut own = Paras::default();
            let mut item = ItemOf::default();
            for said in with_long_ones(records, said(1)) {
                let (more, place) = read_paras(prls(said), &under.paras, lost);
                own = more.over(&own);
                item = ItemOf { list: place.item.list.or(item.list), level: place.item.level.or(item.level) };
            }
            // Word's own headings have their level by what they are.
            if let level @ 1..=9 = number {
                own.props.outline_level = Some(level as u8);
            }
            let mut said = own.clone();
            full.item = under.item.clone();
            if item != ItemOf::default() {
                full.item =
                    ItemOf { list: item.list.or(under.item.list), level: item.level.or(under.item.level) };
                if let Some(list) = full.item.list() {
                    let of_style = lists.level_of_style(list, number as u16).map(|level| level as u8);
                    let level = item.level.or(of_style).or(full.item.level).unwrap_or(0);
                    full.item.level = Some(level);
                    // What the level says of paragraphs comes before what the style does.
                    if let Some(of) = lists.level(list, usize::from(level)) {
                        said = own.over(&of.paras);
                        let made = lists.list(list, &mut document.lists, budget)?;
                        style.item = made.map(|list| Item { list, level, start: None });
                    }
                }
            }
            budget.memory(4 * size_of::<TabStop>() * (said.tab_count() + under.paras.tab_count()))?;
            full.paras = said.over(&under.paras);
            full.bare = own.over(&under.bare);
            let below = under.paras.over(&self.paras);
            style.paras = said.beyond(&below, &full.paras.over(&self.paras));
        }
        self.full[at] = full;
        Ok(style)
    }

    /// The paragraph style with this number in the file. One that is not there is the first, "Normal".
    pub(super) fn paragraph(&self, number: u16) -> Option<StyleId> {
        if self.none == Some(usize::from(number)) {
            return None;
        }
        self.id(number, StyleKind::Paragraph).or_else(|| self.id(0, StyleKind::Paragraph))
    }

    /// What a paragraph says itself before it says anything: what the style says that stands for none.
    pub(super) fn said_without_style(&self, number: u16) -> Paras {
        let is_none = self.none == Some(usize::from(number));
        if is_none { self.full_none.paras.clone() } else { Paras::default() }
    }

    pub(super) fn character(&self, number: u16) -> Option<StyleId> {
        self.id(number, StyleKind::Character)
    }

    /// What a style comes to.
    pub(super) fn full(&self, id: Option<StyleId>) -> Option<&Full> {
        id.and_then(|id| self.full.get(id.0 as usize))
    }

    /// The number of the font that text is in which says no other.
    pub(super) fn font(
        &self,
        paragraph: Option<StyleId>,
        character: Option<StyleId>,
        look: &Look,
    ) -> Option<u16> {
        let of = |id| self.full(id).and_then(|full| full.chars.font);
        let of_paragraph = if paragraph.is_none() { self.full_none.chars.font } else { of(paragraph) };
        of(character).or(of_paragraph).or(look.chars.font).or(self.chars.font)
    }

    /// What text is with these styles where it says nothing itself, for what is on or off as its style is not.
    pub(super) fn below(
        &mut self,
        (paragraph, character): (Option<StyleId>, Option<StyleId>),
        look: &Look,
        budget: &mut Budget,
    ) -> Result<Chars, Error> {
        let of = (paragraph, character);
        let mut below = Chars::default();
        for script in [Script::Complex, Script::West] {
            let unsaid = self.unsaid(of, look, script, budget)?;
            let [above, under] = [character, paragraph]
                .map(|id| self.full(id).map(|full| full.chars.of(script)).unwrap_or_default());
            let props = unsaid.over(&above).over(&under).over(&self.chars.of(script));
            if script == Script::Complex {
                below.complex.bold_and_italic(&props);
            } else {
                below.props = props;
            }
        }
        Ok(below)
    }

    /// What text of a script has to say with these styles to come to what Word shows, where it says nothing itself.
    pub(super) fn unsaid(
        &mut self,
        (paragraph, character): (Option<StyleId>, Option<StyleId>),
        look: &Look,
        script: Script,
        budget: &mut Budget,
    ) -> Result<Rc<CharProps>, Error> {
        let key = (paragraph, character, look.number, script);
        if let Some(known) = self.known.get(&key) {
            return Ok(known.clone());
        }
        budget.memory(3 * size_of::<CharProps>())?;
        let nothing = Chars::default();
        let [of_paragraph, of_character] =
            [paragraph, character].map(|id| self.full(id).map_or(&nothing, |full| &full.chars));
        let all = &self.chars;
        let have = of_character.props.over(&of_paragraph.props).over(&all.props);
        let defaults = all.of(script);
        let none = &self.full_none.chars;
        let mut under = if paragraph.is_none() { none.of(script) } else { of_paragraph.of(script) };
        if look.number > 0 {
            // What the paragraph's style has as all text has it gives way to the table's.
            under = under.without(&defaults).over(&look.chars.of(script)).over(&under);
        }
        let mut wanted = of_character.of(script).over(&under);
        toggle(&mut wanted, &of_character.of(script), &under, &defaults);
        let unsaid = Rc::new(wanted.over(&defaults).without(&have));
        self.known.insert(key, unsaid.clone());
        Ok(unsaid)
    }

    /// The same of a paragraph, for what a table says.
    pub(super) fn unsaid_paras(&self, paragraph: Option<StyleId>, look: &Look) -> ParaProps {
        if look.number == 0 {
            return ParaProps::default();
        }
        let nothing = Paras::default();
        let under = &self.full(paragraph).map_or(&nothing, |full| &full.paras).props;
        let all = &self.paras.props;
        let wanted = under.without(all).over(&look.paras.props).over(under).over(all);
        wanted.without(&under.over(all))
    }

    /// The looks of a mark at the end of a paragraph, or of a label, which have no style of their own in the model.
    pub(super) fn beside_style(&self, character: Option<StyleId>) -> CharProps {
        self.full(character).map(|full| full.chars.props.clone()).unwrap_or_default()
    }
}

/// Whether a style stands for none: its other name says so.
fn is_none(style: &StyleOf) -> bool {
    style.kind == 1 && style.base.is_none() && style.name.split(',').any(|name| name == NO_STYLE)
}

/// A style, and what it says itself.
struct Source<'r> {
    records: &'r Records<'r>,
    fonts: &'r Fonts,
    number: usize,
    style: &'r StyleOf,
}

/// Properties that are on in both of two styles are off again, unless they are on in all of the text.
pub(crate) fn toggle(wanted: &mut CharProps, character: &CharProps, under: &CharProps, all: &CharProps) {
    let both = |of: fn(&CharProps) -> Option<bool>| -> Option<bool> {
        let (above, below) = (of(character)?, of(under).or(of(all)).unwrap_or(false));
        Some(of(all) == Some(true) || above != below)
    };
    wanted.bold = both(|chars| chars.bold).or(wanted.bold);
    wanted.italic = both(|chars| chars.italic).or(wanted.italic);
    wanted.outline = both(|chars| chars.outline).or(wanted.outline);
    wanted.shadow = both(|chars| chars.shadow).or(wanted.shadow);
    wanted.hidden = both(|chars| chars.hidden).or(wanted.hidden);
    let below = under.capitals.or(all.capitals).unwrap_or_default();
    wanted.capitals = match (character.capitals, below) {
        (Some(Capitals::None), below) => Some(below),
        (Some(above), below) if above == below => Some(all.capitals.unwrap_or_default()),
        (Some(_), Capitals::All) => Some(Capitals::All),
        (above, _) => above.or(wanted.capitals),
    };
    let below = under.strike.or(all.strike).unwrap_or_default();
    wanted.strike = match (character.strike, below) {
        (Some(Strike::None), below) => Some(below),
        (Some(above), below) if above == below => Some(all.strike.unwrap_or_default()),
        (Some(_), Strike::Double) => Some(Strike::Double),
        (above, _) => above.or(wanted.strike),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_in_both_is_off() {
        let bold = |on| CharProps { bold: Some(on), ..CharProps::default() };
        let of = |above: &CharProps, below: &CharProps, all: &CharProps| {
            let mut wanted = above.over(below);
            toggle(&mut wanted, above, below, all);
            wanted.bold
        };
        let nothing = CharProps::default();
        assert_eq!(of(&bold(true), &bold(true), &nothing), Some(false));
        assert_eq!(of(&bold(false), &bold(true), &nothing), Some(true));
        assert_eq!(of(&bold(true), &nothing, &nothing), Some(true));
        assert_eq!(of(&nothing, &bold(true), &nothing), Some(true));
    }
}
