//! The formulas of Word 2007 and later, which become text on one line.

use docmeleon_core::{Error, How, What};
use docmeleon_text::{Formula, InlineKind};

use super::properties::{Chars, Fonts};
use super::{Dest, End, Reader};

impl Reader {
    /// A formula begins. Those of one paragraph of formulas have a line each.
    pub(super) fn start_formula(&mut self, in_paragraph: bool) -> Result<(), Error> {
        self.lose(What::Object, How::Approximated);
        self.has_formula &= in_paragraph;
        self.math_chars = None;
        self.math.clear();
        self.start_part(Formula::default())
    }

    fn start_part(&mut self, part: Formula) -> Result<(), Error> {
        if self.state.end == End::Math {
            // A group is one thing, and ends once.
            self.lose(What::Damage, How::Approximated);
            return Ok(());
        }
        self.budget.memory(size_of::<Formula>())?;
        self.math.push(part);
        (self.state.dest, self.state.end) = (Dest::Math, End::Math);
        Ok(())
    }

    fn skip(&mut self, what: What) {
        self.lose(what, How::Dropped);
        self.state.dest = Dest::Skip;
    }

    /// A word in a formula that says what its group is, or something of the formula. Whether it was one.
    pub(super) fn math_word(&mut self, name: &str, is_first: bool) -> Result<bool, Error> {
        let is_in_matrix = self.math.last().is_some_and(|part| part.name() == "m");
        match name {
            // A row there, and else some text.
            "mr" if is_in_matrix => return self.math_word("mmr", is_first),
            "mr" => {}
            "tab" | "line" => self.put_math(" ")?,
            // How characters look, or how it is laid out.
            "mctrlPr" | "margPr" | "mmcs" => self.state.dest = Dest::Skip,
            // What a line of text cannot have in it.
            "pict" | "shppict" => self.skip(What::Picture),
            "object" | "shp" | "shpgrp" | "do" => self.skip(What::Object),
            "footnote" => self.skip(What::Note),
            "header" | "headerl" | "headerr" | "headerf" | "footer" | "footerl" | "footerr" | "footerf" => {
                self.skip(What::Section);
            }
            _ if name.starts_with('m') && name.ends_with("Pr") => {}
            _ => {
                if let Some(part) = name.strip_prefix('m').and_then(Formula::named) {
                    self.start_part(part)?;
                } else if !name.starts_with('m') {
                    return Ok(false);
                } else if is_first {
                    // What it says is a text of its own, such as `{\mlit on}`.
                    self.state.dest = Dest::Skip;
                }
            }
        }
        Ok(true)
    }

    /// Text in a formula. That of the first run says how the whole looks, but it is hidden only if all runs are.
    pub(super) fn put_math(&mut self, text: &str) -> Result<(), Error> {
        self.budget.memory(text.len())?;
        let Some(part) = self.math.last_mut() else { return Ok(()) };
        if part.is_said() {
            part.text.push_str(text);
            return Ok(());
        }
        let chars = &self.state.chars;
        if chars.is_deleted {
            part.has_deleted = true;
            self.lose(What::Revision, How::Dropped);
            return Ok(());
        }
        part.text.push_str(text);
        let is_shown = |chars: &Chars| chars.props.hidden != Some(true);
        if !text.trim().is_empty()
            && self.math_chars.as_ref().is_none_or(|first| !is_shown(first) && is_shown(chars))
        {
            self.math_chars = Some(chars.clone());
        }
        Ok(())
    }

    /// A part or an object ends, or the formula.
    pub(super) fn end_math(&mut self) -> Result<(), Error> {
        let Some(part) = self.math.pop() else { return Ok(()) };
        // The same text once more for each group that it is in.
        let size = part.size();
        self.budget.memory(size)?;
        self.budget.work(size)?;
        match self.math.last_mut() {
            Some(around) => around.take(part),
            None if part.text.is_empty() => {}
            None => {
                self.state.dest = Dest::Text;
                if std::mem::replace(&mut self.has_formula, true) {
                    self.put_inline(InlineKind::LineBreak)?;
                }
                self.state.fonts = Fonts::default();
                self.state.chars = self.math_chars.take().unwrap_or_default();
                self.put_text(&part.text)?;
            }
        }
        Ok(())
    }
}
