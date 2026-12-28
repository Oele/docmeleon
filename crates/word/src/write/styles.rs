//! How paragraphs and text stand that have the styles of a document, and what they have to say beside them.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Error};
use docmeleon_text::{CharProps, Document, Inline, Item, ParaProps, StyleId, TabStop};

use super::paras::to_say;
use crate::toggle;

/// No list, for what is said without one.
pub const NO_LEVEL: &ParaProps = &ParaProps {
    alignment: None,
    left: None,
    right: None,
    first_line: None,
    above: None,
    below: None,
    none_between_same: None,
    line_spacing: None,
    tabs: None,
    keep_together: None,
    keep_with_next: None,
    page_break_before: None,
    widow_control: None,
    outline_level: None,
    right_to_left: None,
    borders: None,
    background: None,
    hyphenation: None,
};

/// What Word does with a paragraph unless it is told not to: it keeps single lines of it together with others.
pub fn usual_paras() -> ParaProps {
    ParaProps { widow_control: Some(true), ..ParaProps::default() }
}

/// The styles in an order in which each comes after the one that it is based on, with that one. A circle ends where it closes: there
/// it is none.
pub fn in_order(document: &Document) -> Vec<(usize, Option<usize>)> {
    let count = document.styles.len();
    let mut order = Vec::with_capacity(count);
    let mut is_seen = vec![false; count];
    for start in 0..count {
        // Down to a style that is done or is based on none, and back.
        let mut path = Vec::new();
        let mut next = Some(start);
        while let Some(at) = next.filter(|&at| !is_seen[at]) {
            is_seen[at] = true;
            path.push(at);
            let base = document.styles[at].based_on.filter(|&id| document.style(id).is_some());
            next = base.map(|id| id.0 as usize);
        }
        let mut base = next.filter(|at| !path.contains(at));
        while let Some(at) = path.pop() {
            order.push((at, base));
            base = Some(at);
        }
    }
    order
}

/// How paragraphs and text stand that have the styles of a document, in the document and in the file.
#[derive(Debug, Default)]
pub struct Standing {
    /// What each style comes to in the document with those it is based on, without what is said of all text.
    full: Vec<(CharProps, ParaProps)>,
    /// How paragraphs stand in the document that have no style.
    pub none: ParaProps,
    /// How they stand in the file.
    pub there_none: ParaProps,
    /// How paragraphs stand before a style says anything that is based on none: in the document, and in the file.
    pub root: (ParaProps, ParaProps),
    /// How paragraphs of each stand in the file, and the same if no list said anything of them.
    there: Vec<ParaProps>,
    bare: Vec<ParaProps>,
    /// The list and level that paragraphs of each are items of, and whether the level says so too.
    items: Vec<Option<(Item, bool)>>,
    /// What text has to say in a paragraph style and a character style, where Word makes something else of the two.
    unsaid: HashMap<(Option<StyleId>, Option<StyleId>), Rc<CharProps>>,
    /// Words are parted somewhere.
    pub is_hyphenated: bool,
}

impl Standing {
    /// Before anything is known of how they stand in the file.
    pub fn new(document: &Document, budget: &mut Budget) -> Result<Standing, Error> {
        let full = document.styles_in_full(budget)?;
        let count = document.styles.len();
        budget.memory(count.saturating_mul(4 * size_of::<ParaProps>()))?;
        Ok(Standing {
            full,
            none: document.default_paras.over(&usual_paras()),
            there: vec![ParaProps::default(); count],
            bare: vec![ParaProps::default(); count],
            items: vec![None; count],
            ..Standing::default()
        })
    }

    /// Takes note of whether words are parted in what is said of a paragraph or a style.
    pub fn hyphenates(&mut self, says: &ParaProps) {
        self.is_hyphenated |= says.hyphenation == Some(true);
    }

    /// What the paragraph style at this place says in the file, with the tab stops that are there without a word. It comes after its
    /// `base`, and says `own` in the document. `item` is what its paragraphs are items of, and whether that level belongs to it; `level`
    /// is what the level says.
    pub fn style(
        &mut self,
        at: usize,
        base: Option<usize>,
        own: &ParaProps,
        item: Option<(Item, bool)>,
        level: Option<&ParaProps>,
    ) -> (ParaProps, Vec<TabStop>) {
        let level = level.unwrap_or(NO_LEVEL);
        let below = base.map(|base| self.full[base].1.over(&self.none));
        let there = base.map_or(&self.root.1, |base| &self.there[base]);
        let bare = base.map_or(&self.root.1, |base| &self.bare[base]);
        let (says, then) = to_say(own, below.as_ref().unwrap_or(&self.root.0), there, level);
        let bare = says.over(bare);
        let tabs = tabs_of(level, there);
        self.hyphenates(&says);
        (self.there[at], self.bare[at]) = (then, bare);
        self.items[at] = item.or(base.and_then(|base| self.items[base]));
        (says, tabs)
    }

    /// How paragraphs of the style at this place stand in the file.
    pub fn there(&self, at: usize) -> &ParaProps {
        &self.there[at]
    }

