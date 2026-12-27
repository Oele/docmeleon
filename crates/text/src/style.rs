//! Styles, and what they come to at a place.

use docmeleon_core::{Budget, Error};

use crate::{CharProps, Document, Item, Own, ParaProps, TabStop};

/// The number of a style: its place in [`Document::styles`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StyleId(pub u32);

/// What a style is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StyleKind {
    /// Whole paragraphs.
    #[default]
    Paragraph,
    /// Characters.
    Character,
}

/// A style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// Its name.
    pub name: String,
    /// What it is for.
    pub kind: StyleKind,
    /// The style that says what this one does not.
    pub based_on: Option<StyleId>,
    /// The style of a paragraph that is typed after one of this style; its own if not said.
    pub next: Option<StyleId>,
    /// What it says of characters.
    pub chars: CharProps,
    /// What it says of paragraphs; nothing in a style for characters.
    pub paras: ParaProps,
    /// The level of a list that a new paragraph of this style is an item of. Each one that is there says so itself.
    pub item: Option<Item>,
    /// What belongs to one format.
    pub own: Vec<Own>,
}

impl Document {
    /// The style with this number, if there is one.
    pub fn style(&self, id: StyleId) -> Option<&Style> {
        self.styles.get(id.0 as usize)
    }

    /// The style and those it is based on, nearest first. A circle ends where it closes.
    fn chain(&self, id: Option<StyleId>) -> impl Iterator<Item = &Style> {
        let first = id.and_then(|id| self.style(id));
        // A chain without a circle is no longer than there are styles.
        std::iter::successors(first, |style| style.based_on.and_then(|id| self.style(id)))
            .take(self.styles.len())
    }

    /// What characters look like in this style, without the document's defaults.
    pub fn chars_of_style(&self, id: Option<StyleId>) -> CharProps {
        self.chain(id).fold(CharProps::default(), |props, style| props.over(&style.chars))
    }

    /// How paragraphs stand in this style, without the document's defaults.
    pub fn paras_of_style(&self, id: Option<StyleId>) -> ParaProps {
        self.chain(id).fold(ParaProps::default(), |props, style| props.over(&style.paras))
    }

    /// What characters look like that say `own`, have the character style `style` and are in a paragraph of the style
    /// `paragraph`. What is still not said, nothing in the document says.
    pub fn chars_at(&self, own: &CharProps, style: Option<StyleId>, paragraph: Option<StyleId>) -> CharProps {
        own.over(&self.chars_of_style(style)).over(&self.chars_of_style(paragraph)).over(&self.default_chars)
    }

    /// How a paragraph stands that says `own` and has this style.
    pub fn paras_at(&self, own: &ParaProps, style: Option<StyleId>) -> ParaProps {
        own.over(&self.paras_of_style(style)).over(&self.default_paras)
    }

    /// What every style comes to with those it is based on, without the document's defaults. For many places this is
    /// much less work than asking for each of them. A circle ends at one of its styles.
    pub fn styles_in_full(&self, budget: &mut Budget) -> Result<Vec<(CharProps, ParaProps)>, Error> {
        budget.memory(self.styles.len().saturating_mul(size_of::<(CharProps, ParaProps)>() + 16))?;
        let mut full: Vec<Option<(CharProps, ParaProps)>> = vec![None; self.styles.len()];
        let mut is_seen = vec![false; self.styles.len()];
        for start in 0..self.styles.len() {
            // Down to a style that is done or is based on none, and back.
            let mut path = Vec::new();
            let mut next = Some(start);
            while let Some(at) = next.filter(|&at| at < is_seen.len() && !is_seen[at]) {
                is_seen[at] = true;
                path.push(at);
                next = self.styles[at].based_on.map(|id| id.0 as usize);
            }
            for at in path.into_iter().rev() {
                let Style { chars, paras, based_on, .. } = &self.styles[at];
                let base = based_on.and_then(|id| full.get(id.0 as usize)?.as_ref());
                let own = match base {
                    Some(base) => (chars.over(&base.0), paras.over(&base.1)),
                    None => (chars.clone(), paras.clone()),
                };
                let tabs = own.1.tabs.as_ref().map_or(0, Vec::len);
                budget.memory(tabs.saturating_mul(size_of::<TabStop>()))?;
                full[at] = Some(own);
            }
        }
        Ok(full.into_iter().map(Option::unwrap_or_default).collect())
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Length;

    use super::*;

    fn style(based_on: Option<u32>, chars: CharProps) -> Style {
        Style { based_on: based_on.map(StyleId), chars, ..Style::default() }
    }

    #[test]
    fn nearest_first() {
        let size = |n| CharProps { size: Some(Length::points(n)), ..CharProps::default() };
        let bold = |on| CharProps { bold: Some(on), ..CharProps::default() };
        let document = Document {
            default_chars: size(9),
            styles: vec![style(None, size(12)), style(Some(0), bold(true)), style(None, bold(false))],
            ..Document::default()
        };
        let at = |own: &CharProps, chars: Option<u32>, para: Option<u32>| {
            let props = document.chars_at(own, chars.map(StyleId), para.map(StyleId));
            (props.size.map(|s| s.in_units(docmeleon_core::Unit::POINT)), props.bold)
        };
        let none = CharProps::default();
        assert_eq!(at(&none, None, None), (Some(9), None));
        assert_eq!(at(&none, None, Some(1)), (Some(12), Some(true)));
        assert_eq!(at(&none, Some(2), Some(1)), (Some(12), Some(false)));
        assert_eq!(at(&bold(true), Some(2), Some(1)), (Some(12), Some(true)));
        assert_eq!(at(&none, Some(7), Some(9)), (Some(9), None));
    }

    #[test]
    fn in_full_is_the_same() {
        let of = |size| CharProps { size: Some(Length::points(size)), ..CharProps::default() };
        let bold = CharProps { bold: Some(true), ..CharProps::default() };
        let styles =
            [style(Some(2), bold.clone()), style(None, of(9)), style(Some(1), of(10)), style(Some(9), bold)];
        let mut document = Document { styles: styles.into(), ..Document::default() };
        let mut budget = Budget::new(&docmeleon_core::Limits::default());
        for (i, (chars, paras)) in document.styles_in_full(&mut budget).unwrap().into_iter().enumerate() {
            let id = Some(StyleId(i as u32));
            assert_eq!((chars, paras), (document.chars_of_style(id), document.paras_of_style(id)));
        }
        document.styles[1].based_on = Some(StyleId(0));
        assert_eq!(document.styles_in_full(&mut budget).unwrap().len(), 4);
    }

    #[test]
    fn a_circle_ends() {
        let document = Document {
            styles: vec![style(Some(1), CharProps::default()), style(Some(0), CharProps::default())],
            ..Document::default()
        };
        assert!(document.chars_of_style(Some(StyleId(0))).is_empty());
    }
}
