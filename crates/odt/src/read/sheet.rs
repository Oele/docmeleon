//! The styles of a file, and what they come to.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::xml::{Element, Event, Node, Xml};
use docmeleon_text::{CharProps, Font, FontFamily, Item, ParaProps, Paragraph, Style, StyleId, StyleKind};

use super::Reader;
use super::chars::{Fonts, Look, family_name};
use super::paras::Stand;
use crate::names::Of;
use crate::units;

/// How far tab stops are apart in a file that does not say it: 2 cm, as in LibreOffice.
const USUAL_TAB: Length = Length::from_smallest(720_000);

/// What styles are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    Paragraph,
    Text,
    Section,
    Table,
    Column,
    Row,
    Cell,
    Graphic,
}

const FAMILIES: [&str; 8] =
    ["paragraph", "text", "section", "table", "table-column", "table-row", "table-cell", "graphic"];

/// The style that programs have for text without another.
pub(crate) const USUAL: &str = "Standard";

/// One kind of styles: those for all to use, or those that belong to one part's text.
#[derive(Default)]
pub(super) struct Set<'a> {
    styles: [HashMap<String, Rc<Node<'a, Of>>>; 8],
    pub(super) lists: HashMap<String, Rc<Node<'a, Of>>>,
    pub(super) layouts: HashMap<String, Rc<Node<'a, Of>>>,
}

/// All styles of a file.
#[derive(Default)]
pub(super) struct Sheet<'a> {
    pub(super) common: Set<'a>,
    pub(super) automatic: Set<'a>,
    /// The names of the common ones for paragraphs and characters, in the file's order.
    order: Vec<(Family, String)>,
    defaults: [Option<Node<'a, Of>>; 8],
    pub(super) fonts: Fonts,
    /// The places of common styles in the document.
    ids: [HashMap<String, StyleId>; 2],
    /// What each of the document's styles comes to.
    looks: Vec<(Look, Stand)>,
    /// What a paragraph comes to by the name of its style.
    resolved: HashMap<String, Rc<Resolved>>,
    /// The styles of paragraphs that name none: of the text, and of headings by their level.
    usual: [Option<Rc<str>>; 11],
    /// The numbers of headings.
    pub(super) outline: Option<Rc<Node<'a, Of>>>,
    is_ready: bool,
}

/// What a paragraph comes to that names a style.
#[derive(Default)]
pub(super) struct Resolved {
    /// The document's style.
    pub(super) id: Option<StyleId>,
    pub(super) look: Look,
    pub(super) stand: Stand,
    /// What the document says there already: the style with the defaults.
    pub(super) chars_below: CharProps,
    pub(super) paras_below: ParaProps,
    /// The page that it starts on.
    pub(super) master: Option<String>,
    /// The list that it says; an empty name for none.
    pub(super) list: Option<String>,
    /// Whether it says where it begins itself, more than its list does: its margin, and its first line.
    pub(super) has_indents: [bool; 2],
}

