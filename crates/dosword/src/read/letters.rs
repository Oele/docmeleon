//! The letters of a paragraph and what stands between them.

use std::ops::Range;
use std::sync::Arc;

use docmeleon_text::{
    Bookmark, Break, Capitals, Field, FieldKind, InlineKind, Note, Position, Strike, Underline,
};

use super::*;
use crate::file;

/// What each byte is.
pub(super) struct Letters([Option<char>; 256]);

impl Letters {
    pub(super) fn new(system: System, code_page: u16) -> Letters {
        let mut all = [None; 256];
        for (byte, letter) in (0..=255u8).zip(&mut all) {
            *letter = match (system, byte) {
                (System::Dos, 0..=0x1f | 0x7f) => names::sign(byte),
                (System::Dos, _) => charset::decode(code_page, &[byte]).chars().next(),
                (System::Macintosh, _) => Some(charset::old_mac_roman(byte)),
                // The line above a letter is the last one, and Write has it for a space where no line ends.
                (System::AtariSt, 0xff) => Some('\u{a0}'),
                (System::AtariSt, _) => Some(charset::atari_st(byte)),
            };
            *letter = letter.filter(|&c| c != charset::UNKNOWN && !c.is_control());
        }
        Letters(all)
    }

    fn letter(&self, byte: u8) -> Option<char> {
        self.0[usize::from(byte)]
    }

    /// Text without anything else than letters.
    pub(super) fn plain(&self, text: &[u8]) -> String {
        text.iter().filter(|&&byte| byte >= b' ').filter_map(|&byte| self.letter(byte)).collect()
    }

    /// Whether the line at this place is one, and not a hyphen that parts no word. Then there are more than two of them, or there is
    /// another such sign beside it.
    fn is_line(&self, text: &[u8], at: usize) -> bool {
        let is_line = |&&byte: &&u8| byte == byte::HARD_HYPHEN;
        let before = text[..at].iter().rev().take_while(is_line).count();
        let after = text[at..].iter().take_while(is_line).count();
        let beside = [text[..at - before].last(), text.get(at + after)];
        before + after > 2
            || beside.into_iter().flatten().any(|&byte| self.letter(byte).is_some_and(names::draws))
    }
}

/// An end of a place with a name.
pub(super) struct End {
    at: usize,
    kind: Bookmark,
}

impl<'a> Reader<'a> {
    /// Puts the ends of places with names in order, the last one first.
    pub(super) fn place_ends(&mut self) {
        for bookmark in &self.parts.bookmarks {
            let name: Arc<str> = self.letters.plain(&bookmark.name).into();
            self.ends.push(End { at: bookmark.start, kind: Bookmark::Start(name.clone()) });
            self.ends.push(End { at: bookmark.end, kind: Bookmark::End(name) });
        }
        // A place starts before it ends, also if nothing is in it.
        self.ends.sort_by_key(|end| std::cmp::Reverse((end.at, matches!(end.kind, Bookmark::End(_)))));
    }

    /// The look at a place, and where the next one starts. Places come in order.
    fn look_at(&mut self, at: usize) -> (Look, usize) {
        let looks = &self.parts.looks;
        while looks.get(self.look).is_some_and(|look| look.0 <= at) {
            self.look += 1;
        }
        looks.get(self.look).map_or((self.parts.system.look(), usize::MAX), |&(end, look)| (look, end))
    }

    pub(super) fn chars_at(&mut self, at: usize) -> (CharProps, Option<StyleId>) {
        let look = self.look_at(at).0;
        self.chars(look)
    }

    /// What a look says beyond the usual, and its style.
    fn chars(&mut self, look: Look) -> (CharProps, Option<StyleId>) {
        let look = Look { is_special: false, is_new: false, ..look };
        if let Some((_, props, style)) = self.last.as_ref().filter(|last| last.0 == look) {
            return (props.clone(), *style);
        }
        let mut props = CharProps::default();
        let mut style = None;
        if look.is_styled {
            style = (look.style != names::PLAIN_CHARS && look.style < names::PLAIN_PARAS)
                .then(|| self.style(look.style));
        } else {
            let system = self.parts.system;
            let usual = system.look();
            let (font, is_known) = names::font(system, look.font);
            if !is_known && self.fonts_told.insert(look.font) {
                self.lose(What::Font, if system == System::Dos { How::Approximated } else { How::Replaced });
            }
            props = CharProps {
                font: (font != names::font(system, usual.font).0).then(|| font.into()),
                size: (look.size != usual.size && look.size > 0)
                    .then(|| Length::new(look.size.into(), Unit::HALF_POINT)),
                bold: look.bold.then_some(true),
                italic: look.italic.then_some(true),
                underline: match (look.double_underline, look.underline) {
                    (true, _) => Some(Underline::Double),
                    (_, true) => Some(Underline::Single),
                    _ => None,
                },
                strike: look.strike.then_some(Strike::Single),
                capitals: match look.capitals {
                    file::Capitals::None => None,
                    file::Capitals::All => Some(Capitals::All),
                    file::Capitals::Small => Some(Capitals::Small),
                },
                outline: look.outline.then_some(true),
                shadow: look.shadow.then_some(true),
                hidden: look.hidden.then_some(true),
                color: (look.color != 0).then(|| Color::Rgb(names::color(look.color))),
                position: match look.raised {
                    0 => None,
                    1.. => Some(Position::Super),
                    _ => Some(Position::Sub),
                },
                ..CharProps::default()
            };
        }
        self.last = Some((look, props.clone(), style));
        (props, style)
    }

