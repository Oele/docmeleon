//! What stands before the paragraphs of a list: signs, words and numbers.
//!
//! It is a text of one paragraph with a look of its own. Numbers in it say what they count with and which level they are of. For an
//! outline it has what stands before paragraphs of all levels after each other, and each piece says at which levels it does not show.

use docmeleon_core::Error;
use docmeleon_text::{CharProps, LabelEnd, LabelPart, Level, List, ListId, NumberKind};

use crate::letters::{Set, decode};
use crate::objects::{Id, tag};
use crate::paragraphs::{self, Run, kind, number_kind};
use crate::read::Reader;

/// How many levels an outline has.
const LEVELS: u32 = 9;

/// A piece of what stands before a paragraph.
struct Piece {
    what: What,
    chars: CharProps,
    not_at: u32,
}

enum What {
    Text(String),
    /// What it counts with, and the level that it is the number of.
    Number(NumberKind, u32),
    /// A number that is not shown.
    Nothing,
}

/// A list of the document, and whether its levels are those of an outline.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Known {
    pub(crate) list: ListId,
    pub(crate) is_outline: bool,
}

impl<'a> Reader<'a> {
    /// The list that something is that stands before paragraphs, if there is anything in it.
    pub(crate) fn list(&mut self, id: Id) -> Result<Option<Known>, Error> {
        if let Some(known) = self.lists.get(&id) {
            return Ok(*known);
        }
        let pieces = self.pieces(id)?;
        let is_outline = pieces.iter().any(|piece| piece.not_at != 0);
        let levels = if is_outline { LEVELS } else { 1 };
        let known = if pieces.is_empty() {
            None
        } else {
            self.budget
                .memory(levels as usize * (size_of::<Level>() + pieces.len() * size_of::<LabelPart>()))?;
            let levels = (1..=levels).map(|at| level(&pieces, at, is_outline)).collect();
            self.document.lists.push(List { levels, own: Vec::new() });
            Some(Known { list: ListId(self.document.lists.len() as u32 - 1), is_outline })
        };
        self.budget.memory(64)?;
        self.lists.insert(id, known);
        Ok(known)
    }

    fn pieces(&mut self, id: Id) -> Result<Vec<Piece>, Error> {
        let story = self.objects.get(Some(id), tag::BULLET).and_then(|mut numbers| {
            numbers.node()?;
            numbers.u16()?;
            numbers.id()?
        });
        let first = self.story(story).and_then(|story| story.first);
        let Some(raw) = first.and_then(|first| paragraphs::raw(self.objects, first)) else {
            return Ok(Vec::new());
        };
        self.budget.memory(raw.runs.len() * size_of::<Run<'_>>())?;
        let mut pieces = Vec::new();
        for run in &raw.runs {
            let mut chars = self.fonts.look(run.said.look, None);
            chars.hidden = None;
            let what = match run.kind {
                kind::TEXT | kind::SIGN | kind::WIDE_TEXT => {
                    self.budget.memory(3 * run.data.len())?;
                    What::Text(decode(Set::of(chars.font.as_deref(), run.said.set), run.data))
                }
                kind::HARD_SPACE | kind::TAB => What::Text(" ".into()),
                kind::NUMBER => {
                    let mut numbers = self.objects.reading(run.data);
                    let (Some(kind), Some(level)) = (numbers.u32(), numbers.u32()) else { continue };
                    if kind == 0 { What::Nothing } else { What::Number(number_kind(kind), level) }
                }
                _ => continue,
            };
            pieces.push(Piece { what, chars, not_at: run.said.not_at });
        }
        if pieces.iter().all(|piece| matches!(piece.what, What::Nothing)) {
            pieces.clear();
        }
        Ok(pieces)
    }
}

/// What stands before paragraphs of a level, counted from 1.
fn level(pieces: &[Piece], at: u32, is_outline: bool) -> Level {
    let mut level = Level { kind: NumberKind::None, after: LabelEnd::Tab, ..Level::default() };
    let mut numbers = 0;
    let mut kinds_differ = false;
    for piece in pieces.iter().filter(|piece| piece.not_at >> at & 1 == 0) {
        if level.label.is_empty() {
            level.chars = piece.chars.clone();
        }
        match &piece.what {
            What::Text(text) => {
                let text: String = text.chars().filter(|letter| !letter.is_control()).collect();
                match level.label.last_mut() {
                    Some(LabelPart::Text(last)) => last.push_str(&text),
                    _ if text.is_empty() => {}
                    _ => level.label.push(LabelPart::Text(text)),
                }
            }
            What::Nothing => {}
            What::Number(kind, of) => {
                numbers += 1;
                let of = if is_outline { (*of).clamp(1, at) } else { 1 };
                if of == at {
                    level.kind = *kind;
                } else {
                    kinds_differ |= *kind != NumberKind::Decimal;
                }
                level.label.push(LabelPart::Number(of as u8 - 1));
            }
        }
    }
    level.has_plain_numbers = numbers > 1 && !kinds_differ && level.kind == NumberKind::Decimal;
    level
}
