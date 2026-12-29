//! A text as paragraphs.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::{
    Block, Break, CharProps, Field, FieldKind, Inline, InlineKind, Label, Note, NoteId, NoteKind, ParaProps,
    Paragraph, StyleId,
};

use super::Reader;
use super::lists::Numbering;
use super::objects::Object;
use super::props::Letters;
use crate::file::Content;
use crate::looks::Look;
use crate::text::{Text, Token};

/// The signs in a text.
const END: u8 = 0;
const COLUMN_BREAK: u8 = 1;
const NOTE: u8 = 2;
const FRAME: u8 = 3;
const DATE: u8 = 4;
const TIME: u8 = 5;
const NUMBER: u8 = 6;
const NOTE_NUMBER: u8 = 7;
const HYPHEN: u8 = 8;
const TAB: u8 = 9;
const LINE: u8 = 10;
const PAGE_BREAK: u8 = 11;
const SECTION: u8 = 12;
const RETURN: u8 = 13;

/// The kinds of things that stand at signs.
const IS_NOTE: u16 = 0;
const IS_FRAME: u16 = 1;
const IS_NUMBER: u16 = 2;

/// How wide the room for what is before a paragraph is: the levels of an outline are so far from each other.
const LABEL_ROOM: Length = Length::points(18);

/// Where the reader is in a text.
struct Flow {
    /// The paragraph that is not at its end.
    last: Paragraph,
    /// What comes after it.
    after: Vec<Block>,
    /// The blocks of each section.
    done: Vec<Vec<Block>>,
    numbering: Numbering,
    look: Look,
    /// What the look says beyond the style of the paragraph, and how its codes are to be read.
    chars: CharProps,
    letters: Letters,
}

impl<'a> Reader<'a> {
    /// The main text, in its sections, with what stands on its pages before the paragraphs that it stands at.
    pub(super) fn main(
        &mut self,
        text: &'a Text<'a>,
        objects: Vec<(u32, Vec<Block>)>,
    ) -> Result<Vec<Vec<Block>>, Error> {
        self.flows(text, objects, 0)
    }

