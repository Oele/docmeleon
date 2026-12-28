//! What is in a paragraph.

use docmeleon_packing::mac_font::{self, Code};
use docmeleon_text::{
    CharProps, Field, FieldKind, NoteId, NoteKind, PictureKind, PlacedPicture, StyleId, StyleKind,
};

use super::*;
use crate::items::Placed;
use crate::style::{NOTE_NUMBER, NOTE_REFERENCE};

/// Part of a paragraph.
pub(super) enum Piece {
    /// Bytes of Mac OS Roman, or codes that the font shows.
    Letters(Vec<u8>, Look),
    Tab(Look),
    /// A mark or a field.
    Item(Item, Look),
    Picture {
        placed: Placed,
        look: Look,
    },
    /// What comes after it is on a new line.
    Line,
    /// What comes after it is on a new page or in a new column.
    Break(Break),
}

impl Piece {
    pub(super) fn look(&self) -> Option<Look> {
        match self {
            Piece::Letters(_, look)
            | Piece::Tab(look)
            | Piece::Item(_, look)
            | Piece::Picture { look, .. } => Some(*look),
            Piece::Line | Piece::Break(_) => None,
        }
    }

    pub(super) fn size(&self) -> Option<u16> {
        self.look().map(|look| look.size)
    }
}

/// Adds letters to the pieces, to the last one if it looks the same.
fn add(out: &mut Vec<Piece>, letters: Vec<u8>, look: Look) {
    match out.last_mut() {
        Some(Piece::Letters(text, last)) if *last == look => text.extend(letters),
        _ if letters.is_empty() => {}
        _ => out.push(Piece::Letters(letters, look)),
    }
}

