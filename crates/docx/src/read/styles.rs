//! The style sheet (ECMA-376 part 1, 17.7), and what text comes to that has these styles.
//!
//! Word puts together what it says of a text otherwise than the model does. A property such as bold is off again where both the
//! paragraph's and the character style have it; the style of a table lies below that of a paragraph; and letters of East Asia, of
//! Hebrew and the like have fonts and sizes of their own. What the model would come to otherwise is said at the text itself.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Capitals, CharProps, Document, Item, ParaProps, Strike, Style, StyleId, StyleKind};

use super::lists::Lists;
use super::properties::{Chars, Lost, Names, Paras, Script};
use super::tables::TableStyles;
use crate::names::{Event, NO_STYLE, Node, Of, Xml, has, val_of};

/// How far styles that are based on others are followed.
const DEEPEST: usize = 100;

/// The list that a paragraph is an item of, by its name in the file, and the level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ItemOf {
    pub(super) list: Option<String>,
    pub(super) level: Option<usize>,
}

impl ItemOf {
    pub(super) fn read(node: &Node) -> ItemOf {
        ItemOf {
            list: val_of(node, "numId").map(|id| id.trim().to_owned()),
            level: val_of(node, "ilvl").and_then(|n| n.trim().parse().ok()),
        }
    }

    /// The list, if it is one. The number 0 says that there is none.
    pub(super) fn list(&self) -> Option<&str> {
        self.list.as_deref().filter(|list| *list != "0")
    }
}

/// What a style comes to with those it is based on, without what the document says of all text.
#[derive(Debug, Default)]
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
    paragraph: HashMap<String, StyleId>,
    character: HashMap<String, StyleId>,
    full: Vec<Full>,
    /// The style of a paragraph that names none.
    pub(super) normal: Option<StyleId>,
    /// There is an empty one for paragraphs that have none.
    has_none: bool,
    /// What is said of all text.
    pub(super) chars: Chars,
    pub(super) paras: Paras,
    pub(super) tables: TableStyles,
    known: HashMap<Styled, Rc<CharProps>>,
}

/// A style as the file has it.
struct Raw<'a> {
    id: String,
    kind: StyleKind,
    node: Node<'a>,
}

