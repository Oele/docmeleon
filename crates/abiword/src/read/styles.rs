//! Styles.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::xml::Element;
use docmeleon_text::{CharProps, ParaProps, Style, StyleId, StyleKind};

use super::Reader;
use crate::names::{Names, Of};
use crate::props::ListWords;

/// The style of paragraphs that name none.
const USUAL: &str = "Normal";

/// Styles that the program has by itself, as they are in the files that do say them.
const OWN: [(&str, &str); 5] = [
    (
        "Heading 1",
        "font-family:Arial; font-size:17pt; font-weight:bold; margin-top:22pt; margin-bottom:3pt; keep-with-next:1",
    ),
    (
        "Heading 2",
        "font-family:Arial; font-size:14pt; font-weight:bold; margin-top:22pt; margin-bottom:3pt; keep-with-next:1",
    ),
    (
        "Heading 3",
        "font-family:Arial; font-size:12pt; font-weight:bold; margin-top:22pt; margin-bottom:3pt; keep-with-next:1",
    ),
    ("Plain Text", "font-family:Courier New"),
    ("Block Text", "margin-left:1in; margin-right:1in; margin-bottom:6pt"),
];

/// The styles of a file.
#[derive(Default)]
pub(super) struct Styles {
    by_name: HashMap<String, StyleId>,
    /// That of a paragraph that names none.
    usual: Option<StyleId>,
    /// What the styles of paragraphs say of the list that these are in.
    lists: HashMap<StyleId, ListWords>,
    /// What the characters of a style are like, if one of paragraphs is used for characters.
    full: HashMap<StyleId, Rc<CharProps>>,
    pub(super) usual_language: Option<Arc<str>>,
    pub(super) is_right_to_left: bool,
}

impl Styles {
    pub(super) fn usual(&self) -> Option<StyleId> {
        self.usual
    }

    pub(super) fn named(&self, name: &str) -> Option<StyleId> {
        self.by_name.get(name).copied()
    }

    pub(super) fn list(&self, style: Option<StyleId>) -> Option<&ListWords> {
        self.lists.get(&style?)
    }
}

