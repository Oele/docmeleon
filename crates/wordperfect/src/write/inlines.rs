//! What is in a paragraph.

use docmeleon_packing::wordperfect::{self, first};

use super::shapes::Dress;
use super::*;
use crate::build::lies::Lies;
use crate::codes::MOST_DATA;

/// Part of a paragraph.
pub(super) enum Piece {
    /// Letters and codes.
    Text {
        bytes: Vec<u8>,
        dress: Rc<Dress>,
        /// About how wide it is, in thousandths of 1/1200 inch.
        wide: i64,
        /// How much higher than its letters it is, for a picture.
        height: i32,
    },
    Tab(Rc<Dress>),
    /// What comes after it is on a new line.
    Line,
    /// What comes after it is on a new page or in a new column.
    Break(Break),
}

impl Piece {
    pub(super) fn dress(&self) -> Option<&Rc<Dress>> {
        match self {
            Piece::Text { dress, .. } | Piece::Tab(dress) => Some(dress),
            Piece::Line | Piece::Break(_) => None,
        }
    }
}

/// The codes of a text, and whether each is for just the character that the text has.
pub(super) fn codes_of(text: &str) -> impl Iterator<Item = (Vec<u8>, bool)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let c = rest.chars().next()?;
        let (code, len, is_so) = code_of(c, rest);
        rest = &rest[len..];
        Some((code, is_so))
    })
}

/// The code for the start of a text, how many of its bytes it is for, and whether it is just that.
fn code_of(c: char, text: &str) -> (Vec<u8>, usize, bool) {
    let len = c.len_utf8();
    let single = match c {
        // It is where a line can end.
        '-' | '\u{2010}' => Some(0xa9),
        // One where no line ends, which WordPerfect has as the character itself.
        '\u{2011}' => Some(b'-'),
        ' '..='~' => Some(c as u8),
        '\u{a0}' => Some(0xa0),
        '\u{ad}' => Some(0xac),
        '\u{200b}' => Some(0x93),
        _ => None,
    };
    // Accents after a letter may be one character with it.
    let has_more = text.as_bytes().get(len).is_some_and(|next| !next.is_ascii());
    if let Some(byte) = single.filter(|_| !has_more) {
        return (vec![byte], len, true);
    }
    match (first(text, wordperfect::Version::Five1), single) {
        (Some((_, _, whole)), Some(byte)) if whole == len => (vec![byte], len, true),
        (Some((set, number, whole)), _) => (vec![0xc0, number, set, 0xc0], whole, true),
        (None, Some(byte)) => (vec![byte], len, true),
        (None, None) => (code_instead(c), len, false),
    }
}

fn code_instead(c: char) -> Vec<u8> {
    let text = looks::instead(c);
    text.chars().next().map(|c| code_of(c, text).0).unwrap_or_default()
}

impl<'a> Writer<'a> {
    /// All that is said of characters.
    fn chars_of(&self, own: &CharProps, style: Option<StyleId>, paragraph: Option<StyleId>) -> CharProps {
        let mut props = own.clone();
        for style in [style, paragraph].into_iter().flatten() {
            if let Some((chars, _)) = self.full.get(style.0 as usize) {
                props = props.over(chars);
            }
        }
        props.over(&self.document.default_chars)
    }

    /// How the end of a paragraph looks.
    pub(super) fn mark(&mut self, p: &Paragraph) -> Rc<Dress> {
        let props = self.chars_of(&p.mark, None, p.style);
        Rc::new(self.dress(&props, false))
    }

    /// Adds letters and codes to the pieces, to the last one if it looks the same.
    fn add(&mut self, bytes: &[u8], wide: i64, dress: &Rc<Dress>, out: &mut Vec<Piece>) -> Result<(), Error> {
        self.budget.memory(bytes.len())?;
        match out.last_mut() {
            Some(Piece::Text { bytes: last, dress: worn, wide: all, .. }) if worn == dress => {
                last.extend(bytes);
                *all += wide;
            }
            _ => {
                self.budget.memory(size_of::<Piece>())?;
                out.push(Piece::Text { bytes: bytes.to_vec(), dress: dress.clone(), wide, height: 0 });
            }
        }
        Ok(())
    }