    /// Reads what is in a paragraph, and gives the size of its biggest letters.
    pub(super) fn inlines(&mut self, range: Range<usize>, paragraph: &mut Paragraph) -> Result<u8, Error> {
        let mut biggest = 0;
        let mut at = range.start;
        while at < range.end {
            let (look, end) = self.look_at(at);
            let mut end = end.min(range.end);
            while self.ends.last().is_some_and(|next| next.at <= at) {
                self.bookmark(paragraph)?;
            }
            end = self.ends.last().map_or(end, |next| end.min(next.at));
            let (props, style) = self.chars(look);
            if look.is_new {
                self.lose(What::Revision, How::Dropped);
            }
            // The end of a page is as high as nothing.
            if self.parts.text[at..end].iter().any(|&byte| byte != byte::PAGE_BREAK) {
                biggest = biggest.max(if look.is_styled { self.parts.system.look().size } else { look.size });
            }
            self.budget.work(end - at)?;
            self.budget.memory(3 * (end - at) + size_of::<Inline>())?;
            let out = &mut paragraph.inlines;
            // Text goes on after a look that says the same, or something that no document has.
            let last = out.pop_if(|last| {
                matches!(last.kind, InlineKind::Text(_)) && last.props == props && last.style == style
            });
            let mut letters = match last.map(|last| last.kind) {
                Some(InlineKind::Text(letters)) => letters,
                _ => String::new(),
            };
            for at in at..end {
                let byte = self.parts.text[at];
                let Some(kind) = self.kind(at, byte, look, &range, paragraph)? else {
                    match self.text_letter(at, byte, look, &range) {
                        Some(c) => letters.push(c),
                        None => self.lose(What::Character, How::Dropped),
                    }
                    continue;
                };
                let inline = |kind| Inline { props: props.clone(), style, ..Inline::new(kind) };
                self.budget.memory(2 * size_of::<Inline>())?;
                if !letters.is_empty() {
                    paragraph.inlines.push(inline(InlineKind::Text(std::mem::take(&mut letters))));
                }
                match kind {
                    Kind::Inline(kind) => paragraph.inlines.push(inline(kind)),
                    Kind::Nothing => {}
                }
            }
            if !letters.is_empty() {
                paragraph.inlines.push(Inline { props, style, ..Inline::new(InlineKind::Text(letters)) });
            }
            at = end;
        }
        while self.ends.last().is_some_and(|next| next.at <= range.end) {
            self.bookmark(paragraph)?;
        }
        Ok(biggest)
    }