impl Reader<'_> {
    /// Makes the styles that the file has.
    pub(super) fn make_styles(&mut self, found: &[Element<Of>]) -> Result<(), Error> {
        for element in found {
            let name = element.attr("name").unwrap_or_default();
            if name.is_empty() || self.styles.by_name.contains_key(name) {
                self.lose(What::Style, How::Dropped);
                continue;
            }
            let id = StyleId(self.document.styles.len() as u32);
            self.budget.memory(3 * name.len() + 2 * size_of::<Style>() + size_of::<ListWords>() + 100)?;
            self.styles.by_name.insert(name.to_owned(), id);
            // The oldest versions had styles of paragraphs only, and did not always say so.
            let kind =
                if element.attr("type") == Some("C") { StyleKind::Character } else { StyleKind::Paragraph };
            if name == USUAL && kind == StyleKind::Paragraph {
                self.styles.usual = Some(id);
            }
            self.document.styles.push(Style { name: name.to_owned(), kind, ..Style::default() });
        }
        for element in found {
            let by_name = &self.styles.by_name;
            let named = |attribute: &str| element.attr(attribute).and_then(|name| by_name.get(name)).copied();
            let Some(id) = named("name") else { continue };
            let (based_on, next) = (named("basedon"), named("followedby"));
            let said = self.said(element.attr("props").unwrap_or_default())?;
            let kind_of = |id: StyleId| self.document.styles[id.0 as usize].kind;
            let kind = kind_of(id);
            let based_on = based_on.filter(|&base| base != id && kind_of(base) == kind);
            let next =
                next.filter(|&next| next != id && kind_of(next) == kind && kind == StyleKind::Paragraph);
            let style = &mut self.document.styles[id.0 as usize];
            if style.based_on.is_some() || !style.chars.is_empty() || !style.paras.is_empty() {
                // One of the same name was before it.
                continue;
            }
            (style.based_on, style.next, style.chars) = (based_on, next, said.chars.clone());
            if kind == StyleKind::Paragraph {
                self.budget.memory(tabs_of(&said.paras))?;
                style.paras = said.paras.clone();
                if said.list != ListWords::default() {
                    self.styles.lists.insert(id, said.list.clone());
                }
                if Some(id) == self.styles.usual() {
                    self.document.default_tab = said.usual_tab.or(self.document.default_tab);
                }
            }
        }
        self.open_circles()?;
        // What the files have that say it.
        self.document.default_tab.get_or_insert(Length::points(36));
        self.document.default_chars = CharProps {
            // What the program has for a text that says nothing, as all files say of their style for it.
            font: Some("Times New Roman".into()),
            size: Some(Length::points(12)),
            language: self.styles.usual_language.clone(),
            ..CharProps::default()
        };
        if self.styles.is_right_to_left {
            self.document.default_paras.right_to_left = Some(true);
        }
        Ok(())
    }

    /// Styles that are based on each other in a circle are not.
    fn open_circles(&mut self) -> Result<(), Error> {
        let styles = &mut self.document.styles;
        self.budget.memory(8 * styles.len())?;
        // From which style each was reached first.
        let mut seen = vec![usize::MAX; styles.len()];
        for start in 0..styles.len() {
            let mut at = start;
            while seen[at] == usize::MAX {
                seen[at] = start;
                let Some(base) = styles[at].based_on.map(|id| id.0 as usize) else { break };
                if seen[base] == start {
                    styles[at].based_on = None;
                    break;
                }
                at = base;
            }
        }
        Ok(())
    }

    /// A style by its name. One that the file uses and does not have is made, as the program has it.
    fn style(&mut self, name: &str) -> Result<Option<StyleId>, Error> {
        if let Some(&id) = self.styles.by_name.get(name) {
            return Ok(Some(id));
        }
        if matches!(name, "" | "None" | USUAL) {
            return Ok(None);
        }
        let look = OWN.iter().find(|(known, _)| *known == name).map_or("", |(_, look)| look);
        let said = self.said(look)?;
        self.budget.memory(3 * name.len() + 2 * size_of::<Style>() + 100)?;
        let id = StyleId(self.document.styles.len() as u32);
        self.document.styles.push(Style {
            name: name.to_owned(),
            based_on: self.styles.usual(),
            chars: said.chars.clone(),
            paras: said.paras.clone(),
            ..Style::default()
        });
        self.styles.by_name.insert(name.to_owned(), id);
        Ok(Some(id))
    }

    /// The style of a paragraph.
    pub(super) fn style_of_paragraph(&mut self, name: Option<&str>) -> Result<Option<StyleId>, Error> {
        let style = self.style(name.unwrap_or_default())?;
        let is_right = |id: &StyleId| self.document.styles[id.0 as usize].kind == StyleKind::Paragraph;
        Ok(style.filter(is_right).or(self.styles.usual()))
    }

    /// The style of characters with a name, or what they are like if it is one of paragraphs.
    pub(super) fn style_of_characters(&mut self, name: &str) -> Result<OfCharacters, Error> {
        let Some(id) = self.style(name)? else { return Ok(OfCharacters::None) };
        if self.document.styles[id.0 as usize].kind == StyleKind::Character {
            return Ok(OfCharacters::Style(id));
        }
        if let Some(full) = self.styles.full.get(&id) {
            return Ok(OfCharacters::Like(id, full.clone()));
        }
        self.budget.work(self.document.styles.len())?;
        self.budget.memory(2 * size_of::<CharProps>())?;
        let full = Rc::new(self.document.chars_of_style(Some(id)));
        self.styles.full.insert(id, full.clone());
        Ok(OfCharacters::Like(id, full))
    }
}

/// What a name of a style means for characters.
pub(super) enum OfCharacters {
    None,
    Style(StyleId),
    /// As those of paragraphs of that style.
    Like(StyleId, Rc<CharProps>),
}

/// The memory of the tab stops in it.
pub(super) fn tabs_of(paras: &ParaProps) -> usize {
    paras.tabs.as_ref().map_or(0, |tabs| size_of_val(&tabs[..]))
}
