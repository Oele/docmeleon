//! The styles of a file.

use docmeleon_core::{Budget, Error};
use docmeleon_text::{CharProps, ParaProps, Style, StyleId, StyleKind};

use crate::file::{Blocks, UNICODE, short};
use crate::looks::{Looks, State, paras};
use crate::text::level;
use crate::tokens::{Token, Tokens, set, short_name};

/// How much of a style is before its name: a byte that says that it is there, and bytes of which we know few.
const HEAD: usize = 25;
/// Where in it is whether it is one for paragraphs.
const IS_PARAGRAPH: usize = 4;
/// Where in it are the levels that its paragraphs are headings of: a bit for each.
const LEVELS: usize = 13;
const OLD_HEAD: usize = 41;

/// The styles by their numbers, which are counted from 1, and all that each says.
#[derive(Default)]
pub(crate) struct Styles {
    styles: Vec<Style>,
    ids: Vec<Option<StyleId>>,
    full: Vec<(CharProps, ParaProps)>,
}

impl Styles {
    pub(crate) fn of(blocks: &Blocks<'_>, looks: &mut Looks, budget: &mut Budget) -> Result<Styles, Error> {
        let mut styles = Styles::default();
        let Some(block) = blocks.get(b"RTAG") else { return Ok(styles) };
        let count = blocks.order.word(block.data, 0);
        let mut at = 2;
        for number in 1..=count {
            // Some numbers have no style.
            if block.data.get(at) == Some(&0) {
                styles.ids.push(None);
                at += 1;
                continue;
            }
            let read = if blocks.version >= UNICODE { style } else { old_style };
            let Some(read) = read(blocks, block.data, &mut at) else { break };
            budget.memory(size_of::<Style>() + 2 * size_of::<CharProps>() + 2 * read.name.len())?;
            styles.add(number, read, looks, budget)?;
        }
        Ok(styles)
    }

    fn add(
        &mut self,
        number: u16,
        read: Read<'_>,
        looks: &mut Looks,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        let name = if read.name.trim().is_empty() { format!("Style {number}") } else { read.name };
        let mut state = State::default();
        let mut has_letters = false;
        for token in read.looks {
            if state.take(token) && matches!(token, Token::Set(code, _) if code != set::STYLE) {
                has_letters = true;
            }
        }
        // Styles for paragraphs mostly say nothing of letters.
        let has_letters = has_letters || !read.is_paragraph;
        let chars = if has_letters && read.is_known {
            let mut letters: CharProps = (*looks.letters(&state.letters, budget)?).clone();
            letters.language = None;
            letters
        } else {
            CharProps::default()
        };
        let paras = if read.is_paragraph && read.is_known {
            ParaProps {
                outline_level: Some(read.level).filter(|&level| level > 0),
                ..paras(&state.shape, false, budget)?
            }
        } else {
            ParaProps::default()
        };
        self.ids.push(Some(StyleId(self.styles.len() as u32)));
        self.full.push((chars, paras));
        let kind = if read.is_paragraph { StyleKind::Paragraph } else { StyleKind::Character };
        self.styles.push(Style { name, kind, ..Style::default() });
        Ok(())
    }

    /// The style with a number, if it is of the kind that is asked for.
    pub(crate) fn id(&self, number: u32, kind: StyleKind) -> Option<StyleId> {
        let id = self.ids.get((number as usize).checked_sub(1)?).copied().flatten()?;
        (self.styles[id.0 as usize].kind == kind).then_some(id)
    }

    /// All that a style says of letters.
    pub(crate) fn letters(&self, id: Option<StyleId>) -> CharProps {
        id.and_then(|id| self.full.get(id.0 as usize)).map(|(chars, _)| chars.clone()).unwrap_or_default()
    }

    /// All that it says of paragraphs.
    pub(crate) fn paras(&self, id: Option<StyleId>) -> ParaProps {
        id.and_then(|id| self.full.get(id.0 as usize)).map(|(_, paras)| paras.clone()).unwrap_or_default()
    }

    /// The styles of the document: what they say beyond what is usual in it.
    pub(crate) fn finish(self, chars: &CharProps, paras: &ParaProps) -> Vec<Style> {
        let own = self.styles.into_iter().zip(self.full).map(|(style, (own_chars, own_paras))| Style {
            chars: own_chars.without(chars),
            paras: own_paras.without(paras),
            ..style
        });
        own.collect()
    }
}

/// A style as the file has it.
struct Read<'a> {
    name: String,
    is_paragraph: bool,
    level: u8,
    looks: Tokens<'a>,
    /// We know what it says, and not only its name.
    is_known: bool,
}

fn style<'a>(blocks: &Blocks<'_>, data: &'a [u8], at: &mut usize) -> Option<Read<'a>> {
    let head = data.get(*at..*at + HEAD)?;
    let is_paragraph = head[IS_PARAGRAPH] != 0;
    let level = level(blocks.order.long(head, LEVELS));
    *at += HEAD;
    let name = short_name(data, at, false)?;
    // How its paragraphs are numbered. What they show is in the text.
    short(data, at)?;
    let looks = Tokens::new(short(data, at)?, false);
    Some(Read { name, is_paragraph, level, looks, is_known: true })
}

fn old_style<'a>(blocks: &Blocks<'_>, data: &'a [u8], at: &mut usize) -> Option<Read<'a>> {
    data.get(*at..*at + OLD_HEAD)?;
    *at += OLD_HEAD;
    let name = short_name(data, at, true)?;
    // Three more parts: the last one has two bytes for its length.
    short(data, at)?;
    short(data, at)?;
    let len = usize::from(blocks.order.word(data, *at));
    *at = (*at + 2).checked_add(len).filter(|end| *end <= data.len())?;
    Some(Read { name, is_paragraph: true, level: 0, looks: Tokens::new(&[], true), is_known: false })
}
