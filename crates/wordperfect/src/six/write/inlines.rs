//! What is in a paragraph.

use docmeleon_packing::wordperfect::{self, first, text_of};

use super::shapes::Dress;
use super::*;
use crate::build::lies::Lies;
use crate::looks::{self, SUBSCRIPT, SUPERSCRIPT};
use crate::six::packets::{
    BOOKMARK, BORDER, BOX_STYLE, CONTENT, COUNTER, DATE_FORMAT, FILE_NAME, GRAPHICS, TARGET,
};
use crate::six::read::LETTERS;

/// The longest name of a bookmark, in characters.
const MOST_NAME: usize = 38;

/// Part of a paragraph.
pub(super) enum Piece {
    /// Letters and codes.
    Text {
        bytes: Vec<u8>,
        dress: Rc<Dress>,
        /// About how wide it is, in thousandths of 1/1200 inch.
        wide: i64,
    },
    Tab(Rc<Dress>),
    /// What comes after it is on a new line.
    Line(Rc<Dress>),
    /// What comes after it is on a new page or in a new column.
    Break(Break),
}

impl Piece {
    pub(super) fn dress(&self) -> Option<&Rc<Dress>> {
        match self {
            Piece::Text { dress, .. } | Piece::Tab(dress) | Piece::Line(dress) => Some(dress),
            Piece::Break(_) => None,
        }
    }
}

/// A character of WordPerfect's sets for the start of a text, how many bytes of the text it is for, and whether there is one.
fn character(text: &str) -> ([u8; 2], usize, bool) {
    let len = text.chars().next().map_or(1, char::len_utf8);
    match (first(text, wordperfect::Version::Six), text.as_bytes()[0]) {
        (Some((set, number, whole)), _) => ([number, set], whole, true),
        (None, byte @ b' '..=b'~') => ([byte, 0], len, true),
        _ => ([0; 2], len, false),
    }
}

/// A text of characters of two bytes, without the zero after it, and whether all its characters are there.
pub(super) fn word_string(text: &str) -> (Vec<u8>, bool) {
    let mut words = Vec::with_capacity(2 * text.len());
    let (mut rest, mut all) = (text, true);
    while let Some(c) = rest.chars().next() {
        if c == '\n' {
            // In a summary it is the end of a line.
            words.extend([HARD_RETURN, 0]);
            rest = &rest[1..];
            continue;
        }
        let (word, len, is_so) = character(rest);
        if is_so {
            words.extend(word);
        } else {
            all = false;
            let text = looks::instead(c);
            words.extend(text.chars().flat_map(|c| [if c == '?' { b'?' } else { b' ' }, 0]));
        }
        rest = &rest[len..];
    }
    (words, all)
}

/// The code for the start of a text, how many of its bytes it is for, and whether it is just that.
fn code_of(c: char, text: &str) -> (Vec<u8>, usize, bool) {
    let len = c.len_utf8();
    let single = match c {
        ' ' => Some(0x80),
        '\u{a0}' => Some(0x81),
        '\u{ad}' => Some(0x82),
        // It is where a line can end.
        '-' | '\u{2010}' => Some(0x84),
        // One where no line ends, which WordPerfect has as the character itself.
        '\u{2011}' => Some(b'-'),
        '\u{200b}' => Some(0x86),
        '!'..='~' => Some(c as u8),
        _ => None,
    };
    // Accents after a letter may be one character with it.
    let has_more = text.as_bytes().get(len).is_some_and(|next| !next.is_ascii());
    if let Some(byte) = single.filter(|_| !has_more) {
        return (vec![byte], len, true);
    }
    let ([number, set], whole, is_so) = character(text);
    match single {
        Some(byte) if !is_so || whole == len => (vec![byte], len, true),
        _ if !is_so => {
            let text = looks::instead(c);
            let code = text.chars().next().map(|c| code_of(c, text).0);
            (code.unwrap_or_default(), len, false)
        }
        _ => {
            // An accent may come apart from its letter in the text.
            let letter = text_of(set, number, wordperfect::Version::Six);
            let code = match LETTERS.iter().position(|known| Some(*known) == letter) {
                Some(at) => vec![at as u8 + 1],
                None => vec![0xf0, number, set, 0xf0],
            };
            (code, whole, true)
        }
    }
}

impl<'a> Writer<'a> {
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

    /// How the end of a paragraph looks.
    pub(super) fn mark(&mut self, p: &Paragraph) -> Rc<Dress> {
        let props = self.chars_of(&p.mark, None, p.style);
        Rc::new(self.dress(&props, false))
    }