    fn bookmark(&mut self, paragraph: &mut Paragraph) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        paragraph.inlines.extend(self.ends.pop().map(|end| Inline::new(InlineKind::Bookmark(end.kind))));
        Ok(())
    }

    /// The letter of a byte.
    fn text_letter(&self, at: usize, byte: u8, look: Look, range: &Range<usize>) -> Option<char> {
        let system = self.parts.system;
        let is_symbol = !look.is_styled && names::has_signs(system, look.font);
        match byte {
            _ if is_symbol && (b'!'..=0xfe).contains(&byte) => char::from_u32(0xf000 + u32::from(byte)),
            byte::SOFT_HYPHEN => Some('\u{ad}'),
            0x11..=0x14 if system == System::Macintosh && look.font == mac_font::CHICAGO => {
                Some(mac_font::CHICAGO_SIGNS[usize::from(byte - 0x11)])
            }
            _ if system != System::Dos => self.letters.letter(byte),
            byte::DASH => Some('—'),
            byte::HARD_HYPHEN if !self.letters.is_line(&self.parts.text[range.clone()], at - range.start) => {
                Some('\u{2011}')
            }
            _ => self.letters.letter(byte),
        }
    }

    /// What a byte is if it is no letter.
    fn kind(
        &mut self,
        at: usize,
        byte: u8,
        look: Look,
        range: &Range<usize>,
        paragraph: &mut Paragraph,
    ) -> Result<Option<Kind>, Error> {
        if let Some(&id) = self.notes.get(&at) {
            self.note(id, byte, look);
            return Ok(Some(Kind::Inline(InlineKind::Note(id))));
        }
        let field = |kind| Kind::Inline(InlineKind::Field(Field { kind, result: Vec::new() }));
        Ok(Some(match byte {
            b'\t' if !look.is_special => Kind::Inline(InlineKind::Tab),
            byte::LINE => Kind::Inline(InlineKind::LineBreak),
            byte::PAGE_BREAK if at == range.start && at > self.top => {
                paragraph.props.page_break_before = Some(true);
                Kind::Nothing
            }
            byte::PAGE_BREAK => Kind::Inline(InlineKind::Break(Break::Page)),
            byte::COLUMN_BREAK => Kind::Inline(InlineKind::Break(Break::Column)),
            // One that no line feed comes after ends no paragraph. Files that lost those have it where lines ended.
            b'\r' if !look.is_special => {
                self.lose(What::Character, How::Approximated);
                Kind::Inline(InlineKind::LineBreak)
            }
            _ if !look.is_special => return Ok(None),
            byte::PAGE_NUMBER => field(FieldKind::PageNumber),
            byte::DATE => field(FieldKind::Date),
            byte::TIME => field(FieldKind::Time),
            byte::REMARK | byte::NOTE if self.is_in_note(at) => Kind::Inline(InlineKind::NoteNumber),
            byte::COUNT | byte::REFERENCE => match self.field(at) {
                Some(field) => Kind::Inline(InlineKind::Field(field)),
                None => {
                    self.lose(What::Field, How::Dropped);
                    Kind::Nothing
                }
            },
            byte::REMARK | byte::NOTE | byte::NEXT_PAGE => {
                self.lose(What::Field, How::Dropped);
                Kind::Nothing
            }
            _ => return Ok(None),
        }))
    }

    fn is_in_note(&self, at: usize) -> bool {
        self.parts.notes.first().is_some_and(|first| first.text <= at)
    }

    /// Makes the note that is named here; its text comes later.
    fn note(&mut self, id: NoteId, byte: u8, look: Look) {
        let at = self.parts.notes[id.0 as usize].at;
        let divisions = &self.parts.divisions;
        let division = divisions.get(divisions.partition_point(|division| division.0 <= at));
        let is_auto = look.is_special && matches!(byte, byte::NOTE | byte::REMARK);
        if is_auto && byte == byte::REMARK {
            self.lose(What::Comment, How::Approximated);
        }
        let kind = match division {
            Some((_, Division { notes_at_end: true, .. })) => NoteKind::Endnote,
            _ => NoteKind::Footnote,
        };
        let mark = if is_auto { None } else { self.letters.letter(byte) };
        let mark = mark.map(|mark| mark.to_string().into());
        self.document.notes[id.0 as usize] = Note { kind, mark, blocks: Vec::new() };
    }

    /// A number that Word counts, or that stands somewhere else.
    fn field(&mut self, at: usize) -> Option<Field> {
        if let Some(count) = self.counts.get(&at) {
            let name = self.letters.plain(&count.name);
            let number = self.counted.entry(&count.name).or_default();
            *number = if count.action == 2 { count.value.into() } else { *number + 1 };
            let (switch, result) = match count.action {
                0 => (String::new(), vec![Inline::text(number.to_string())]),
                1 => (" \\h".to_owned(), Vec::new()),
                _ => (format!(" \\r{number} \\h"), Vec::new()),
            };
            return Some(Field { kind: FieldKind::Word(format!("SEQ {name}{switch}")), result });
        }
        let reference = self.references.get(&at)?;
        let [name, bookmark] = [&reference.name, &reference.bookmark].map(|text| self.letters.plain(text));
        let instruction = match name.to_ascii_lowercase().as_str() {
            "page" => format!("PAGEREF {bookmark}"),
            "footnote" => format!("NOTEREF {bookmark}"),
            _ => format!("SEQ {name} {bookmark}"),
        };
        Some(Field { kind: FieldKind::Word(instruction), result: Vec::new() })
    }
}

/// Something that is no letter.
enum Kind {
    Inline(InlineKind),
    Nothing,
}
