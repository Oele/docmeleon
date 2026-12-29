//! The paragraph that is being read: what is in it, and where on the line that is.

use std::collections::VecDeque;

use docmeleon_core::{Budget, Color, Error, Length};
use docmeleon_text::{CharProps, InlineKind, Position, Strike, TabKind, Underline};

use crate::fonts::FontId;
use crate::formats::Stop;

/// How letters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) font: FontId,
    pub(crate) is_bold: bool,
    pub(crate) underline: Underline,
    pub(crate) strike: Strike,
    pub(crate) position: Position,
    pub(crate) color: Option<Color>,
    pub(crate) is_hidden: bool,
}

impl Look {
    /// What it comes to.
    pub(crate) fn props(self) -> CharProps {
        let on = |is_on: bool| is_on.then_some(true);
        CharProps {
            font: Some(self.font.name().into()),
            size: Some(self.font.size()),
            bold: on(self.is_bold || self.font.is_bold()),
            italic: on(self.font.is_italic()),
            underline: (self.underline != Underline::None).then_some(self.underline),
            strike: (self.strike != Strike::None).then_some(self.strike),
            position: (self.position != Position::Normal).then_some(self.position),
            color: self.color,
            hidden: on(self.is_hidden),
            ..CharProps::default()
        }
    }
}

/// Something in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) look: Look,
    pub(crate) kind: InlineKind,
}

/// A paragraph that is not at its end yet. Places are counted from the left margin on, in 1440ths of an inch.
#[derive(Clone, Debug, Default)]
pub(crate) struct Open {
    pub(crate) pieces: Vec<Piece>,
    /// Something was read of it.
    pub(crate) is_begun: bool,
    /// There is more in it than spaces and tabs.
    has_letters: bool,
    /// Where its first piece stands.
    pub(crate) start: i64,
    /// Where the next one comes.
    at: i64,
    /// The lines that are at their end, for each of which there is the end of a line among the pieces.
    lines: Vec<Line>,
    line: Line,
    /// What text does where it is now.
    kind: TabKind,
    /// How wide a letter was at the first tab.
    pub(crate) column: Option<i64>,
    /// The places that tabs went to.
    pub(crate) stops: Vec<Stop>,
    /// A place of its own was among them, so that others can be in the way.
    pub(crate) has_own_stop: bool,
    /// Letters over which the next ones are printed.
    under: VecDeque<(char, Look)>,
}

/// A line of a paragraph.
#[derive(Clone, Copy, Debug, Default)]
struct Line {
    /// Where the left margin would be if all lines were one.
    from: i64,
    /// Where its last letter ends.
    end: i64,
    /// The spaces since then.
    spaces: usize,
    /// There is more than one word on it.
    has_words: bool,
    /// It has more spaces between words than there are in a sentence.
    is_spaced: bool,
    /// Something is in it of which it is not known how wide it was.
    is_unsure: bool,
    /// How wide the first word of the next line is.
    next_word: i64,
    /// The next line goes on after a word.
    needs_space: bool,
}

/// What became of letters that were printed over others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Printed {
    Well,
    /// Both are there, one after the other.
    Both,
}

impl Open {
    pub(crate) fn new(start: i64) -> Open {
        Open { start, at: start, ..Open::default() }
    }

    /// There is nothing yet but the number of a note.
    pub(crate) fn has_only_number(&self) -> bool {
        matches!(self.pieces.as_slice(), [Piece { kind: InlineKind::NoteNumber, .. }])
    }

    /// Where the next letter comes on its line.
    pub(crate) fn at(&self) -> i64 {
        self.at - self.line.from
    }

    /// A line ended here, and the next one begins with a word that is so wide, so far from the margin. Whether that was the choice of
    /// a program is known when all lines are.
    pub(crate) fn next_line(
        &mut self,
        next_word: i64,
        look: Look,
        indent: i64,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        let needs_space = self.needs_space();
        budget.memory(size_of::<Line>())?;
        self.lines.push(Line { next_word, needs_space, ..self.line });
        self.put(InlineKind::LineBreak, look, budget)?;
        let from = self.at - indent;
        self.line = Line { from, end: from, ..Line::default() };
        Ok(())
    }