impl Sheet {
    /// Reads the styles into the document, with what it says of all text.
    pub(super) fn read(
        text: &str,
        names: &mut Names,
        lists: &mut Lists,
        document: &mut Document,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Sheet, Error> {
        let mut sheet = Sheet::default();
        let mut raw: Vec<Raw> = Vec::new();
        let mut xml = Xml::new(text);
        budget.work(text.len())?;
        while let Some(event) = xml.next() {
            let Event::Start(e) = event else { continue };
            if e.is(Of::Word, "rPrDefault") {
                let node = xml.node(e);
                sheet.chars = node.child("rPr").map(|n| names.chars(n, lost)).unwrap_or_default();
            } else if e.is(Of::Word, "pPrDefault") {
                let node = xml.node(e);
                sheet.paras = node.child("pPr").map(|n| Paras::read(n, lost)).unwrap_or_default();
            } else if e.is(Of::Word, "style") {
                let before = xml.place();
                let node = xml.node(e);
                budget.memory(2 * (xml.place() - before) + size_of::<Raw>())?;
                let Some(id) = node.get("styleId").map(str::to_owned) else { continue };
                let kind = match node.get("type") {
                    Some("character") => StyleKind::Character,
                    None | Some("paragraph") => StyleKind::Paragraph,
                    Some("table") => {
                        sheet.tables.add(&id, &node, names, lost);
                        continue;
                    }
                    // Those of lists, which the lists name themselves.
                    _ => continue,
                };
                let is_default = has(&node, "default");
                let says = ["basedOn", "pPr", "rPr"].iter().any(|name| node.child(name).is_some());
                if id == NO_STYLE && kind == StyleKind::Paragraph && !says {
                    sheet.has_none = true;
                    continue;
                }
                let name = val_of(&node, "name");
                // The one that says nothing, which every character has.
                if kind == StyleKind::Character && is_default || sheet.known_as(kind).contains_key(&id) {
                    continue;
                }
                let place = StyleId(raw.len() as u32);
                if kind == StyleKind::Paragraph
                    && (is_default || sheet.normal.is_none() && name == Some("Normal"))
                {
                    sheet.normal = Some(place);
                }
                sheet.known_as(kind).insert(id.clone(), place);
                raw.push(Raw { id, kind, node });
            }
        }
        sheet.defaults(names);
        document.default_chars = sheet.chars.props.clone();
        document.default_paras = sheet.paras.beyond(&Paras::default(), &sheet.paras);

        budget.memory(raw.len().saturating_mul(size_of::<Style>() + 2 * size_of::<Full>()))?;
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
                next = sheet.base(&raw[at]).map(|id| id.0 as usize);
            }
            for at in path.into_iter().rev() {
                let base = sheet.base(&raw[at]).filter(|base| base.0 as usize != at);
                let style = sheet.style(&raw[at], at, base, names, lists, document, lost, budget)?;
                document.styles[at] = style;
            }
        }
        Ok(sheet)
    }

    fn known_as(&mut self, kind: StyleKind) -> &mut HashMap<String, StyleId> {
        match kind {
            StyleKind::Paragraph => &mut self.paragraph,
            StyleKind::Character => &mut self.character,
        }
    }

    /// The style that one is based on.
    fn base(&self, raw: &Raw) -> Option<StyleId> {
        let id = val_of(&raw.node, "basedOn")?;
        match raw.kind {
            StyleKind::Paragraph => self.paragraph.get(id).copied(),
            StyleKind::Character => self.character.get(id).copied(),
        }
    }

    /// Without a word on it text is in Times New Roman of 10 points, and no line of a paragraph stands alone on a page.
    fn defaults(&mut self, names: &mut Names) {
        let Chars { props, complex, .. } = &mut self.chars;
        props.font.get_or_insert_with(|| names.known("Times New Roman"));
        props.size.get_or_insert(Length::points(10));
        complex.size.get_or_insert(Length::points(10));
        self.paras.props.widow_control.get_or_insert(true);
    }

    #[expect(clippy::too_many_arguments, reason = "all that a style can say something of")]
    fn style(
        &mut self,
        raw: &Raw,
        at: usize,
        base: Option<StyleId>,
        names: &mut Names,
        lists: &mut Lists,
        document: &mut Document,
        lost: &mut Lost,
        budget: &mut Budget,
    ) -> Result<Style, Error> {
        let node = &raw.node;
        let own = node.child("rPr").map(|node| names.chars(node, lost)).unwrap_or_default();
        let nothing = Full::default();
        let under = base.map_or(&nothing, |base| &self.full[base.0 as usize]);
        let mut full = Full { chars: own.over(&under.chars), ..Full::default() };
        let name = shown_name(val_of(node, "name").unwrap_or(&raw.id).trim());
        let mut style =
            Style { name, kind: raw.kind, based_on: base, chars: own.props.clone(), ..Style::default() };
        if raw.kind == StyleKind::Paragraph {
            style.next = val_of(node, "next").and_then(|id| self.paragraph.get(id).copied());
            style.next = style.next.filter(|next| next.0 as usize != at);
            let own = node.child("pPr").map(|node| Paras::read(node, lost)).unwrap_or_default();
            let item = node.child("pPr").and_then(|n| n.child("numPr")).map(ItemOf::read);
            let mut said = own.clone();
            full.item = under.item.clone();
            if let Some(item) = item {
                full.item = ItemOf {
                    list: item.list.or_else(|| under.item.list.clone()),
                    level: item.level.or(under.item.level),
                };
                if let Some(list) = full.item.list().map(str::to_owned) {
                    let level = lists.level_of_style(&list, &raw.id).or(full.item.level).unwrap_or(0);
                    full.item.level = Some(level);
                    // What the level says of paragraphs comes before what the style does.
                    if let Some(of) = lists.level(&list, level) {
                        said = own.over(&of.paras);
                        let made = lists.list(&list, &mut document.lists, budget)?;
                        style.item = made.map(|list| Item { list, level: level as u8, start: None });
                    }
                }
            }
            budget.memory(
                4 * size_of::<docmeleon_text::TabStop>() * (said.tab_count() + under.paras.tab_count()),
            )?;
            full.paras = said.over(&under.paras);
            full.bare = own.over(&under.bare);
            let below = under.paras.over(&self.paras);
            style.paras = said.beyond(&below, &full.paras.over(&self.paras));
        }
        self.full[at] = full;
        Ok(style)
    }

    /// The paragraph style with this name in the file.
    pub(super) fn paragraph(&self, id: Option<&str>) -> Option<StyleId> {
        if self.has_none && id == Some(NO_STYLE) {
            return None;
        }
        id.and_then(|id| self.paragraph.get(id).copied()).or(self.normal)
    }

    pub(super) fn character(&self, id: &str) -> Option<StyleId> {
        self.character.get(id).copied()
    }

    /// What a style comes to.
    pub(super) fn full(&self, id: Option<StyleId>) -> Option<&Full> {
        id.and_then(|id| self.full.get(id.0 as usize))
    }

    /// The font that text is in which says no other.
    pub(super) fn font<'a>(
        &'a self,
        paragraph: Option<StyleId>,
        character: Option<StyleId>,
        look: &'a Look,
    ) -> Option<&'a str> {
        let of = |id| self.full(id).and_then(|full| full.chars.props.font.as_deref());
        let own = of(character).or_else(|| of(paragraph));
        own.or(look.chars.props.font.as_deref()).or(self.chars.props.font.as_deref())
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
        let mut under = of_paragraph.of(script);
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