impl<'a> Sheet<'a> {
    /// A style by its name: one that belongs to the text goes before one for all.
    pub(super) fn style(&self, family: Family, name: &str) -> Option<&Rc<Node<'a, Of>>> {
        let at = family as usize;
        self.automatic.styles[at].get(name).or_else(|| self.common.styles[at].get(name))
    }

    /// The style of a paragraph that names none: that of headings of its level, if it is one, or else the one that all programs
    /// have. An empty name if the file has neither.
    pub(super) fn usual_style(&self, level: u8) -> Rc<str> {
        self.usual[usize::from(level)].clone().or(self.usual[0].clone()).unwrap_or_default()
    }

    /// An empty paragraph that the file does not have itself.
    pub(super) fn empty_paragraph(&self) -> Paragraph {
        Paragraph { style: self.id(Family::Paragraph, &self.usual_style(0)), ..Paragraph::default() }
    }

    /// The style and those that it is based on, nearest first. A circle ends somewhere.
    pub(super) fn chain(&self, family: Family, name: &str) -> impl Iterator<Item = &Rc<Node<'a, Of>>> {
        let first = self.style(family, name);
        let most = self.common.styles[family as usize].len() + 1;
        // Only common styles have others based on them.
        let next = move |node: &&Rc<Node<'a, Of>>| {
            self.common.styles[family as usize].get(node.get("parent-style-name")?)
        };
        std::iter::successors(first, next).take(most)
    }

    /// An attribute of the properties of a style that is not for text, or of those that it is based on.
    pub(super) fn find<T>(
        &self,
        family: Family,
        name: Option<&str>,
        get: impl Fn(&Node<'a, Of>) -> Option<T>,
    ) -> Option<T> {
        let kind = match family {
            Family::Section => "section-properties",
            Family::Table => "table-properties",
            Family::Column => "table-column-properties",
            Family::Row => "table-row-properties",
            Family::Cell => "table-cell-properties",
            _ => "graphic-properties",
        };
        let mut chain = name.into_iter().flat_map(|name| self.chain(family, name));
        let of_default = || self.defaults[family as usize].as_ref()?.child(kind).and_then(&get);
        chain.find_map(|style| style.child(kind).and_then(&get)).or_else(of_default)
    }

    /// The document's style for characters or for paragraphs.
    pub(super) fn id(&self, family: Family, name: &str) -> Option<StyleId> {
        self.ids[usize::from(family == Family::Text)].get(name).copied()
    }

    /// What one of the document's styles comes to.
    pub(super) fn look_of(&self, id: StyleId) -> Option<&(Look, Stand)> {
        self.looks.get(id.0 as usize)
    }

    /// Other parts have other styles of their own.
    pub(super) fn start_part(&mut self) {
        self.automatic = Set::default();
        self.resolved.clear();
    }
}