    /// Makes one line of lines that a program ended because the next word had no room. It has room if the line was so wide with it,
    /// or that much less wide than another line.
    pub(crate) fn join_lines(&mut self, wide: i64, less: i64, budget: &mut Budget) -> Result<(), Error> {
        self.settle(budget)?;
        if self.lines.is_empty() {
            return Ok(());
        }
        let length = |line: &Line| line.end - line.from;
        let has_room = |line: &Line, wide: i64| !line.is_unsure && length(line) + line.next_word < wide;
        // One line alone says nothing of how wide the others could be.
        let widest = self.lines.iter().map(length).max().filter(|_| self.lines.len() > 1);
        let wide = widest.map_or(wide, |widest| wide.min(widest - less));
        let mut lines = std::mem::take(&mut self.lines).into_iter();
        let mut is_joined = false;
        for piece in std::mem::take(&mut self.pieces) {
            let line = if piece.kind == InlineKind::LineBreak { lines.next() } else { None };
            if let Some(line) = line {
                // There are programs that part a line which is too long at any letter, and leave the rest as a line.
                let is_rest = is_joined && !line.has_words;
                is_joined = is_rest || !line.is_spaced && !has_room(&line, wide);
                if is_joined {
                    if line.needs_space {
                        self.push(' ', piece.look, budget)?;
                    }
                    continue;
                }
            }
            match piece.kind {
                InlineKind::Text(text) => match self.pieces.last_mut() {
                    Some(Piece { look, kind: InlineKind::Text(before) }) if *look == piece.look => {
                        before.push_str(&text);
                    }
                    _ => self.pieces.push(Piece { look: piece.look, kind: InlineKind::Text(text) }),
                },
                kind => self.pieces.push(Piece { look: piece.look, kind }),
            }
        }
        Ok(())
    }

    /// Whether the text goes on after a word, so that a line end stands for a space.
    pub(crate) fn needs_space(&self) -> bool {
        match self.pieces.last().map(|piece| &piece.kind) {
            Some(InlineKind::Text(text)) => {
                // A word can be parted after a hyphen of its own.
                let is_parted = |rest: &str| rest.ends_with(char::is_alphanumeric);
                !text.ends_with([' ', '\u{ad}']) && !text.strip_suffix('-').is_some_and(is_parted)
            }
            Some(InlineKind::Tab | InlineKind::LineBreak) | None => false,
            Some(_) => true,
        }
    }

    /// The room that something takes on the line.
    fn go(&mut self, room: i64) {
        self.at = self.at.saturating_add(match self.kind {
            // It ends there, wherever it begins.
            TabKind::Right | TabKind::Decimal => 0,
            TabKind::Center => room / 2,
            _ => room,
        });
    }

    fn push(&mut self, letter: char, look: Look, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(letter.len_utf8())?;
        match self.pieces.last_mut() {
            Some(Piece { look: last, kind: InlineKind::Text(text) }) if *last == look => text.push(letter),
            _ => {
                budget.memory(size_of::<Piece>())?;
                self.pieces.push(Piece { look, kind: InlineKind::Text(letter.into()) });
            }
        }
        Ok(())
    }

    fn pop(&mut self) -> Option<(char, Look)> {
        let Piece { look, kind: InlineKind::Text(text) } = self.pieces.last_mut()? else { return None };
        let found = (text.pop()?, *look);
        if text.is_empty() {
            self.pieces.pop();
        }
        Some(found)
    }

