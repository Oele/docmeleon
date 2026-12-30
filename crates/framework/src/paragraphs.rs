//! From letters and codes to paragraphs.

use docmeleon_core::{Budget, Error, How, Losses, Place, What};
use docmeleon_text::{Break, CharProps, Inline, InlineKind, Position, Strike, Underline};

use crate::letters::{
    self, BOLD, FILLER, FORM_FEED, ITALIC, LINE, Ruler, STRIKE, SUB, SUPER, Sign, TAB, UNDERLINE, character,
};

/// A paragraph, with the ruler that it begins with.
#[derive(Debug, Default)]
pub(crate) struct Lines {
    pub(crate) ruler: Option<Ruler>,
    pub(crate) inlines: Vec<Inline>,
}

impl Lines {
    /// Whether there is a tab in it.
    pub(crate) fn has_tabs(&self) -> bool {
        self.inlines.iter().any(|inline| inline.kind == InlineKind::Tab)
    }
}

/// Makes the inlines of one paragraph after another.
struct Maker<'a> {
    budget: &'a mut Budget,
    inlines: Vec<Inline>,
    look: u8,
    /// The look of the last inline, if it is text.
    last: Option<u8>,
    /// Whether nothing is on the line yet.
    is_new_line: bool,
    /// The look of a space that was the end of a line. It is there only if more follows.
    space: Option<u8>,
}

pub(crate) fn props(look: u8) -> CharProps {
    let has = |bit: u8| look & bit != 0;
    CharProps {
        bold: has(BOLD).then_some(true),
        italic: has(ITALIC).then_some(true),
        underline: has(UNDERLINE).then_some(Underline::Single),
        strike: has(STRIKE).then_some(Strike::Single),
        position: match (has(SUPER), has(SUB)) {
            (true, _) => Some(Position::Super),
            (false, true) => Some(Position::Sub),
            _ => None,
        },
        ..CharProps::default()
    }
}

impl Maker<'_> {
    fn put(&mut self, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        self.last = matches!(kind, InlineKind::Text(_)).then_some(self.look);
        self.inlines.push(Inline { props: props(self.look), ..Inline::new(kind) });
        Ok(())
    }

    fn character(&mut self, character: char) -> Result<(), Error> {
        self.budget.memory(character.len_utf8())?;
        match self.inlines.last_mut() {
            Some(Inline { kind: InlineKind::Text(text), .. }) if self.last == Some(self.look) => {
                text.push(character);
                Ok(())
            }
            _ => self.put(InlineKind::Text(character.into())),
        }
    }

    /// The space between a line and what follows it.
    fn end_space(&mut self) -> Result<(), Error> {
        if let Some(look) = self.space.take() {
            let now = std::mem::replace(&mut self.look, look);
            self.character(' ')?;
            self.look = now;
        }
        Ok(())
    }

    fn letter(&mut self, letter: u8) -> Result<(), Error> {
        match letter {
            FILLER => return Ok(()),
            LINE if self.is_new_line => {
                self.space = None;
                return self.put(InlineKind::LineBreak);
            }
            LINE => {
                (self.space, self.is_new_line) = (Some(self.look), true);
                return Ok(());
            }
            FORM_FEED => {
                (self.space, self.is_new_line) = (None, true);
                return self.put(InlineKind::Break(Break::Page));
            }
            _ => {}
        }
        self.end_space()?;
        self.is_new_line = false;
        match letter {
            TAB => self.put(InlineKind::Tab),
            _ => self.character(character(letter)),
        }
    }

    /// Ends a paragraph.
    fn end(&mut self) -> Result<Vec<Inline>, Error> {
        self.budget.memory(size_of::<Lines>())?;
        (self.look, self.last, self.is_new_line, self.space) = (0, None, true, None);
        Ok(std::mem::take(&mut self.inlines))
    }
}

/// The paragraphs of a text, of which the first one has the ruler that is given. `place` is where it is in the file.
pub(crate) fn paragraphs(
    text: &[u8],
    ruler: Option<Ruler>,
    is_early: bool,
    place: usize,
    budget: &mut Budget,
    losses: &mut Losses,
) -> Result<Vec<Lines>, Error> {
    budget.work(text.len())?;
    let mut maker =
        Maker { budget, inlines: Vec::new(), look: 0, last: None, is_new_line: true, space: None };
    let mut paragraphs = Vec::new();
    let mut now = ruler;
    let mut rest = text;
    while !rest.is_empty() {
        let (sign, len) = letters::sign(rest, is_early);
        let mut lose =
            |what, how| losses.add(what, how, Place::Byte((place + text.len() - rest.len()) as u64));
        match sign {
            Sign::Letter(letter) => maker.letter(letter)?,
            Sign::Paragraph(ruler) => {
                paragraphs.push(Lines { ruler: now, inlines: maker.end()? });
                now = Some(ruler);
            }
            Sign::Look(look) => {
                let known = BOLD | ITALIC | UNDERLINE | SUPER | SUB | STRIKE;
                if look & !known != 0 {
                    lose(What::CharacterFormat, How::Dropped);
                }
                maker.look = look & known;
            }
            Sign::NewPage => maker.letter(FORM_FEED)?,
            Sign::Nothing => {}
            Sign::Hidden => lose(What::Field, How::Dropped),
            Sign::OtherLook => lose(What::CharacterFormat, How::Dropped),
            Sign::Unknown => lose(What::Unknown, How::Dropped),
        }
        rest = &rest[len..];
    }
    paragraphs.push(Lines { ruler: now, inlines: maker.end()? });
    Ok(paragraphs)
}