impl<'a> Reader<'a> {
    /// An element as a whole, paid for.
    pub(super) fn node(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: Element<'a, Of>,
    ) -> Result<Node<'a, Of>, Error> {
        let start = xml.place();
        let node = xml.node(element);
        // An empty element of four letters takes twenty times as much.
        self.budget.memory((xml.place() - start).saturating_mul(20) + 500)?;
        Ok(node)
    }

    pub(super) fn fonts(&mut self, xml: &mut Xml<'a, Of>, element: Element<'a, Of>) -> Result<(), Error> {
        for font in self.node(xml, element)?.children {
            let name = font.get("name").filter(|_| font.is(Of::Style, "font-face"));
            if let Some(name) = name
                && let Some(family) = font.get_in(Of::Svg, "font-family").and_then(family_name)
            {
                let known = Font {
                    name: family.clone(),
                    family: font
                        .get_in(Of::Style, "font-family-generic")
                        .map(FontFamily::from_word)
                        .unwrap_or_default(),
                    is_fixed: match font.get_in(Of::Style, "font-pitch") {
                        Some("fixed") => Some(true),
                        Some("variable") => Some(false),
                        _ => None,
                    },
                    other: None,
                };
                // Both parts of a file have the same list.
                if known.says_more() && !self.sheet.fonts.contains_key(name) {
                    self.document.fonts.push(known);
                }
                self.sheet.fonts.insert(name.to_owned(), family);
            }
        }
        Ok(())
    }

    /// The styles in an element: common ones, or those of a part.
    pub(super) fn styles(&mut self, xml: &mut Xml<'a, Of>, is_common: bool) -> Result<(), Error> {
        while let Some(event) = xml.next() {
            let element = match event {
                Event::Start(element) => element,
                Event::End => break,
                Event::Text(_) => continue,
            };
            let node = self.node(xml, element)?;
            let name = node.get_in(Of::Style, "name").unwrap_or_default().to_owned();
            let set = if is_common { &mut self.sheet.common } else { &mut self.sheet.automatic };
            let family =
                node.get("family").and_then(|family| FAMILIES.iter().position(|known| *known == family));
            match (node.of, node.name) {
                (Of::Style, "style") => {
                    let Some(at) = family else { continue };
                    let family = [Family::Paragraph, Family::Text].into_iter().find(|f| *f as usize == at);
                    let says_nothing = match &node.children[..] {
                        [] => true,
                        [said] => {
                            // What the default style says as well.
                            let defaults = self.sheet.defaults[at].as_ref();
                            let defaults = defaults.and_then(|all| all.child("paragraph-properties"));
                            (said.of, said.name) == (Of::Style, "paragraph-properties")
                                && said.attributes.is_empty()
                                && said.children.len() == 1
                                && defaults.and_then(|all| all.child("tab-stops")) == said.children.first()
                        }
                        _ => false,
                    };
                    // One that says nothing but that it comes after itself is there for its name only: see the writer.
                    let is_nothing = at == Family::Paragraph as usize
                        && name == USUAL
                        && node.get("next-style-name") == Some(USUAL)
                        && says_nothing
                        && node.attributes.len() == 3;
                    let is_new = is_common && !is_nothing && !set.styles[at].contains_key(&name);
                    if let Some(family) = family.filter(|_| is_new) {
                        self.sheet.order.push((family, name.clone()));
                    }
                    set.styles[at].insert(name, Rc::new(node));
                }
                (Of::Style, "default-style") => {
                    if let Some(at) = family {
                        self.sheet.defaults[at] = Some(node);
                    }
                }
                (Of::Style, "page-layout") => {
                    set.layouts.insert(name, Rc::new(node));
                }
                (Of::Text, "list-style") => {
                    set.lists.insert(name, Rc::new(node));
                }
                (Of::Text, "outline-style") => self.sheet.outline = Some(Rc::new(node)),
                (Of::Text, "notes-configuration") => self.notes_configuration(&node),
                (Of::Text, "linenumbering-configuration") if node.get("number-lines") != Some("false") => {
                    self.lose(What::Section, How::Dropped);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Makes the document's styles, once all of the file's are known.
    pub(super) fn make_styles(&mut self) -> Result<(), Error> {
        if std::mem::replace(&mut self.sheet.is_ready, true) {
            return Ok(());
        }
        self.defaults()?;
        let order = std::mem::take(&mut self.sheet.order);
        self.budget
            .memory(order.len().saturating_mul(size_of::<Style>() + size_of::<(Look, Stand)>() + 100))?;
        for (i, (family, name)) in order.iter().enumerate() {
            if *family == Family::Paragraph {
                let level =
                    self.sheet.style(*family, name).and_then(|node| node.get("default-outline-level"));
                let level = level.and_then(units::whole).filter(|level| (1..=10).contains(level));
                if let Some(level) = level.or((name == USUAL).then_some(0)) {
                    self.sheet.usual[level as usize].get_or_insert_with(|| name.as_str().into());
                }
            }
            self.sheet.ids[usize::from(*family == Family::Text)].insert(name.clone(), StyleId(i as u32));
        }
        // First those that others are based on. One in a circle is based on none.
        let mut state = vec![0u8; order.len()];
        self.document.styles = vec![Style::default(); order.len()];
        self.sheet.looks = vec![Default::default(); order.len()];
        for start in 0..order.len() {
            let mut path = Vec::new();
            let mut next = Some(start);
            while let Some(at) = next.filter(|&at| state[at] == 0) {
                self.budget.work(1)?;
                state[at] = 1;
                path.push(at);
                next = self.base(&order[at]).map(|id| id.0 as usize);
            }
            for at in path.into_iter().rev() {
                let base = self.base(&order[at]).filter(|id| state[id.0 as usize] == 2);
                self.make_style(at, order[at].0, &order[at].1, base)?;
                state[at] = 2;
            }
        }
        self.style_items(&order)
    }

    fn base(&self, (family, name): &(Family, String)) -> Option<StyleId> {
        self.sheet.id(*family, self.sheet.style(*family, name)?.get("parent-style-name")?)
    }

    fn defaults(&mut self) -> Result<(), Error> {
        let (mut look, mut stand) = (Look::default(), Stand::default());
        // The standard has no word for this.
        self.document.default_tab = Some(USUAL_TAB);
        // The one for characters is an error that some programs make; the one for paragraphs has both.
        for family in [Family::Text, Family::Paragraph] {
            let Some(node) = &self.sheet.defaults[family as usize] else { continue };
            if let Some(said) = node.child("text-properties") {
                look.apply(said, &self.sheet.fonts);
            }
            if let Some(said) = node.child("paragraph-properties") {
                stand.apply(said, &look, self.has_loose_tabs);
                let tab = said.get("tab-stop-distance").and_then(units::length);
                self.document.default_tab = tab.or(self.document.default_tab);
            }
        }
        // Only a paragraph is somewhere, and its outline level is its own.
        stand.paras.page_break_before = None;
        stand.paras.hyphenation = look.hyphenation;
        self.budget.memory(stand.paras.tabs.as_ref().map_or(0, |tabs| tabs.len() * 32))?;
        self.document.default_chars = look.chars.clone();
        self.document.default_paras = stand.paras.clone();
        (self.default_look, self.default_stand) = (look, stand);
        Ok(())
    }

    fn make_style(
        &mut self,
        at: usize,
        family: Family,
        name: &str,
        base: Option<StyleId>,
    ) -> Result<(), Error> {
        let Some(node) = self.sheet.style(family, name).cloned() else { return Ok(()) };
        let is_text = family == Family::Text;
        let below = base.and_then(|id| self.sheet.looks.get(id.0 as usize)).cloned();
        let below = below.unwrap_or_else(|| match is_text {
            true => (Look::over(&self.default_look), Stand::default()),
            false => (self.default_look.clone(), self.default_stand.clone()),
        });
        let (mut look, mut stand) = below.clone();
        if let Some(said) = node.child("text-properties") {
            look.apply(said, &self.sheet.fonts);
        }
        if !is_text {
            if let Some(said) = node.child("paragraph-properties") {
                stand.apply(said, &look, self.has_loose_tabs);
            }
            stand.paras.hyphenation = look.hyphenation;
            if let Some(level) = node.get("default-outline-level") {
                stand.paras.outline_level = Some(units::whole(level).unwrap_or(0).min(10) as u8);
            }
        }
        let tabs = stand.paras.tabs.as_ref().map_or(0, Vec::len);
        self.budget.memory(tabs.saturating_mul(4 * 32))?;
        let next = node.get("next-style-name").and_then(|next| self.sheet.id(family, next));
        self.document.styles[at] = Style {
            name: node.get("display-name").unwrap_or(name).to_owned(),
            kind: if is_text { StyleKind::Character } else { StyleKind::Paragraph },
            based_on: base,
            next: next.filter(|_| !is_text),
            chars: look.chars.without(&below.0.chars),
            paras: stand.paras.without(&below.1.paras),
            item: None,
            own: Vec::new(),
        };
        self.sheet.looks[at] = (look, stand);
        Ok(())
    }

    /// Which list a new paragraph of a style is an item of.
    fn style_items(&mut self, order: &[(Family, String)]) -> Result<(), Error> {
        for (at, (family, name)) in
            order.iter().enumerate().filter(|(_, (family, _))| *family == Family::Paragraph)
        {
            let Some(node) = self.sheet.style(*family, name).cloned() else { continue };
            let level = node.get("list-level").and_then(units::whole);
            let heading = self.sheet.looks[at].1.paras.outline_level.map_or(0, u32::from);
            let list = match node.get("list-style-name") {
                Some("") => None,
                Some(list) => self.list(list)?,
                None if node.get("default-outline-level").is_some() && heading > 0 => {
                    self.outline_list(heading as usize)?
                }
                None => None,
            };
            let level = level.or(Some(heading).filter(|&heading| heading > 0)).unwrap_or(1).saturating_sub(1);
            let Some(list) = list else { continue };
            if (level as usize) < self.document.lists[list.0 as usize].levels.len() {
                self.document.styles[at].item = Some(Item { list, level: level as u8, start: None });
            }
        }
        Ok(())
    }

    /// What a paragraph comes to that names this style.
    pub(super) fn resolve(&mut self, name: &str) -> Result<Rc<Resolved>, Error> {
        if let Some(known) = self.sheet.resolved.get(name) {
            return Ok(known.clone());
        }
        let own = self.sheet.automatic.styles[Family::Paragraph as usize].get(name).cloned();
        let common = own.as_ref().map_or(Some(name), |own| own.get("parent-style-name"));
        let id = common.and_then(|name| self.sheet.id(Family::Paragraph, name));
        // LibreOffice puts an automatic style without another below it on the usual one, also for a heading.
        let usual = || self.sheet.id(Family::Paragraph, &self.sheet.usual_style(0));
        let id = id.or_else(|| own.as_ref().and_then(|_| usual()));
        let below = id.and_then(|id| self.sheet.looks.get(id.0 as usize)).cloned();
        let (mut look, mut stand) =
            below.unwrap_or_else(|| (self.default_look.clone(), self.default_stand.clone()));
        let (chars_below, paras_below) = (look.chars.clone(), stand.paras.clone());
        if let Some(own) = &own {
            if let Some(said) = own.child("text-properties") {
                look.apply(said, &self.sheet.fonts);
            }
            if let Some(said) = own.child("paragraph-properties") {
                stand.apply(said, &look, self.has_loose_tabs);
            }
            stand.paras.hyphenation = look.hyphenation;
        }
        let mut resolved = Resolved { id, look, stand, chars_below, paras_below, ..Resolved::default() };
        for style in self.sheet.chain(Family::Paragraph, name) {
            self.budget.work(1)?;
            let said = |name: &str| style.get(name).map(str::to_owned);
            resolved.master = resolved.master.or_else(|| said("master-page-name"));
            if resolved.list.is_none() {
                let has = |name: &str| {
                    let paras = style.child("paragraph-properties");
                    paras.is_some_and(|paras| {
                        paras
                            .get_in(Of::Fo, name)
                            .or(paras.get_in(Of::Fo, "margin").filter(|_| name != "text-indent"))
                            .is_some()
                    })
                };
                resolved.has_indents[0] |= has("margin-left");
                resolved.has_indents[1] |= has("text-indent");
                resolved.list = said("list-style-name");
            }
        }
        if resolved.list.is_none() {
            // Without a list of its own only what it says itself goes before the list that it stands in.
            let has = |name: &str| {
                let paras = own.as_ref().and_then(|own| own.child("paragraph-properties"));
                paras.is_some_and(|paras| paras.get_in(Of::Fo, name).is_some())
            };
            resolved.has_indents = [has("margin-left"), has("text-indent")];
        }
        resolved.master = resolved.master.filter(|name| !name.is_empty());
        let tabs = resolved.stand.paras.tabs.as_ref().map_or(0, Vec::len);
        self.budget.memory(size_of::<Resolved>() + name.len() + tabs.saturating_mul(3 * 32))?;
        let resolved = Rc::new(resolved);
        self.sheet.resolved.insert(name.to_owned(), resolved.clone());
        Ok(resolved)
    }

    /// Puts a style for characters over a look, from the one that it is based on up. Its place in the document, if it has one.
    pub(super) fn over(&mut self, look: &mut Look, name: &str) -> Result<Option<StyleId>, Error> {
        let chain: Vec<_> = self.sheet.chain(Family::Text, name).cloned().collect();
        self.budget.work(chain.len() * 20)?;
        for style in chain.iter().rev() {
            if let Some(said) = style.child("text-properties") {
                look.apply(said, &self.sheet.fonts);
            }
        }
        // One that belongs to the text only: the nearest that the document has.
        Ok(chain.iter().find_map(|style| {
            let name = style.get("name")?;
            let is_common = self.sheet.common.styles[Family::Text as usize].get(name);
            self.sheet
                .id(Family::Text, name)
                .filter(|_| is_common.is_some_and(|common| Rc::ptr_eq(common, style)))
        }))
    }

    /// What characters say in a common style, with those that it is based on.
    pub(super) fn chars_of(&self, id: Option<StyleId>) -> CharProps {
        id.and_then(|id| self.sheet.looks.get(id.0 as usize))
            .map(|look| look.0.chars.clone())
            .unwrap_or_default()
    }

    /// What a style comes to, for characters and for paragraphs.
    pub(super) fn usual_of(&self, id: Option<StyleId>) -> (CharProps, ParaProps) {
        let look = id.and_then(|id| self.sheet.looks.get(id.0 as usize));
        look.map(|(look, stand)| (look.chars.clone(), stand.paras.clone())).unwrap_or_default()
    }

    /// Tells what a paragraph and its letters have that the document has no place for.
    pub(super) fn tell_more(&mut self, resolved: &Resolved) {
        if resolved.stand.has_more() {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        if resolved.stand.has_loose_room() {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
    }
}