    /// A letter, which takes so much room.
    pub(crate) fn letter(
        &mut self,
        letter: char,
        look: Look,
        room: i64,
        budget: &mut Budget,
    ) -> Result<Printed, Error> {
        self.is_begun = true;
        self.has_letters |= letter != ' ';
        self.go(room);
        if letter == ' ' {
            self.line.spaces += 1;
        } else {
            let is_after = self.line.end > self.line.from;
            self.line.has_words |= is_after && self.line.spaces > 0;
            self.line.is_spaced |= is_after && self.line.spaces > 3;
            self.line.is_unsure |= look.font.is_typographic();
            (self.line.end, self.line.spaces) = (self.at, 0);
        }
        let Some((below, own)) = self.under.pop_front() else {
            self.push(letter, look, budget)?;
            return Ok(Printed::Well);
        };
        let (shown, look) = match (below, letter) {
            (_, ' ') => (below, own),
            (' ', _) => (letter, look),
            (_, '_') => (below, underlined(own)),
            ('_', _) => (letter, underlined(look)),
            _ if below == letter => (letter, Look { is_bold: true, ..own }),
            (_, '-' | '/') => (below, Look { strike: Strike::Single, ..own }),
            _ => {
                self.push(below, own, budget)?;
                self.push(letter, look, budget)?;
                return Ok(Printed::Both);
            }
        };
        self.push(shown, look, budget)?;
        Ok(Printed::Well)
    }

    /// Letters that nothing more is printed over go back to where they were.
    pub(crate) fn settle(&mut self, budget: &mut Budget) -> Result<(), Error> {
        while let Some((letter, look)) = self.under.pop_front() {
            self.push(letter, look, budget)?;
        }
        Ok(())
    }

    /// Something else than a letter.
    pub(crate) fn put(&mut self, kind: InlineKind, look: Look, budget: &mut Budget) -> Result<(), Error> {
        self.settle(budget)?;
        budget.memory(size_of::<Piece>())?;
        self.is_begun = true;
        self.has_letters |= !matches!(kind, InlineKind::Tab);
        self.line.spaces = 0;
        self.line.is_unsure |= matches!(kind, InlineKind::Field(_) | InlineKind::Note(_));
        self.pieces.push(Piece { look, kind });
        Ok(())
    }

    /// Back by so much. What comes next is printed over what is there, unless that is only the room before the first letter.
    pub(crate) fn back(&mut self, room: i64, budget: &mut Budget) -> Result<(), Error> {
        self.is_begun = true;
        self.at -= room;
        if !self.has_letters {
            self.begin_here();
        } else if let Some(last) = self.pop() {
            budget.memory(size_of::<(char, Look)>())?;
            self.under.push_front(last);
        }
        Ok(())
    }

    /// The room before the first letter becomes the place where the paragraph starts.
    fn begin_here(&mut self) {
        self.pieces.clear();
        self.under.clear();
        self.start = self.at;
    }

    /// To a place where text does something. `false` if the text is beyond it already.
    pub(crate) fn go_to(&mut self, stop: Stop, look: Look, budget: &mut Budget) -> Result<bool, Error> {
        if self.at() >= stop.place && self.has_letters {
            return Ok(false);
        }
        if !self.has_letters {
            // The tabs before it stand for the same room.
            self.pieces.clear();
        }
        self.has_own_stop = true;
        self.stops.retain(|other| other.place != stop.place);
        self.tab(stop, look, budget)?;
        Ok(true)
    }

    /// A tab to this place.
    pub(crate) fn tab(&mut self, stop: Stop, look: Look, budget: &mut Budget) -> Result<(), Error> {
        self.put(InlineKind::Tab, look, budget)?;
        budget.memory(size_of::<Stop>())?;
        self.stops.push(stop);
        self.at = self.line.from + stop.place;
        self.line.end = self.at;
        self.kind = stop.tab_kind();
        Ok(())
    }

    /// A tab to a place where the lines after this one start too. No tab is needed if no letter is before it.
    pub(crate) fn indent(&mut self, stop: Stop, look: Look, budget: &mut Budget) -> Result<(), Error> {
        if self.has_letters {
            return self.tab(Stop { kind: 0, ..stop }, look, budget);
        }
        self.is_begun = true;
        self.at = stop.place;
        self.begin_here();
        Ok(())
    }