    /// The sections of a text. There is always one, and it always has a paragraph.
    pub(super) fn flows(
        &mut self,
        text: &'a Text<'a>,
        objects: Vec<(u32, Vec<Block>)>,
        depth: usize,
    ) -> Result<Vec<Vec<Block>>, Error> {
        self.budget.depth(depth)?;
        self.budget.work(text.text.len() + text.looks.len() + text.runs.len() + text.tokens.len())?;
        let bytes = &text.text[..];
        let len = bytes.iter().position(|&byte| byte == END).unwrap_or(bytes.len());
        let mut objects = objects.into_iter().peekable();
        let mut flow = Flow {
            last: Paragraph::default(),
            after: Vec::new(),
            done: vec![Vec::new()],
            numbering: Numbering::default(),
            look: Look { font: self.plain.font, size: self.plain.size, color: 1, ..Look::default() },
            chars: CharProps::default(),
            letters: Letters::Roman,
        };
        let mut looks = text.looks.iter().peekable();
        let mut runs = text.runs.iter().peekable();
        let mut run = text.runs.first().copied().unwrap_or_default();
        let mut tokens = text.tokens.iter().peekable();
        let mut at = 0;
        let mut starts = true;
        loop {
            if starts {
                // What stands on the page comes before the paragraph that is next to it, or after it if that is nearer.
                let rest = bytes.get(at..len).unwrap_or_default();
                let end = at + rest.iter().position(|&b| matches!(b, RETURN | SECTION)).unwrap_or(rest.len());
                self.budget.work(end - at)?;
                while let Some((_, blocks)) =
                    objects.next_if(|object| object.0 as usize <= at + (end - at) / 2)
                {
                    flow.done.last_mut().into_iter().for_each(|done| done.extend_from_slice(&blocks));
                }
                while let Some(next) = runs.next_if(|run| run.from as usize <= at) {
                    run = *next;
                }
                let (style, mut props) = self.paras(run.ruler)?;
                let item = self.item(run.label, &mut flow.numbering)?;
                let label = item.map(|item| Label { item: Some(item), ..Label::default() });
                if label.is_some() {
                    self.make_room(style, &mut props);
                }
                flow.last = Paragraph { style, props, label, ..Paragraph::default() };
                self.look(flow.look, &mut flow);
                starts = false;
            }
            while let Some((_, look)) = looks.next_if(|look| look.0 as usize <= at) {
                self.look(*look, &mut flow);
            }
            if at >= len {
                break;
            }
            // Up to the next sign or look.
            let to = looks.peek().map_or(len, |look| (look.0 as usize).min(len));
            let letters = bytes[at..to].iter().take_while(|&&byte| byte >= b' ').count();
            if letters > 0 {
                self.letters_of(&bytes[at..at + letters], &mut flow)?;
                at += letters;
                continue;
            }
            let sign = bytes[at];
            if matches!(sign, RETURN | SECTION) {
                self.end(&mut flow)?;
                starts = true;
                if sign == SECTION {
                    // The text after it is that of the next section.
                    let is_known = text.sections.get(flow.done.len()).is_some();
                    match is_known {
                        true => flow.done.push(Vec::new()),
                        false => self.lose(What::Section, How::Dropped),
                    }
                }
            } else {
                while tokens.next_if(|token| (token.at as usize) < at).is_some() {}
                let token = tokens.next_if(|token| token.at as usize == at);
                self.sign(sign, token, &mut flow, depth)?;
            }
            at += 1;
        }
        self.end(&mut flow)?;
        for (_, blocks) in objects {
            flow.done.last_mut().into_iter().for_each(|done| done.extend_from_slice(&blocks));
        }
        Ok(flow.done)
    }

    /// What is before a paragraph hangs to the left of its text, as far as there is room.
    fn make_room(&self, style: Option<StyleId>, props: &mut ParaProps) {
        let full = self.document.paras_at(props, style);
        let [left, first] = [full.left, full.first_line].map(Option::unwrap_or_default);
        if first >= Length::ZERO {
            props.first_line = Some(first - LABEL_ROOM.min(left + first).max(Length::ZERO));
        }
    }

    /// Takes the look of what comes next.
    fn look(&mut self, look: Look, flow: &mut Flow) {
        flow.look = look;
        flow.letters = self.letters(look.font);
        flow.chars = self.chars(look, flow.last.style);
    }