/// Properties that are on in both of two styles are off again, unless they are on in all of the text (17.7.3).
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

/// Names that a file has in small letters, and Word shows with capitals.
const SHOWN: &[(&str, &str)] = &[
    ("header", "Header"),
    ("footer", "Footer"),
    ("caption", "Caption"),
    ("page number", "Page Number"),
    ("line number", "Line Number"),
    ("footnote text", "Footnote Text"),
    ("footnote reference", "Footnote Reference"),
    ("endnote text", "Endnote Text"),
    ("endnote reference", "Endnote Reference"),
    ("table of figures", "Table of Figures"),
];

/// The same of names with a number behind them.
const SHOWN_WITH_NUMBER: &[(&str, &str)] =
    &[("heading ", "Heading "), ("toc ", "TOC "), ("index ", "Index ")];

/// A style's name as Word shows it.
fn shown_name(name: &str) -> String {
    other_name(name, |(file, shown)| (file, shown))
}

/// The name in a file of a style that Word shows with this one.
pub(crate) fn file_name(name: &str) -> String {
    other_name(name, |(file, shown)| (shown, file))
}

fn other_name(
    name: &str,
    way: impl Fn((&'static str, &'static str)) -> (&'static str, &'static str),
) -> String {
    let mut all = SHOWN.iter().copied().map(&way);
    if let Some((_, other)) = all.find(|(own, _)| *own == name) {
        return other.to_owned();
    }
    for (own, other) in SHOWN_WITH_NUMBER.iter().copied().map(&way) {
        let number = name.strip_prefix(own).filter(|n| matches!(n.as_bytes(), [b'1'..=b'9']));
        if let Some(number) = number {
            return format!("{other}{number}");
        }
    }
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for (file, shown) in
            [("heading 1", "Heading 1"), ("toc 9", "TOC 9"), ("Normal", "Normal"), ("header", "Header")]
        {
            assert_eq!((shown_name(file).as_str(), file_name(shown).as_str()), (shown, file));
        }
        assert_eq!(shown_name("heading 10"), "heading 10");
    }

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
        assert_eq!(of(&bold(true), &bold(true), &bold(true)), Some(true));
        assert_eq!(of(&nothing, &bold(true), &nothing), Some(true));
    }
}