impl<'a> Writer<'a> {
    /// The pieces of what is in a paragraph with a style, which has this number.
    pub(super) fn inlines(
        &mut self,
        inlines: &'a [Inline],
        paragraph: Option<StyleId>,
        number: u8,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        self.enter()?;
        for inline in inlines {
            self.budget.work(1)?;
            self.budget.memory(size_of::<Piece>())?;
            if inline.own.iter().any(|own| own.format != crate::NAME) {
                self.lose(What::Own, How::Dropped);
            }
            let look = self.look(&inline.props, inline.style, paragraph, number, true);
            let is_main = self.out.kind == Kind::Main;
            match &inline.kind {
                InlineKind::Text(text) => {
                    self.budget.memory(text.len())?;
                    self.budget.work(text.len())?;
                    self.text(text, look, out)?;
                }
                InlineKind::Tab => out.push(Piece::Tab(look)),
                InlineKind::LineBreak => out.push(Piece::Line),
                InlineKind::Break(kind) if is_main && !self.out.in_cell => out.push(Piece::Break(*kind)),
                InlineKind::Break(_) => self.lose(What::Section, How::Dropped),
                InlineKind::Note(id) => self.note(*id, look, out)?,
                InlineKind::NoteNumber if self.out.kind == Kind::Note => {
                    let look = Look { note_style: NOTE_NUMBER, ..look };
                    out.push(Piece::Item(Item::Field(3), look));
                }
                // Of a note that stands in the text.
                InlineKind::NoteNumber => add(out, b"*".to_vec(), look),
                InlineKind::Picture(placed) => self.picture(placed, look, out)?,
                InlineKind::Field(field) => self.field(field, look, paragraph, number, out)?,
                InlineKind::Bookmark(_) => {}
                _ => self.lose(What::Unknown, How::Dropped),
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn text(&mut self, text: &str, look: Look, out: &mut Vec<Piece>) -> Result<(), Error> {
        let font = self.font_number(look.font);
        if !mac_font::has_signs(font) {
            return self.letters(text, font, look, out);
        }
        // Every code of this font is a sign, so letters are in another one.
        let is_sign = |c: char| matches!(c, '\u{f021}'..='\u{f0ff}');
        for part in text.split_inclusive(is_sign) {
            let letters = part.trim_end_matches(is_sign);
            if letters.trim_matches(' ').is_empty() {
                self.letters(part, font, look, out)?;
                continue;
            }
            self.lose(What::Font, How::Replaced);
            let plain = Look { font: self.font(None), ..look };
            self.letters(letters, mac_font::GENEVA, plain, out)?;
            self.letters(&part[letters.len()..], font, look, out)?;
        }
        Ok(())
    }

    fn letters(&mut self, text: &str, font: u16, look: Look, out: &mut Vec<Piece>) -> Result<(), Error> {
        let mut bytes = Vec::with_capacity(text.len());
        for c in text.chars() {
            let item = match mac_font::code(c, font) {
                _ if c == '\u{ad}' => Item::SoftHyphen,
                Code::Byte(byte) => {
                    bytes.push(byte);
                    continue;
                }
                Code::Nothing if c.is_control() => {
                    self.lose(What::Character, How::Dropped);
                    continue;
                }
                Code::Nearly(EURO) => {
                    self.lose(What::Character, How::Approximated);
                    Item::Other { shown: EURO, character: c }
                }
                // It is known what it is, so WriteThen can show it. A letter that is nearly the same would hide that it is gone where
                // the text was changed since.
                _ => {
                    self.lose(What::Character, How::Replaced);
                    Item::Other { shown: b'?', character: c }
                }
            };
            self.budget.memory(size_of::<Piece>())?;
            add(out, std::mem::take(&mut bytes), look);
            out.push(Piece::Item(item, look));
        }
        add(out, bytes, look);
        Ok(())
    }

    fn note(&mut self, id: NoteId, look: Look, out: &mut Vec<Piece>) -> Result<(), Error> {
        let at = id.0 as usize;
        // A note is written where it is named first.
        let (Some(note), Some(false)) = (self.document.notes.get(at), self.written_notes.get(at)) else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.written_notes[at] = true;
        if self.out.kind != Kind::Main {
            // Only the main text has notes.
            self.lose(What::Note, How::Approximated);
            add(out, b"*".to_vec(), look);
            self.after.push(&note.blocks);
            return Ok(());
        }
        if note.kind == NoteKind::Endnote {
            self.lose(What::Note, How::Approximated);
        }
        out.push(Piece::Item(Item::Note, Look { note_style: NOTE_REFERENCE, ..look }));
        let main = std::mem::replace(&mut self.out, Out::note());
        let after = std::mem::take(&mut self.after);
        // The mark can be in a cell.
        let frame = std::mem::replace(&mut self.frame, self.column);
        self.blocks(&note.blocks)?;
        self.end_table()?;
        if self.out.texts.is_empty() {
            self.empty()?;
        }
        (self.after, self.frame) = (after, frame);
        let text = std::mem::replace(&mut self.out, main).joined();
        self.budget.memory(size_of::<Text>())?;
        self.notes.push(text);
        Ok(())
    }

    fn field(
        &mut self,
        field: &'a Field,
        look: Look,
        paragraph: Option<StyleId>,
        number: u8,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        let what = match field.kind {
            FieldKind::PageNumber => 0,
            FieldKind::Date => 1,
            FieldKind::Time => 2,
            _ if field.kind.is_page_number() => {
                self.lose(What::Field, How::Approximated);
                0
            }
            _ => {
                self.lose(What::Field, if field.result.is_empty() { How::Dropped } else { How::Replaced });
                return self.inlines(&field.result, paragraph, number, out);
            }
        };
        out.push(Piece::Item(Item::Field(what), look));
        Ok(())
    }

    fn picture(&mut self, placed: &PlacedPicture, look: Look, out: &mut Vec<Piece>) -> Result<(), Error> {
        let id = placed.picture.0;
        let picture = self.document.pictures.get(id as usize);
        // WriteNow has QuickDraw's pictures only, which begin with their size and their frame.
        let Some(picture) =
            picture.filter(|picture| picture.kind == PictureKind::Pict && picture.data.len() >= 10)
        else {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        };
        let number = match self.picture_places.get(&id) {
            Some(&number) => number,
            None => {
                // A number is a word, and the first of them is 8.
                let Some(number) = u16::try_from(self.pictures.len()).ok().filter(|&n| n < u16::MAX - 8)
                else {
                    self.lose(What::Picture, How::Dropped);
                    return Ok(());
                };
                self.budget.memory(picture.data.len())?;
                self.pictures.push(picture.data.clone());
                self.picture_sizes.push(if self.is_old { old::size_of_record(&picture.data) } else { 0 });
                self.picture_places.insert(id, number);
                number
            }
        };
        let word = |at: usize| i64::from(i16::from_be_bytes([picture.data[at], picture.data[at + 1]]));
        let own = [word(6) - word(2), word(8) - word(4)].map(|n| n.clamp(1, 30_000));
        let crop = &placed.crop;
        let room = |n: i64| n.clamp(-15_000, 15_000);
        let [top, right, bottom, left] = [crop.top, crop.right, crop.bottom, crop.left].map(points).map(room);
        // Without a size it is as large as it says itself.
        let height = placed.height.map_or(own[0] - top - bottom, points).clamp(1, 15_000);
        let width = placed.width.map_or(own[1] - left - right, points).clamp(1, 15_000);
        let drawn = [-height - top, -left, bottom, width + right];
        if drawn[2] <= drawn[0] || drawn[3] <= drawn[1] {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        }
        let scale = [drawn[2] - drawn[0], drawn[3] - drawn[1]];
        if self.is_old {
            return self.old_picture(number, scale, *crop != docmeleon_text::Sides::default(), look, out);
        }
        let placed = Placed {
            picture: number,
            size: own.map(|n| n as u16),
            drawn: drawn.map(|n| n as i16),
            shown: [-height, 0, 0, width].map(|n| n as i16),
            scale: std::array::from_fn(|i| ((scale[i] << 16) / own[i]).clamp(1, u32::MAX.into()) as u32),
        };
        out.push(Piece::Picture { placed, look });
        Ok(())
    }

    /// Whether characters are of a style with this number, of the file's or of the user's.
    pub(super) fn char_styles(&self, style: Option<StyleId>) -> [u8; 2] {
        match self.number_of(style, StyleKind::Character) {
            Some(number @ (NOTE_NUMBER | NOTE_REFERENCE)) => [number, 0],
            Some(number) => [0, number],
            None => [0; 2],
        }
    }

    /// All that is said of characters.
    pub(super) fn chars_of(
        &self,
        own: &CharProps,
        style: Option<StyleId>,
        paragraph: Option<StyleId>,
    ) -> CharProps {
        let mut props = own.clone();
        for style in [style, paragraph].into_iter().flatten() {
            if let Some((chars, _)) = self.full.get(style.0 as usize) {
                props = props.over(chars);
            }
        }
        props.over(&self.document.default_chars)
    }
}