    /// What paragraphs of a style are items of, and whether the level of the list belongs to that style.
    pub fn item(&self, style: Option<StyleId>) -> Option<(Item, bool)> {
        *style.and_then(|id| self.items.get(id.0 as usize))?
    }

    /// What characters come to in the document, but for what is said of all text.
    pub fn chars_at(&self, own: &CharProps, style: Option<StyleId>, paragraph: Option<StyleId>) -> CharProps {
        let of = |id: Option<StyleId>| Some(&self.full.get(id?.0 as usize)?.0);
        [of(style), of(paragraph)].into_iter().flatten().fold(own.clone(), |props, below| props.over(below))
    }

    /// Whether two labels look the same in a paragraph of this style, but for what they show. `all` is what is said of all text.
    pub fn look_the_same(&self, labels: [&[Inline]; 2], paragraph: Option<StyleId>, all: &CharProps) -> bool {
        let [mut one, mut other] = labels.map(|inlines| -> Vec<CharProps> {
            inlines.iter().map(|i| self.chars_at(&i.props, i.style, paragraph).over(all)).collect()
        });
        one.dedup();
        other.dedup();
        one == other
    }

    /// How a paragraph stands in the document that says `own`.
    pub fn paras_at(&self, own: &ParaProps, style: Option<StyleId>) -> ParaProps {
        let below = style.and_then(|id| self.full.get(id.0 as usize)).map(|full| own.over(&full.1));
        below.as_ref().unwrap_or(own).over(&self.none)
    }

    /// What a paragraph says that says `own` in the document, with the tab stops that are there without a word. `level` is what the
    /// level says that it names itself; `is_out` if it says that it is in no list, though its style is.
    pub fn paragraph(
        &mut self,
        own: &ParaProps,
        style: Option<StyleId>,
        level: Option<&ParaProps>,
        is_out: bool,
    ) -> (ParaProps, Vec<TabStop>) {
        let at = style.map(|id| id.0 as usize);
        let below = at.map(|at| self.full[at].1.over(&self.none));
        let there = at.map_or(&self.there_none, |at| &self.there[at]);
        let level = level.unwrap_or(NO_LEVEL);
        let without;
        let there = match at.filter(|_| is_out) {
            Some(at) => {
                // Its lines start where they would if the style were in no list.
                let ParaProps { left, right, first_line, .. } = self.bare[at];
                let [left, right, first_line] =
                    [left, right, first_line].map(|n| Some(n.unwrap_or_default()));
                without = ParaProps { left, right, first_line, ..there.clone() };
                &without
            }
            None => there,
        };
        let (says, _) = to_say(own, below.as_ref().unwrap_or(&self.none), there, level);
        let tabs = if says.tabs.is_some() { tabs_of(level, there) } else { Vec::new() };
        self.hyphenates(&says);
        (says, tabs)
    }

    /// What text has to say beside what it says in the document, to look the same in Word: a property that both its styles have is off
    /// there. What is said of all text is said by the styles that are based on none (`by_styles`), or apart from them (`apart`).
    pub fn unsaid(
        &mut self,
        style: Option<StyleId>,
        paragraph: Option<StyleId>,
        by_styles: &CharProps,
        apart: &CharProps,
        budget: &mut Budget,
    ) -> Result<Rc<CharProps>, Error> {
        if let Some(known) = self.unsaid.get(&(paragraph, style)) {
            return Ok(known.clone());
        }
        budget.memory(2 * size_of::<CharProps>())?;
        let nothing = CharProps::default();
        let of = |id: Option<StyleId>| id.and_then(|id| self.full.get(id.0 as usize)).map(|full| &full.0);
        let above = of(style).unwrap_or(&nothing);
        let under = of(paragraph).unwrap_or(&nothing).over(by_styles);
        let have = above.over(&under);
        let mut there = have.clone();
        toggle(&mut there, above, &under, apart);
        let unsaid = Rc::new(have.without(&there));
        self.unsaid.insert((paragraph, style), unsaid.clone());
        Ok(unsaid)
    }
}

/// The tab stops of a level of a list and of what lies below it.
fn tabs_of(level: &ParaProps, there: &ParaProps) -> Vec<TabStop> {
    level.tabs.iter().chain(&there.tabs).flatten().copied().collect()
}

#[cfg(test)]
mod tests {
    use docmeleon_text::Style;

    use super::*;

    #[test]
    fn what_a_style_is_based_on_comes_first() {
        let on = |base: Option<u32>| Style { based_on: base.map(StyleId), ..Style::default() };
        let of = |bases: &[Option<u32>]| {
            in_order(&Document {
                styles: bases.iter().map(|base| on(*base)).collect(),
                ..Document::default()
            })
        };
        assert_eq!(of(&[Some(2), None, Some(1)]), [(1, None), (2, Some(1)), (0, Some(2))]);
        assert_eq!(of(&[Some(9), Some(1)]), [(0, None), (1, None)]);
        assert_eq!(of(&[Some(1), Some(0), Some(0)]), [(1, None), (0, Some(1)), (2, Some(0))]);
    }
}