    /// Adds letters and codes to the pieces, to the last one if it looks the same.
    fn add(&mut self, bytes: &[u8], wide: i64, dress: &Rc<Dress>, out: &mut Vec<Piece>) -> Result<(), Error> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.budget.memory(bytes.len())?;
        match out.last_mut() {
            Some(Piece::Text { bytes: last, dress: worn, wide: all }) if worn == dress => {
                last.extend(bytes);
                *all += wide;
            }
            _ => {
                self.budget.memory(size_of::<Piece>())?;
                out.push(Piece::Text { bytes: bytes.to_vec(), dress: dress.clone(), wide });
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
            if dress.is_hidden && !matches!(inline.kind, InlineKind::Text(_) | InlineKind::Bookmark(_)) {
                self.lose(What::CharacterFormat, How::Dropped);
            }
            match &inline.kind {
                InlineKind::Text(text) => self.letters(text, &dress, out)?,
                InlineKind::Tab => {
                    self.budget.memory(size_of::<Piece>())?;
                    out.push(Piece::Tab(dress));
                }
                InlineKind::LineBreak => {
                    self.budget.memory(size_of::<Piece>())?;
                    out.push(Piece::Line(dress));
                }
                InlineKind::Break(kind) if self.out.is_main() => out.push(Piece::Break(*kind)),
                InlineKind::Break(_) => self.lose(What::Section, How::Dropped),
                InlineKind::Note(id) => self.note(*id, dress, out)?,
                InlineKind::NoteNumber if self.out.kind.is_note() => {
                    let (which, count) = match self.out.kind {
                        Kind::Footnote => (0x0e, 0),
                        _ => (0x10, 1),
                    };
                    let mut code = Vec::new();
                    self.number(which, self.counts[count], self.out.kind, &mut code);
                    self.add(&code, dress.face.wide('1', false), &dress, out)?;
                }
                // Of a note that stands in the text.
                InlineKind::NoteNumber => self.letters("*", &dress, out)?,
                InlineKind::Picture(placed) => self.picture(placed, &dress, out)?,
                InlineKind::Field(field) => self.field(field, dress, paragraph, out)?,
                InlineKind::Bookmark(mark) => self.bookmark(mark, &dress, out)?,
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
        if dress.is_hidden && !bytes.is_empty() {
            // It is the text of a packet, and has no room in the line.
            self.budget.memory(bytes.len())?;
            let packet = self.store.add(Packet::of_text(&bytes));
            let mut code = Vec::new();
            put(0xd4, 0x46, &[packet], &[], &[], &mut code);
            return self.add(&code, 0, dress, out);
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
        let number = dress.face.wide('1', dress.is_bold());
        let mut code = Vec::new();
        if matches!(field.kind, FieldKind::Word(_)) && field.kind.is_page_number() {
            self.lose(What::Field, How::Approximated);
        }
        match &field.kind {
            kind if kind.is_page_number() || *kind == FieldKind::PageCount => {
                let which = if *kind == FieldKind::PageCount { 0x14 } else { 0x04 };
                self.number(which, 1, self.out.kind, &mut code);
                self.add(&code, 2 * number, &dress, out)
            }
            FieldKind::Date => {
                // Without a format of its own, it is as the program has it.
                let format = self.store.once(DATE_FORMAT, 0, vec![0]);
                put_with(3, 0xd4, 0x20, &[format], &[], &[], &mut code);
                self.add(&code, 12 * number, &dress, out)?;
                self.inlines(&field.result, paragraph, out)?;
                code.clear();
                put_with(3, 0xd4, 0x21, &[], &[], &[], &mut code);
                self.add(&code, 0, &dress, out)
            }
            FieldKind::Link(target)
                if !self.out.in_link && !target.is_empty() && !field.result.is_empty() =>
            {
                let (file, place) = target.rsplit_once('#').unwrap_or((target, ""));
                let packets = [(FILE_NAME, file, usize::MAX), (TARGET, place, MOST_NAME)];
                let packets = packets.map(|(kind, name, most)| {
                    if name.is_empty() { 0 } else { self.name(kind, &[], name, most, What::Field) }
                });
                put_with(2, 0xd4, 0x34, &packets, &[1], &[], &mut code);
                put_with(2, 0xd4, 0x35, &[], &[], &[], &mut code);
                self.add(&code, 0, &dress, out)?;
                self.out.in_link = true;
                self.inlines(&field.result, paragraph, out)?;
                self.out.in_link = false;
                code.clear();
                put_with(2, 0xd4, 0x36, &[], &[0, 0], &[], &mut code);
                put_with(3, 0xd4, 0x37, &[], &[], &[], &mut code);
                self.add(&code, 0, &dress, out)
            }
            _ => {
                let has_result = !field.result.is_empty();
                self.lose(What::Field, if has_result { How::Replaced } else { How::Dropped });
                self.inlines(&field.result, paragraph, out)
            }
        }
    }

    /// The packet for a name after these bytes, that is not longer than it can be.
    fn name(&mut self, kind: u8, before: &[u8], name: &str, most: usize, what: What) -> u16 {
        let (mut words, is_so) = word_string(name);
        if !is_so {
            self.lose(What::Character, How::Replaced);
        }
        if words.len() / 2 > most {
            self.lose(what, How::Approximated);
            words.truncate(2 * most);
        }
        words.extend([0, 0]);
        self.store.once(kind, 0, [before, &words].concat())
    }

    /// The codes around a number that the program works out, with what it is for now between them.
    fn number(&self, which: u8, n: u32, of: Kind, out: &mut Vec<u8>) {
        let numbers = match (which, of) {
            (0x0e, _) => self.document.footnotes,
            (0x10, _) => self.document.endnotes,
            _ => NoteNumbers::default(),
        };
        put_with(3, 0xda, which, &[], &[0], &[], out);
        let n = numbers.start.saturating_add(n).saturating_sub(1);
        let shown = numbers.kind.show(n, None);
        out.extend(shown.bytes().filter(u8::is_ascii_alphanumeric));
        put_with(3, 0xda, which + 1, &[], &[], &[], out);
    }

    fn bookmark(&mut self, mark: &Bookmark, dress: &Rc<Dress>, out: &mut Vec<Piece>) -> Result<(), Error> {
        /// It has a start and an end.
        const IS_PAIRED: u8 = 0x18;
        let (name, flags) = match mark {
            Bookmark::Start(name) => (name, 7),
            Bookmark::End(name) => (name, 6),
        };
        let packet = self.name(BOOKMARK, &[0, 0, IS_PAIRED, 0], name, MOST_NAME, What::Bookmark);
        let mut code = Vec::new();
        put_with(flags, 0xd4, 0x25, &[packet], &[], &[], &mut code);
        self.add(&code, 0, dress, out)
    }

    fn note(&mut self, id: NoteId, dress: Rc<Dress>, out: &mut Vec<Piece>) -> Result<(), Error> {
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
            self.after.push(&note.blocks);
            return self.letters("*", &dress, out);
        }
        let (kind, which, number) = match note.kind {
            NoteKind::Footnote => (Kind::Footnote, 0, 0x0e),
            NoteKind::Endnote => (Kind::Endnote, 2, 0x10),
        };
        let count = &mut self.counts[usize::from(kind == Kind::Endnote)];
        *count = count.saturating_add(1);
        let count = *count;
        let (text, _) = self.story(kind, &note.blocks)?;
        let packet = self.store.add(Packet::of_text(&text));
        let mut code = Vec::new();
        put_with(3, 0xd7, which, &[packet], &[], &[0; 5], &mut code);
        code.extend([0xf2, SUPERSCRIPT, 0xf2]);
        self.number(number, count, kind, &mut code);
        code.extend([0xf3, SUPERSCRIPT, 0xf3]);
        put_with(3, 0xd7, which + 1, &[], &[], &[], &mut code);
        // The number is raised between the codes for the note.
        let raised = 1 << SUPERSCRIPT | 1 << SUBSCRIPT;
        let plain = Dress { attributes: dress.attributes & !raised, ..(*dress).clone() };
        self.add(&code, dress.face.wide('1', false), &Rc::new(plain), out)
    }

    fn picture(
        &mut self,
        placed: &PlacedPicture,
        dress: &Rc<Dress>,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        let id = placed.picture.0;
        let picture = self.document.pictures.get(id as usize);
        let is_graphic = |picture: &&Picture| {
            picture.kind == PictureKind::Wpg
                && picture.data.starts_with(b"\xffWPC")
                && picture.data.len() > 16
        };
        let Some(picture) = picture.filter(is_graphic) else {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        };
        let packet = match self.picture_places.get(&id) {
            Some(&packet) => packet,
            None => {
                self.budget.memory(picture.data.len())?;
                let data = Cow::Owned(picture.data.to_vec());
                let graphic = self.store.add(Packet { kind: GRAPHICS, data, ..Packet::default() });
                // Its name in the file, after a word for the packet that says that the picture is kept in the file.
                let packet = self.store.once(CONTENT, HAS_CHILDREN, with_words(&[1, graphic, 1, 0]));
                self.picture_places.insert(id, packet);
                packet
            }
        };
        let size = [placed.width, placed.height].map(|side| side.map_or(0, |side| units(side).max(1)));
        // Where one side is as the other makes it the picture has its own form.
        let lies = if size.contains(&0) {
            if placed.crop != Sides::default() {
                self.lose(What::Picture, How::Approximated);
            }
            let own = picture.natural_size().map_or(size, |own| own.map(units));
            Lies { own, ..Lies::default() }
        } else {
            Lies::of_crop(size, placed.crop.map(units))
        };
        let style = self.box_style(Inside::Picture);
        let mut code = Vec::new();
        put(0xdf, 0, &[style, packet, 0], &box_data(Some(lies), size), &[], &mut code);
        self.add(&code, i64::from(size[0]) * 1000, dress, out)
    }

    /// The packet for the style of boxes: that of the program for figures, without lines around it.
    pub(super) fn box_style(&mut self, inside: Inside) -> u16 {
        // The number of the box: a counter of the program's own, whose first level is counted.
        let mut counter = vec![0x81];
        counter.resize(32, 0);
        counter.extend([1, 0, 0, 0, 0, 0, 0x20, 0, 0x20, 0]);
        counter.extend(word_string("Level 1").0);
        counter.extend([0; 4]);
        let counter = self.store.once(COUNTER, IS_IN_USE, counter);
        // The styles of its text and of its number.
        let text = self.store.style(35, &[]);
        let number = self.store.style(18, &[]);
        let border = self.store.parent(BORDER, &[], &shapes::border(0, 0, [0; 4]));
        // Its name: that of figures. And that it has a counter.
        let mut data = vec![4, 0, 0, 0, 0, 0, 1, 0, 1];
        // Where it stands: like a letter in a line, as wide and as high as the code says.
        data.extend([16, 0, 0, 1, 5, 0, 0, 1, 2, 1, 0, 0, 0, 60, 15, 1, 60, 15]);
        match inside {
            // A text, that starts at the top left.
            Inside::Text => data.extend([7, 0, 0, 1, 0, 2, 0, 0, 0]),
            Inside::Picture => {
                // In the middle, and it keeps its form.
                data.extend([61, 0, 0, 3, 10, 56, 0]);
                // How the picture is shown: with its own size, colours and place in the box, and not turned.
                data.extend([0; 6]);
                data.extend([0, 0, 1, 0, 0, 0, 1, 0]);
                data.extend([0; 12]);
                data.push(127);
                data.extend([0; 9]);
                data.extend([0, 0, 255, 255].repeat(5));
            }
        }
        // The text beside it, which there is not, the lines around it, and what is behind it: nothing.
        data.extend([7, 0, 6, 99, 1, 255, 255, 0, 0]);
        data.extend([5, 0, 1, 2, 0, 0, 0]);
        data.extend([5, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0]);
        let mut sized = (data.len() as u16).to_le_bytes().to_vec();
        sized.extend(data);
        self.store.parent(BOX_STYLE, &[counter, text, number, border], &sized)
    }
}

/// What is in a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Inside {
    Text,
    Picture,
}

/// The data of a code for a box of this size, that stands in the line like a letter: with a picture that lies in it so, or a text.
pub(super) fn box_data(picture: Option<Lies>, size: [i32; 2]) -> Vec<u8> {
    // As it is asked for, or as large as what is in it.
    let [width, height] = size.map(|side| {
        let [low, high] = held::word(side).to_le_bytes();
        [u8::from(side == 0), low, high]
    });
    let mut data = vec![0; 14];
    let inside = match picture {
        // What is in it: the packet with the text comes with the code.
        None => vec![9, 0, 0, 0x60, 1, 4, 0, 0, 0x80, 1, 1],
        // Its own size, how much larger it is and how far it is moved, and whether it keeps its form.
        Some(lies) => {
            let [across, down] = lies.own.map(|side| held::word(side).to_le_bytes());
            let mut data = vec![31, 0, 0, 0x70, 3, 24, 0, 0, 0xd8, 1, 1];
            data.extend([across, down].concat());
            data.extend([lies.scale, lies.moved].concat().into_iter().flat_map(i32::to_le_bytes));
            data.extend([0x10, if lies.is_stretched { 0x10 } else { 0 }]);
            data
        }
    };
    let len = 39 + inside.len() as u8;
    data.extend([len + 4, 0, len, 0, 0, 0x7a]);
    // Where it stands: like a letter, on the line, so wide and so high.
    data.extend([13, 0, 0, 0x5c, 7, 2, 13, 0, 0]);
    data.extend([width, height].concat());
    data.extend(inside);
    data.extend([4, 0, 0, 0x80, 1, 1]);
    data.extend([8, 0, 0, 0x40, 4, 0, 0, 0x40, 2, 2]);
    data.extend([4, 0, 0, 0x40, 15, 1, 0, 0]);
    data
}