    /// Ends a paragraph.
    fn end(&mut self, flow: &mut Flow) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>())?;
        flow.last.mark = flow.chars.clone();
        let mut last = std::mem::take(&mut flow.last);
        if let Some(label) = &mut last.label {
            self.show(label, &last.mark, &mut flow.numbering)?;
        }
        // One that had only what comes after it has no place of its own.
        let is_empty = last.inlines.is_empty() && last.label.is_none();
        if let Some(done) = flow.done.last_mut() {
            if !(is_empty && matches!(flow.after.last(), Some(Block::Paragraph(_)))) {
                done.push(Block::Paragraph(last));
            }
            done.append(&mut flow.after);
        }
        self.paragraph += 1;
        Ok(())
    }

    /// Adds letters of the look that holds.
    fn letters_of(&mut self, bytes: &[u8], flow: &mut Flow) -> Result<(), Error> {
        self.budget.memory(bytes.len())?;
        let text = match flow.letters {
            Letters::Roman | Letters::Chicago => charset::mac_roman_text(bytes),
            Letters::Page(page) => {
                let text = charset::mac_text(page, bytes).into_owned();
                if text.contains(charset::UNKNOWN) {
                    self.lose(What::Character, How::Replaced);
                }
                text
            }
            Letters::Signs => {
                let sign = |&byte: &u8| match byte {
                    b' ' => ' ',
                    _ => char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN),
                };
                bytes.iter().map(sign).collect()
            }
        };
        self.add_text(text, flow)
    }

    fn add_text(&mut self, text: String, flow: &mut Flow) -> Result<(), Error> {
        if let Some(Inline { props, kind: InlineKind::Text(last), .. }) = flow.last.inlines.last_mut()
            && *props == flow.chars
        {
            last.push_str(&text);
            return Ok(());
        }
        self.inline(InlineKind::Text(text), flow)
    }

    fn inline(&mut self, kind: InlineKind, flow: &mut Flow) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        flow.last.inlines.push(Inline { props: flow.chars.clone(), ..Inline::new(kind) });
        Ok(())
    }

    fn field(&mut self, kind: FieldKind, flow: &mut Flow) -> Result<(), Error> {
        self.inline(InlineKind::Field(Field { kind, result: Vec::new() }), flow)
    }

    /// Adds what a sign stands for.
    fn sign(&mut self, sign: u8, token: Option<&Token>, flow: &mut Flow, depth: usize) -> Result<(), Error> {
        let set = token.and_then(|token| u16::try_from(token.set).ok());
        match sign {
            TAB => self.inline(InlineKind::Tab, flow),
            LINE => self.inline(InlineKind::LineBreak, flow),
            PAGE_BREAK => self.inline(InlineKind::Break(Break::Page), flow),
            // In one column the next one is on the next page.
            COLUMN_BREAK => self.inline(InlineKind::Break(Break::Column), flow),
            HYPHEN => self.add_text("\u{ad}".to_owned(), flow),
            DATE => self.field(FieldKind::Date, flow),
            TIME => self.field(FieldKind::Time, flow),
            NOTE_NUMBER => self.inline(InlineKind::NoteNumber, flow),
            NUMBER => {
                let token = token.filter(|token| token.kind == IS_NUMBER).copied().unwrap_or_default();
                if token.form != 0 {
                    self.lose(What::Field, How::Approximated);
                }
                let kind = match token.set >> 16 {
                    1 => FieldKind::SectionNumber,
                    2 => FieldKind::Word("SECTIONPAGES".to_owned()),
                    3 => FieldKind::PageCount,
                    _ => FieldKind::PageNumber,
                };
                self.field(kind, flow)
            }
            NOTE => {
                let set = set.filter(|_| token.is_some_and(|token| token.kind == IS_NOTE));
                let content = set.and_then(|set| Some((set, self.sets.get(&set).copied()?)));
                let Some((_, Content::Text(text))) = content.filter(|(set, _)| self.shown.insert(*set))
                else {
                    self.lose(What::Note, How::Dropped);
                    return Ok(());
                };
                self.budget.memory(size_of::<Note>())?;
                let blocks = self.flow(text, depth + 1)?;
                let id = NoteId(self.document.notes.len() as u32);
                self.document.notes.push(Note { kind: NoteKind::Footnote, mark: None, blocks });
                self.inline(InlineKind::Note(id), flow)
            }
            FRAME => {
                let set = set.filter(|_| token.is_some_and(|token| token.kind == IS_FRAME));
                let Some(set) = set else {
                    self.lose(What::Object, How::Dropped);
                    return Ok(());
                };
                for object in self.objects_of(set, depth + 1)? {
                    match object {
                        Object::Picture(picture) => self.inline(InlineKind::Picture(picture), flow)?,
                        Object::Blocks(mut blocks) => {
                            self.lose(What::Object, How::Approximated);
                            flow.after.append(&mut blocks);
                        }
                    }
                }
                Ok(())
            }
            // Signs for keys, in the font of the menus.
            0x11..=0x14 if flow.letters == Letters::Chicago => {
                self.add_text(mac_font::CHICAGO_SIGNS[usize::from(sign - 0x11)].to_string(), flow)
            }
            _ => {
                self.lose(What::Character, How::Dropped);
                Ok(())
            }
        }
    }
}