    /// The pieces of what is in a paragraph with a style.
    pub(super) fn inlines(
        &mut self,
        inlines: &'a [Inline],
        paragraph: Option<StyleId>,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        self.enter()?;
        for inline in inlines {
            self.budget.work(1)?;
            if inline.own.iter().any(|own| own.format != crate::NAME) {
                self.lose(What::Own, How::Dropped);
            }
            let props = self.chars_of(&inline.props, inline.style, paragraph);
            let dress = Rc::new(self.dress(&props, true));
            match &inline.kind {
                InlineKind::Text(text) => self.letters(text, &dress, out)?,
                InlineKind::Tab => {
                    self.budget.memory(size_of::<Piece>())?;
                    out.push(Piece::Tab(dress));
                }
                InlineKind::LineBreak => out.push(Piece::Line),
                InlineKind::Break(kind) if self.out.is_main() => out.push(Piece::Break(*kind)),
                InlineKind::Break(_) => self.lose(What::Section, How::Dropped),
                InlineKind::Note(id) => self.note(*id, dress, out)?,
                InlineKind::NoteNumber if self.out.kind == Kind::Note => {
                    let wide = dress.face.wide('1', false);
                    self.add(&[0x8d], wide, &dress, out)?;
                }
                // Of a note that stands in the text.
                InlineKind::NoteNumber => self.letters("*", &dress, out)?,
                InlineKind::Picture(placed) => self.picture(placed, &dress, out)?,
                InlineKind::Field(field) => self.field(field, dress, paragraph, out)?,
                InlineKind::Bookmark(_) => {}
                _ => self.lose(What::Unknown, How::Dropped),
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn letters(&mut self, text: &str, dress: &Rc<Dress>, out: &mut Vec<Piece>) -> Result<(), Error> {
        self.budget.work(text.len())?;
        self.budget.memory(text.len())?;
        let text = looks::with_signs(text, &dress.face.name);
        let upper;
        let mut rest = &*text;
        if dress.is_upper {
            self.budget.memory(2 * text.len())?;
            upper = text.to_uppercase();
            rest = &upper;
        }
        let is_bold = dress.is_bold();
        let mut bytes = Vec::with_capacity(rest.len());
        let mut wide = 0;
        while let Some(c) = rest.chars().next() {
            let (mut code, len, is_so) = code_of(c, rest);
            let mut shown = Some(c);
            if !is_so {
                shown = looks::instead(c).chars().next();
                self.lose(What::Character, if code.is_empty() { How::Dropped } else { How::Replaced });
                if self.is_label && looks::is_bullet(c) {
                    code = code_of('•', "•").0;
                    shown = Some('•');
                }
            }
            wide += shown.map_or(0, |c| dress.face.wide(c, is_bold));
            bytes.extend(code);
            rest = &rest[len..];
        }
        self.add(&bytes, wide, dress, out)
    }

    fn field(
        &mut self,
        field: &'a Field,
        dress: Rc<Dress>,
        paragraph: Option<StyleId>,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        let is_american = matches!(dress.language, None | Some([b'U', b'S']));
        let number = dress.face.wide('1', dress.is_bold());
        let date: &[u8] = match (&field.kind, is_american) {
            (kind, _) if kind.is_page_number() => {
                if *kind != FieldKind::PageNumber {
                    self.lose(What::Field, How::Approximated);
                }
                return self.add(&[0x02], 2 * number, &dress, out);
            }
            // The month as a word, the day and the year, or the hour and the minute.
            (FieldKind::Date, true) => b"3 1, 4",
            (FieldKind::Date, false) => b"1 3 4",
            (FieldKind::Time, true) => b"8:90",
            (FieldKind::Time, false) => b"7:9",
            _ => {
                let has_result = !field.result.is_empty();
                self.lose(What::Field, if has_result { How::Replaced } else { How::Dropped });
                return self.inlines(&field.result, paragraph, out);
            }
        };
        // There is always room for a format of 29 characters, and a zero.
        let mut data = date.to_vec();
        data.resize(30, 0);
        let mut code = Vec::new();
        put(&Code::Group(0xd8, 0, &data), &mut code);
        self.add(&code, 12 * number, &dress, out)
    }

    fn note(&mut self, id: NoteId, dress: Rc<Dress>, out: &mut Vec<Piece>) -> Result<(), Error> {
        let at = id.0 as usize;
        // A note is written where it is named first.
        let (Some(note), Some(false)) = (self.document.notes.get(at), self.written_notes.get(at)) else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.written_notes[at] = true;
        let is_end = note.kind == NoteKind::Endnote;
        let wide = dress.face.wide('1', false);
        if self.out.kind == Kind::Main {
            let count = &mut self.counts[usize::from(is_end)];
            *count = count.saturating_add(1);
            let count = count.to_le_bytes();
            let mut data = vec![0, count[0], count[1]];
            // What WordPerfect works out for itself: the lines on each page, the pages, the boxes in it.
            data.resize(if is_end { 7 } else { 15 }, 0);
            let (text, _) = self.story(Kind::Note, &note.blocks, self.page_frame())?;
            if data.len() + text.len() <= MOST_DATA {
                data.extend(text);
                let mut code = Vec::new();
                put(&Code::Group(0xd6, u8::from(is_end), &data), &mut code);
                // WordPerfect raises the number itself.
                let plain = Dress { attributes: dress.attributes & !(3 << 5), ..(*dress).clone() };
                return self.add(&code, wide, &Rc::new(plain), out);
            }
        }
        // Only the main text has notes, and none is so long.
        self.lose(What::Note, How::Approximated);
        self.after.push(&note.blocks);
        self.letters("*", &dress, out)
    }

    fn picture(
        &mut self,
        placed: &PlacedPicture,
        dress: &Rc<Dress>,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        let id = placed.picture.0;
        let picture = self.document.pictures.get(id as usize);
        // Its head is not in the file, which has pictures of the version of WordPerfect 5 only.
        let Some(picture) = picture.filter(|picture| {
            let head = &crate::WPG_HEAD;
            let is_known = picture.data.len() >= head.len() && picture.data.starts_with(&head[..11]);
            picture.kind == PictureKind::Wpg && is_known
        }) else {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        };
        let number = match self.picture_places.get(&id) {
            Some(&number) => number,
            None => {
                let Ok(number) = u16::try_from(self.pictures.len()) else {
                    self.lose(What::Picture, How::Dropped);
                    return Ok(());
                };
                self.pictures.push(picture.data.clone());
                self.picture_places.insert(id, number);
                number
            }
        };
        let size = [placed.width, placed.height].map(|side| side.map_or(0, |side| units(side).max(1)));
        let own = picture.natural_size().map_or([0; 2], |own| own.map(units));
        let crop = if size.contains(&0) { Sides::default() } else { placed.crop.map(units) };
        let (hundredths, lies) = Lies::in_hundredths(own, size, crop);
        let there = lies.place(placed.picture, size, Sides::default()).crop;
        // A hundredth of its size is as near as this can be.
        let is_near = |a: Length, b: Length, side: i32| units(a - b).abs() <= (side / 100).max(12);
        let (asked, [wide, high]) = (placed.crop, size);
        let is_same = is_near(asked.left, there.left, wide)
            && is_near(asked.right, there.right, wide)
            && is_near(asked.top, there.top, high)
            && is_near(asked.bottom, there.bottom, high);
        if !is_same {
            self.lose(What::Picture, How::Approximated);
        }
        // The number 128 is that of WordPerfect's own graphics.
        let mut code = self.a_box(size, 128, number, &[]).unwrap_or_default();
        // Behind the four bytes that start the code.
        let mut word = |at: usize, n: u16| {
            if let Some(there) = code.get_mut(4 + at..6 + at) {
                there.copy_from_slice(&n.to_le_bytes());
            }
        };
        for i in 0..2 {
            word(34 + 2 * i, held::word(lies.own[i]));
            word(40 + 2 * i, hundredths[i]);
            word(44 + 2 * i, lies.shift[i] as i16 as u16);
        }
        let [width, height] = size;
        self.budget.memory(code.len() + size_of::<Piece>())?;
        out.push(Piece::Text { bytes: code, dress: dress.clone(), wide: i64::from(width) * 1000, height });
        Ok(())
    }

    /// The number of a next box or table, as the file has it: with that of a second level, which starts at 1.
    pub(super) fn next_number(&mut self, kind: usize) -> u16 {
        self.counts[kind] = self.counts[kind].saturating_add(1).min(0x7ff);
        self.counts[kind] << 5 | 1
    }

    /// The code of a box that stands in the line like a letter, with no lines around it, if it can have so much text.
    pub(super) fn a_box(&mut self, size: [i32; 2], kind: u8, picture: u16, text: &[u8]) -> Option<Vec<u8>> {
        const HEAD: usize = 117;
        if HEAD + text.len() > MOST_DATA {
            return None;
        }
        let number = self.next_number(2);
        let mut data = vec![0; HEAD];
        let mut word = |at: usize, n: u16| data[at..at + 2].copy_from_slice(&n.to_le_bytes());
        word(0, number);
        let [width, height] = size.map(held::word);
        // The size, as it is and as it was asked for.
        word(4, width);
        word(6, height);
        word(103, width);
        word(105, height);
        word(36, if text.is_empty() { 0 } else { height });
        // The picture is in its own size, and the page is that on which its code is.
        word(40, 100);
        word(42, 100);
        word(109, picture);
        // Like a letter, on the line; each side as it was asked for, or as large as what is in it.
        data[2] = 2;
        data[3] = if height > 0 && text.is_empty() { 0x10 } else { 0 } | if width > 0 { 0x20 } else { 0 };
        data[48] = kind;
        data.extend(text);
        let mut code = Vec::new();
        // One of the user's kind has no lines around it.
        put(&Code::Group(0xda, 3, &data), &mut code);
        Some(code)
    }
}
