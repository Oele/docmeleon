//! Styles: what each says, and what is left for the text to say itself.

use std::collections::HashMap;

use docmeleon_core::{Color, Error};
use docmeleon_text::*;

use super::state::State;
use super::story::{self, Open, Room};
use super::{Builder, numbers};

/// The styles of a document on its way.
#[derive(Default)]
pub(crate) struct Styles {
    /// Those that text has used, by what the file calls them; none for one that cannot be read.
    known: HashMap<(StyleKind, u16), Option<StyleId>>,
    /// The levels of headings, by their styles.
    headings: Vec<(StyleId, u8)>,
    /// How many styles there are with a name, each written small.
    names: HashMap<String, u32>,
}

/// A style as a file has it.
pub(crate) struct NewStyle {
    pub(crate) name: String,
    /// The level of a heading.
    pub(crate) heading: Option<u8>,
    /// What holds after its codes, if they come first in a document.
    pub(crate) state: State,
}

/// What is meant where nothing is said of characters. Of a font, a size and a language there is no such thing.
pub(super) fn plain_chars() -> CharProps {
    CharProps { hidden: Some(false), background: Some(Color::Auto), ..CharProps::default() }
}

/// The same of paragraphs.
fn plain_paras() -> ParaProps {
    ParaProps {
        right_to_left: Some(false),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        hyphenation: Some(false),
        ..ParaProps::default()
    }
}

impl Builder {
    /// The style with this number in the file, if it was used before.
    pub(crate) fn known_style(&self, kind: StyleKind, number: u16) -> Option<Option<StyleId>> {
        self.styles.known.get(&(kind, number)).copied()
    }

    /// Puts a style in the document that text uses for the first time.
    pub(crate) fn add_style(
        &mut self,
        kind: StyleKind,
        number: u16,
        new: Option<NewStyle>,
    ) -> Result<Option<StyleId>, Error> {
        self.budget.memory(size_of::<Style>() + 64)?;
        let id = match new {
            Some(NewStyle { name, heading, state }) => {
                self.budget.memory(2 * name.len())?;
                let id = StyleId(u32::try_from(self.document.styles.len()).unwrap_or(u32::MAX));
                self.styles.headings.extend(heading.map(|level| (id, level)));
                let chars = state.chars().without(&self.first.chars());
                let paras = match kind {
                    StyleKind::Paragraph => self.standing(&state).without(&self.standing(&self.first)),
                    StyleKind::Character => ParaProps::default(),
                };
                let name = self.styles.own_name(name);
                self.document.styles.push(Style { name, kind, chars, paras, ..Style::default() });
                Some(id)
            }
            None => None,
        };
        self.styles.known.insert((kind, number), id);
        Ok(id)
    }

    /// How an empty paragraph stands in the text where this holds.
    fn standing(&self, state: &State) -> ParaProps {
        let edges = self.main_edges();
        let margins = self.pages.edges(state.margins);
        let room = Room { edges, margins, columns: Vec::new(), may_move: false };
        let default = &self.document.default_paras;
        story::paragraph(Open::default(), state, &room, default, &mut |_, _| {}).props.over(default)
    }

    /// Takes from the text what its styles say already. Until here it says all of it itself, whatever its style.
    pub(crate) fn settle_styles(&mut self) -> Result<(), Error> {
        let Document { styles, sections, notes, default_chars, default_paras, .. } = &mut self.document;
        if styles.is_empty() {
            return Ok(());
        }
        let budget = &mut self.budget;
        let (no_chars, no_paras) = (plain_chars(), plain_paras());
        let of = |styles: &[Style], id: Option<StyleId>| {
            id.and_then(|id| styles.get(id.0 as usize))
                .map_or_else(CharProps::default, |style| style.chars.clone())
        };
        // What text says nothing of cannot be in its style if there is no way to say so.
        let mut open = vec![CharProps::default(); styles.len()];
        // And of which list all paragraphs of a style are items.
        let mut items: Vec<Option<Option<(ListId, u8)>>> = vec![None; styles.len()];
        budget.memory(styles.len() * size_of::<(CharProps, Option<Option<(ListId, u8)>>)>())?;
        numbers::paragraphs(sections, notes, budget, &mut |_, p, budget| {
            if let Some(StyleId(at)) = p.style {
                let item = p.label.as_ref().and_then(|label| label.item).map(|item| (item.list, item.level));
                let known = items[at as usize].get_or_insert(item);
                if *known != item {
                    *known = None;
                }
            }
            each_chars(p, budget, &mut |props, style, paragraph| {
                let said = props.over(default_chars).over(&no_chars);
                for id in [style, paragraph].into_iter().flatten() {
                    let at = id.0 as usize;
                    let missing = CharProps::default().where_said(&said, &styles[at].chars);
                    if !missing.is_empty() {
                        open[at] = open[at].over(&missing);
                    }
                }
            })
        })?;
        for (style, (open, item)) in styles.iter_mut().zip(open.iter().zip(items)) {
            style.chars = CharProps::default().where_said(open, &style.chars);
            style.item = item.flatten().map(|(list, level)| Item { list, level, start: None });
        }
        numbers::paragraphs(sections, notes, budget, &mut |_, p, budget| {
            each_chars(p, budget, &mut |props, style, paragraph| {
                if style.is_some() || paragraph.is_some() {
                    let base = of(styles, style).over(&of(styles, paragraph)).over(default_chars);
                    *props = props.over(default_chars).beyond(&base, &no_chars);
                }
            })?;
            if let Some(style) = p.style.and_then(|id| styles.get(id.0 as usize)) {
                let base = style.paras.over(default_paras);
                p.props = p.props.over(default_paras).beyond(&base, &no_paras);
            }
            Ok(())
        })?;
        for &(id, level) in &self.styles.headings {
            styles[id.0 as usize].paras.outline_level = Some(level);
        }
        Ok(())
    }
}

impl Styles {
    /// This name, or the same with a number if another style has it already.
    fn own_name(&mut self, name: String) -> String {
        let mut number = self.names.get(&name.to_lowercase()).copied().unwrap_or(0) + 1;
        let mut own = name.clone();
        while number > 1 && self.names.contains_key(&own.to_lowercase()) {
            own = format!("{name} ({number})");
            number += 1;
        }
        self.names.insert(name.to_lowercase(), number);
        self.names.entry(own.to_lowercase()).or_insert(1);
        own
    }
}

/// What is done with how characters look: what they say of it, their style and that of the paragraph.
type Each<'e> = &'e mut dyn FnMut(&mut CharProps, Option<StyleId>, Option<StyleId>);

/// Goes through all of a paragraph that says how characters look.
fn each_chars(p: &mut Paragraph, budget: &mut docmeleon_core::Budget, each: Each<'_>) -> Result<(), Error> {
    fn inlines(
        all: &mut [Inline],
        paragraph: Option<StyleId>,
        budget: &mut docmeleon_core::Budget,
        each: Each<'_>,
    ) -> Result<(), Error> {
        budget.work(all.len())?;
        for inline in all {
            each(&mut inline.props, inline.style, paragraph);
            if let InlineKind::Field(field) = &mut inline.kind {
                inlines(&mut field.result, paragraph, budget, each)?;
            }
        }
        Ok(())
    }
    each(&mut p.mark, None, p.style);
    if let Some(label) = &mut p.label {
        inlines(&mut label.inlines, p.style, budget, each)?;
    }
    inlines(&mut p.inlines, p.style, budget, each)
}