    /// The word before this gets a line below it.
    pub(crate) fn underline_word(&mut self, budget: &mut Budget) -> Result<(), Error> {
        self.settle(budget)?;
        let mut word = Vec::new();
        while let Some((letter, look)) = self.pop() {
            if letter == ' ' {
                self.push(letter, look, budget)?;
                break;
            }
            budget.memory(size_of::<(char, Look)>())?;
            word.push((letter, look));
        }
        for (letter, look) in word.into_iter().rev() {
            self.push(letter, underlined(look), budget)?;
        }
        Ok(())
    }

    /// The largest letters in it.
    pub(crate) fn largest(&self) -> Length {
        self.pieces.iter().map(|piece| piece.look.font.size()).max().unwrap_or_default()
    }
}

/// The same look with a line below, if it has none yet.
fn underlined(look: Look) -> Look {
    let underline = if look.underline == Underline::None { Underline::Single } else { look.underline };
    Look { underline, ..look }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn typed(open: &mut Open, text: &str, budget: &mut Budget) -> Printed {
        let look = Look::default();
        text.chars().fold(Printed::Well, |before, letter| {
            let now = open.letter(letter, look, 144, budget).expect("room");
            if now == Printed::Both { now } else { before }
        })
    }

    fn shown(open: &Open) -> String {
        let of = |piece: &Piece| match &piece.kind {
            InlineKind::Text(text) => match (piece.look.underline, piece.look.is_bold, piece.look.strike) {
                (Underline::Single, ..) => format!("_{text}_"),
                (_, true, _) => format!("*{text}*"),
                (.., Strike::Single) => format!("-{text}-"),
                _ => text.clone(),
            },
            _ => "»".into(),
        };
        open.pieces.iter().map(of).collect()
    }

    #[test]
    fn letters_over_others() {
        let mut budget = Budget::new(&Limits::default());
        let mut line = |before: &str, back: usize, after: &str| {
            let mut open = Open::new(0);
            typed(&mut open, before, &mut budget);
            for _ in 0..back {
                open.back(144, &mut budget).expect("room");
            }
            let printed = typed(&mut open, after, &mut budget);
            open.settle(&mut budget).expect("room");
            (shown(&open), printed)
        };
        assert_eq!(line("abc", 1, "_ d"), ("ab_c_ d".into(), Printed::Well));
        assert_eq!(line("___", 3, "ab"), ("_ab__".into(), Printed::Well));
        assert_eq!(line("abc", 2, "bc"), ("a*bc*".into(), Printed::Well));
        assert_eq!(line("abc", 2, "/"), ("a-b-c".into(), Printed::Well));
        assert_eq!(line("o", 1, "\""), ("o\"".into(), Printed::Both));
        assert_eq!(line("a b", 2, "x"), ("axb".into(), Printed::Well));
    }

    #[test]
    fn room_before_the_first_letter() {
        let mut budget = Budget::new(&Limits::default());
        let budget = &mut budget;
        let stop = |place: i64, kind: u8| Stop { kind, place };
        let mut open = Open::new(0);
        open.indent(stop(720, 0), Look::default(), budget).expect("room");
        for _ in 0..3 {
            open.back(144, budget).expect("room");
        }
        assert_eq!((open.start, open.at(), shown(&open).as_str()), (288, 288, ""));
        typed(&mut open, "1.", budget);
        open.indent(stop(720, 3), Look::default(), budget).expect("room");
        typed(&mut open, "x", budget);
        assert_eq!((open.start, open.at(), shown(&open).as_str()), (288, 864, "1.»x"));
        // To a place of its own: the tabs before it are not needed.
        let mut open = Open::new(0);
        open.tab(stop(720, 0), Look::default(), budget).expect("room");
        assert!(open.go_to(stop(720, 3), Look::default(), budget).expect("room"));
        typed(&mut open, "xxxx", budget);
        assert_eq!(
            (open.at(), shown(&open).as_str(), open.stops.as_slice()),
            (1008, "»xxxx", &[stop(720, 3)][..])
        );
        assert!(!open.go_to(stop(720, 3), Look::default(), budget).expect("room"));
    }
}
