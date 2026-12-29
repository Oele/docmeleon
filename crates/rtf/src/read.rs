//! From an RTF file to a document.

mod list;
mod math;
mod picture;
mod properties;
mod sheet;
mod story;

use std::collections::BTreeMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_packing::{charset, language};
use docmeleon_text::{
    Bands, Block, Bookmark, Break, CharProps, Document, FieldKind, Formula, InlineKind, Note, NoteId,
    NoteKind, NoteNumbers, NumberKind, NumbersAgain, Own, ParaProps, StyleId,
};
use docmeleon_word::read::room;

use crate::kept::{self, EAST, Kept, PLAIN};
use crate::{File, Kind, NAME, numbers};
use list::Lists;
pub(crate) use list::is_same_label;
pub(crate) use picture::DESCRIPTION;
use picture::PictureBuild;
use properties::{Chars, Edge, Fonts, OldNumber, Para, SectionProps};
use sheet::{Entry, Flat, Font};
use story::{Frame, Story};

/// Reads the document in a file, and says what of the file is not in it.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut reader = Reader::new(limits);
    for token in &file.tokens {
        reader.token(token.kind())?;
        reader.at += token.bytes().len() as u64;
        if reader.is_done {
            break;
        }
    }
    reader.finish()
}

/// Where the text of a group goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dest {
    /// In the text of the document, or of a part of it.
    Text,
    /// Nowhere, and neither what groups in it have.
    Skip,
    Fonts,
    /// The name of a font that can take the place of another.
    OtherFont,
    Colors,
    Styles,
    /// A style in the style sheet: what is not formatting is its name.
    Style,
    /// What the document says where nothing is said.
    Defaults,
    Info,
    InfoText(InfoText),
    Generator,
    Picture,
    /// The properties of a picture: the name of one, and what it is.
    PictureProps,
    PropName,
    PropValue,
    /// The name of a place in the text.
    Bookmark,
    /// The tables of lists, a level in them, and what that shows.
    Lists,
    Level,
    LevelText,
    /// What stands before a paragraph, as files without lists say it, and the text of that.
    OldNumber,
    OldText,
    /// A field, of which the groups count.
    Field,
    Instruction,
    /// The same text twice, for old programs and in Unicode.
    Upr,
    /// A drawing or an object: only a picture, a text or a result in it counts.
    Object,
    /// The properties of a row of a table in a table.
    RowProps,
    /// A paragraph of formulas, of which the groups count.
    Formulas,
    Math,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InfoText {
    Title,
    Subject,
    Author,
    Keywords,
    Comment,
}

/// What has to be done when a group ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Nothing,
    Font,
    OtherFont,
    Style,
    DefaultChars,
    DefaultParas,
    Generator,
    Picture,
    Field,
    Result,
    Note(NoteId),
    Band {
        is_footer: bool,
        pages: Pages,
    },
    TextBox,
    Math,
    /// The name of a place that starts here, or ends.
    Bookmark {
        is_end: bool,
    },
    /// A level of a list.
    Level,
    /// The number or dot of an item of a list. If it is no label, but a part of the text, nothing happens. Its text can have
    /// a fault in both.
    Label,
    ListNumber,
    OldNumber,
}

/// The pages a header or footer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pages {
    Other,
    First,
    Even,
}

/// What a group has, and gets back when a group in it ends.
#[derive(Clone, Debug)]
struct State {
    dest: Dest,
    end: End,
    chars: Chars,
    fonts: Fonts,
    para: Para,
    /// How much text it has put in the paragraph since its start or that of the last group in it.
    typed: usize,
    /// How many characters after a `\u` stand for it in programs without Unicode.
    fallback: usize,
}

/// A section while it is read.
struct RawSection {
    props: SectionProps,
    headers: Bands,
    footers: Bands,
    blocks: Vec<Block>,
}

struct Reader {
    budget: Budget,
    losses: Losses,
    /// How far in the file.
    at: u64,
    is_done: bool,
    state: State,
    stack: Vec<State>,
    /// The last token was `\*`.
    starred: bool,
    /// Characters still to skip after a `\u`, and the first half of one that takes two.
    skip: usize,
    half: Option<u16>,
    /// Text that is not decoded yet: a character may take two bytes.
    bytes: Vec<u8>,
    page: u16,
    generator: String,
    default_font: Option<i32>,
    /// The default font for letters of East Asia.
    east_font: Option<i32>,
    default_language: Option<Arc<str>>,
    said_chars: CharProps,
    said_paras: ParaProps,
    fonts: BTreeMap<i32, Font>,
    is_theme_font: bool,
    /// The font being defined, and its name so far.
    font: Option<i32>,
    name: String,
    /// That of a font that can take its place.
    other_name: String,
    /// The name of a place in the text, so far.
    bookmark: String,
    /// What is said of a number of a file without lists, so far.
    old_number: OldNumber,
    colors: Vec<Color>,
    color: [Option<u8>; 3],
    entries: Vec<Entry>,
    /// The styles as the file has them, once they are needed.
    flat: Option<Flat>,
    stories: Vec<Story>,
    document: Document,
    picture: Option<PictureBuild>,
    edge: Edge,
    /// The last thing in the file was the start of a group.
    is_opened: bool,
    lists: Lists,
    /// The formula that is read, and the parts of it that are open.
    math: Vec<Formula>,
    math_chars: Option<Chars>,
    /// The paragraph of formulas has the text of one already.
    has_formula: bool,
    /// The line of that edge is a thick one.
    is_thick: bool,
    widow_control: bool,
    /// Options for the layout and the like, and whether a space follows a space, which one of them is about.
    options: Kept,
    /// The program parts words by itself.
    has_hyphens: bool,
    /// The document says what the numbers of its endnotes look like.
    has_endnote_kind: bool,
    /// The notes that have no number, and how much text the group has that each is in, before it.
    typed_marks: Vec<(NoteId, usize)>,
    /// A section numbers its footnotes in its own way.
    has_own_numbers: bool,
    /// How many footnotes with a number have ended.
    footnotes: u32,
    has_spaces: bool,
    first_page: Option<u32>,
    /// The pages of the document, and of the present section.
    pages: SectionProps,
    section: SectionProps,
    headers: Bands,
    footers: Bands,
    sections: Vec<RawSection>,
}

impl Reader {
    fn new(limits: &Limits) -> Reader {
        let state = State {
            dest: Dest::Text,
            end: End::Nothing,
            chars: Chars::default(),
            fonts: Fonts::default(),
            para: Para::default(),
            typed: 0,
            fallback: 1,
        };
        Reader {
            budget: Budget::new(limits),
            losses: Losses::new(),
            at: 0,
            is_done: false,
            state,
            stack: Vec::new(),
            starred: false,
            skip: 0,
            half: None,
            bytes: Vec::new(),
            page: charset::WINDOWS_WEST,
            generator: String::new(),
            default_font: None,
            east_font: None,
            default_language: None,
            said_chars: CharProps::default(),
            said_paras: ParaProps::default(),
            fonts: BTreeMap::new(),
            is_theme_font: false,
            font: None,
            name: String::new(),
            other_name: String::new(),
            bookmark: String::new(),
            old_number: OldNumber::default(),
            colors: Vec::new(),
            color: [None; 3],
            entries: Vec::new(),
            flat: None,
            stories: vec![Story::default()],
            // What a file says that does not say it.
            document: Document { default_tab: Some(Length::twips(720)), ..Document::default() },
            picture: None,
            edge: Edge::None,
            is_opened: false,
            lists: Lists::default(),
            math: Vec::new(),
            math_chars: None,
            has_formula: false,
            is_thick: false,
            widow_control: false,
            options: Kept::default(),
            has_hyphens: false,
            has_endnote_kind: false,
            typed_marks: Vec::new(),
            has_own_numbers: false,
            footnotes: 0,
            has_spaces: false,
            first_page: None,
            pages: SectionProps::default(),
            section: SectionProps::default(),
            headers: Bands::default(),
            footers: Bands::default(),
            sections: Vec::new(),
        }
    }

    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.at));
    }

    fn story(&mut self) -> &mut Story {
        self.stories.last_mut().expect("the main text stays")
    }

    fn token(&mut self, kind: Kind<'_>) -> Result<(), Error> {
        self.budget.work(1)?;
        match kind {
            Kind::Nothing => return Ok(()),
            Kind::Text(text) => return self.text(text),
            Kind::Hex(b) => return self.text(&[b]),
            _ => self.flush()?,
        }
        if self.skip > 0 && !matches!(kind, Kind::Open | Kind::Close) {
            self.skip -= 1;
            return Ok(());
        }
        let starred = std::mem::take(&mut self.starred);
        match kind {
            Kind::Open => self.open(),
            Kind::Close => self.close(),
            _ if self.stack.is_empty() || self.state.dest == Dest::Skip => Ok(()),
            Kind::Word(name, n) => self.word(name, n, starred),
            Kind::Symbol(b) => self.symbol(b),
            Kind::Binary(data) => match &mut self.picture {
                Some(picture) if self.state.dest == Dest::Picture => {
                    self.budget.memory(data.len())?;
                    picture.data.extend_from_slice(data);
                    Ok(())
                }
                _ => Ok(()),
            },
            Kind::Nothing | Kind::Text(_) | Kind::Hex(_) => Ok(()),
        }
    }

    // Groups.

    fn open(&mut self) -> Result<(), Error> {
        self.skip = 0;
        self.budget.depth(self.stack.len() + 1)?;
        self.stack.push(self.state.clone());
        self.state.end = End::Nothing;
        self.state.typed = 0;
        self.is_opened = true;
        match self.state.dest {
            Dest::Fonts => self.state.end = End::Font,
            Dest::Styles => {
                (self.state.dest, self.state.end) = (Dest::Style, End::Style);
                (self.state.chars, self.state.para) = (Chars::default(), Para::default());
                self.budget.memory(size_of::<Entry>())?;
                self.entries.push(Entry::default());
            }
            _ => {}
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), Error> {
        self.skip = 0;
        match self.state.end {
            End::Nothing | End::ListNumber => {}
            End::Font => self.end_font(),
            End::OtherFont => self.end_other_font(),
            End::Style => self.end_style(),
            End::DefaultChars => self.said_chars = self.state.chars.props.clone(),
            End::DefaultParas => self.said_paras = self.state.para.props(),
            End::Generator => self.generator.make_ascii_lowercase(),
            End::Picture => self.end_picture()?,
            End::Field => self.end_field()?,
            End::Result => {
                self.settle_reference()?;
                self.end_result();
            }
            End::Note(id) => {
                // In a note `\par` stands between paragraphs, not after each: programs show an empty one after it.
                if !self.story().has_just_ended_table() {
                    self.end_paragraph(None)?;
                }
                let mut blocks = self.end_story()?;
                self.settle_mark(id, &mut blocks);
                let note = &mut self.document.notes[id.0 as usize];
                note.blocks = blocks;
                // Programs do not count one with a mark of its own.
                self.footnotes += u32::from(note.kind == NoteKind::Footnote && note.mark.is_none());
            }
            End::Band { is_footer, pages } => {
                let blocks = self.end_story()?;
                let bands = if is_footer { &mut self.footers } else { &mut self.headers };
                let band = match pages {
                    Pages::Other => &mut bands.other,
                    Pages::First => &mut bands.first,
                    Pages::Even => &mut bands.even,
                };
                // Some files have two of a kind. LibreOffice shows the first; here it is the first that has text.
                let has_text = |blocks: &Vec<Block>| !blocks.iter().all(story::is_blank);
                if !band.as_ref().is_some_and(has_text) {
                    *band = Some(blocks);
                } else if has_text(&blocks) {
                    self.lose(What::Section, How::Dropped);
                }
            }
            End::TextBox => {
                let blocks = self.end_story()?;
                self.story().after.extend(blocks);
            }
            End::Math => self.end_math()?,
            End::Level => self.end_level()?,
            End::Label => {
                self.settle_reference()?;
                self.story().end_label();
            }
            End::OldNumber => {
                if let Some(around) = self.stack.last_mut() {
                    around.para.number = Some(std::mem::take(&mut self.old_number).into());
                }
            }
            End::Bookmark { is_end } => self.end_bookmark(is_end)?,
        }
        match self.stack.pop() {
            Some(state) if !self.stack.is_empty() => self.state = State { typed: 0, ..state },
            // Whatever follows is no part of the document.
            _ => self.is_done = true,
        }
        Ok(())
    }

    /// The text of this group is a part of the document by itself, which starts without any formatting.
    fn start_story(&mut self, end: End) -> Result<(), Error> {
        self.budget.memory(size_of::<Story>())?;
        self.stories.push(Story::default());
        (self.state.dest, self.state.end) = (Dest::Text, end);
        (self.state.chars, self.state.para) = (Chars::default(), Para::default());
        Ok(())
    }

    fn end_story(&mut self) -> Result<Vec<Block>, Error> {
        if self.story().has_text() {
            self.end_paragraph(None)?;
        }
        self.enter(0)?;
        // A table may have come to nothing.
        if self.story().is_empty() {
            self.end_paragraph(Some(0))?;
        }
        self.story().settle_bookmarks();
        Ok(self.stories.pop().map(|story| story.blocks).unwrap_or_default())
    }

    // Text.

    fn text(&mut self, text: &[u8]) -> Result<(), Error> {
        self.starred = false;
        let skipped = self.skip.min(text.len());
        self.skip -= skipped;
        let mut text = &text[skipped..];
        // Some program has written `\tab` here as a tab and the letters `ab`.
        if matches!(self.state.end, End::Label | End::ListNumber) && text.ends_with(b"\tab") {
            text = &text[..text.len() - 2];
        }
        if text.is_empty() || self.stack.is_empty() {
            return Ok(());
        }
        self.budget.work(text.len())?;
        match self.state.dest {
            Dest::Skip
            | Dest::Field
            | Dest::Upr
            | Dest::Object
            | Dest::RowProps
            | Dest::Info
            | Dest::Styles
            | Dest::Defaults => {}
            Dest::Picture => {
                self.budget.memory(text.len() / 2 + 1)?;
                self.picture.iter_mut().for_each(|picture| picture.digits(text));
            }
            _ => {
                // Once as bytes and once as text, which may take three times as much.
                self.budget.memory(4 * text.len())?;
                self.bytes.extend_from_slice(text);
            }
        }
        Ok(())
    }

    /// Decodes the text that waits for it.
    fn flush(&mut self) -> Result<(), Error> {
        if self.bytes.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.bytes);
        let number = match self.state.dest {
            Dest::Fonts | Dest::OtherFont => self.font,
            Dest::Text | Dest::Math | Dest::OldText => self.state.chars.font.or(self.default_font),
            // Names are in the document's own set, whatever font is spoken of.
            _ => None,
        };
        let font = number.and_then(|n| self.fonts.get(&n));
        // Only a font of signs knows what these codes show.
        let sign = |&b: &u8| match b {
            0x21.. => char::from_u32(0xf000 + u32::from(b)).unwrap_or(charset::UNKNOWN),
            b => char::from(b),
        };
        let signs = || bytes.iter().map(sign).collect::<String>();
        if matches!(self.state.dest, Dest::Text | Dest::OldText) && font.is_some_and(|font| font.has_signs) {
            return self.put(&signs());
        }
        let page = font.and_then(|font| font.page).unwrap_or(self.page);
        let text = charset::decode(page, &bytes);
        if self.state.dest == Dest::LevelText {
            // The font of a level comes after its text.
            self.lists.put_text(&text, &signs());
            return Ok(());
        }
        for _ in 0..text.matches(charset::UNKNOWN).count() {
            self.lose(What::Character, How::Replaced);
        }
        self.put(&text)
    }

    /// Puts characters where the text of the group goes.
    fn put(&mut self, text: &str) -> Result<(), Error> {
        if self.half.take().is_some() {
            self.lose(What::Character, How::Replaced);
            self.put(charset::UNKNOWN.encode_utf8(&mut [0; 4]))?;
        }
        match self.state.dest {
            Dest::Text => return self.put_text(text),
            Dest::Math => return self.put_math(text),
            Dest::Fonts => {
                for c in text.chars() {
                    if c == ';' { self.end_font() } else { self.name.push(c) }
                }
            }
            Dest::OtherFont => self.other_name.push_str(text),
            Dest::Colors => {
                for _ in text.matches(';') {
                    self.end_color()?;
                }
            }
            Dest::Style => {
                if let Some(entry) = self.entries.last_mut().filter(|entry| !entry.is_named) {
                    let (name, end) = text.split_once(';').map_or((text, false), |(name, _)| (name, true));
                    entry.name.push_str(name);
                    entry.is_named = end;
                }
            }
            Dest::InfoText(which) => {
                let place = self.info_text(which);
                // Lines end as in Windows, with two characters.
                let is_text = |c: &char| !c.is_control() || *c == '\n';
                place.get_or_insert_default().extend(text.chars().filter(is_text));
            }
            Dest::Generator => self.generator.push_str(text),
            Dest::OldText => {
                self.old_number.font = self.state.chars.font;
                self.old_number.text.extend(text.chars().filter(|c| !c.is_control()));
            }
            Dest::LevelText => self.lists.put_text(text, text),
            Dest::Bookmark => self.bookmark.extend(text.chars().filter(|c| !c.is_control())),
            Dest::PropName | Dest::PropValue => {
                let is_name = self.state.dest == Dest::PropName;
                self.picture.iter_mut().for_each(|picture| picture.prop(is_name, text));
            }
            Dest::Instruction => {
                let story = self.stories.last_mut().expect("the main text stays");
                if let Some(frame) = story.frames.last_mut() {
                    frame.instruction.push_str(text);
                    if frame.looks.is_none() && !text.trim().is_empty() {
                        frame.looks = Some(self.state.chars.clone());
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn info_text(&mut self, which: InfoText) -> &mut Option<String> {
        let info = &mut self.document.info;
        match which {
            InfoText::Title => &mut info.title,
            InfoText::Subject => &mut info.subject,
            InfoText::Author => &mut info.author,
            InfoText::Keywords => &mut info.keywords,
            InfoText::Comment => &mut info.comment,
        }
    }

    fn put_text(&mut self, text: &str) -> Result<(), Error> {
        if self.state.chars.is_deleted {
            self.lose(What::Revision, How::Dropped);
            return Ok(());
        }
        for (i, part) in
            text.split(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')).enumerate()
        {
            if i > 0 {
                // Which character it was that parts them.
                let at = part.as_ptr() as usize - text.as_ptr() as usize;
                match text[..at].chars().next_back() {
                    Some('\t') => self.put_inline(InlineKind::Tab)?,
                    Some('\u{2028}' | '\u{2029}') => self.put_inline(InlineKind::LineBreak)?,
                    _ => self.lose(What::Character, How::Dropped),
                }
            }
            if !part.is_empty() {
                self.has_spaces |= part.contains("  ");
                self.settle_reference()?;
                let chars = self.chars_of(part);
                let story = self.stories.last_mut().expect("the main text stays");
                self.budget.memory(story.put_text(part, &chars))?;
                self.state.typed += part.len();
            }
        }
        Ok(())
    }

    fn put_inline(&mut self, kind: InlineKind) -> Result<(), Error> {
        self.settle_reference()?;
        self.state.typed = 0;
        let chars = self.chars_of("");
        self.budget.memory(self.stories.last_mut().expect("the main text stays").put(kind, chars))
    }

    /// A `\chftn` that no note follows is the number of the note that the text is in.
    fn settle_reference(&mut self) -> Result<(), Error> {
        match self.story().reference.take() {
            Some(chars) => {
                let story = self.stories.last_mut().expect("the main text stays");
                self.budget.memory(story.put(InlineKind::NoteNumber, chars))
            }
            None => Ok(()),
        }
    }

    /// A unit of UTF-16, or a whole character of a program that did not know better.
    fn unit(&mut self, n: i32) -> Result<(), Error> {
        self.skip = self.state.fallback;
        if let Some(c) = u32::try_from(n).ok().filter(|&n| n > 0xffff).and_then(char::from_u32) {
            return self.put(c.encode_utf8(&mut [0; 4]));
        }
        let unit = (n & 0xffff) as u16;
        let c = match (self.half, unit) {
            (None, 0xd800..=0xdbff) => {
                self.half = Some(unit);
                return Ok(());
            }
            (Some(half), 0xdc00..=0xdfff) => {
                self.half = None;
                char::decode_utf16([half, unit]).next().and_then(Result::ok)
            }
            _ => char::from_u32(u32::from(unit)),
        };
        if c.is_none() {
            self.lose(What::Character, How::Replaced);
        }
        self.put(c.unwrap_or(charset::UNKNOWN).encode_utf8(&mut [0; 4]))
    }

    fn symbol(&mut self, b: u8) -> Result<(), Error> {
        match b {
            b'*' => self.starred = true,
            b'~' => return self.put("\u{a0}"),
            b'-' => return self.put("\u{ad}"),
            b'_' => return self.put("\u{2011}"),
            b'{' => return self.put("{"),
            b'}' => return self.put("}"),
            b'\\' => return self.put("\\"),
            b'\t' => return self.word("tab", None, false),
            b'\r' | b'\n' => return self.word("par", None, false),
            // A subentry of an index, and the start of a formula.
            b':' | b'|' => {}
            _ => self.lose(What::Damage, How::Dropped),
        }
        Ok(())
    }

    // Control words.

    fn word(&mut self, name: &str, n: Option<i32>, starred: bool) -> Result<(), Error> {
        let is_first = std::mem::take(&mut self.is_opened);
        if self.state.dest == Dest::Math && self.math_word(name, is_first)? {
            return Ok(());
        }
        if self.destination(name, starred)? {
            return Ok(());
        }
        let dest = self.state.dest;
        let has_text = matches!(
            dest,
            Dest::Text
                | Dest::Style
                | Dest::Defaults
                | Dest::Instruction
                | Dest::Math
                | Dest::Level
                | Dest::OldText
        );
        match dest {
            Dest::Fonts => self.font_word(name, n),
            Dest::Colors => self.color_word(name, n),
            Dest::Picture => {
                self.picture.iter_mut().for_each(|picture| picture.word(name, n));
            }
            Dest::Style if self.style_word(name, n, starred) => return Ok(()),
            Dest::Lists | Dest::Level => self.list_word(name, n, dest == Dest::Level),
            Dest::OldNumber => self.old_number.word(name, n),
            _ => {}
        }
        if matches!(dest, Dest::Text | Dest::RowProps) && self.table_word(name, n)? {
            return Ok(());
        }
        if has_text && (self.char_word(name, n) || self.para_word(name, n)?) {
            return Ok(());
        }
        if dest == Dest::Text && (self.text_word(name, n)? || self.page_word(name, n)?) {
            return Ok(());
        }
        // Characters, which any text can have.
        let text = match name {
            "u" => return self.unit(n.unwrap_or(0)),
            "uc" => {
                self.state.fallback = usize::try_from(n.unwrap_or(1)).unwrap_or(0);
                return Ok(());
            }
            "emdash" => "—",
            "endash" => "–",
            "bullet" => "•",
            "lquote" => "‘",
            "rquote" => "’",
            "ldblquote" => "“",
            "rdblquote" => "”",
            "emspace" => "\u{2003}",
            "enspace" => "\u{2002}",
            "qmspace" => "\u{2005}",
            "ltrmark" => "\u{200e}",
            "rtlmark" => "\u{200f}",
            "zwj" => "\u{200d}",
            "zwnj" => "\u{200c}",
            "zwbo" => "\u{200b}",
            "zwnbo" => "\u{2060}",
            "tab" => "\t",
            _ => return self.document_word(name, n),
        };
        self.put(text)
    }

    /// Words that say where the text of their group goes. Whether it was one.
    fn destination(&mut self, name: &str, starred: bool) -> Result<bool, Error> {
        let dest = self.state.dest;
        let is_text = matches!(dest, Dest::Text);
        // In a damaged file a group may begin as one thing and go on as another. It ends as what it began as.
        if matches!(self.state.end, End::Note(_) | End::Band { .. } | End::TextBox | End::Result) {
            let is_band = matches!(
                name.strip_prefix("header").or_else(|| name.strip_prefix("footer")),
                Some("" | "l" | "r" | "f")
            );
            if is_band || matches!(name, "footnote" | "shptxt" | "dptxbxtext" | "moMath") {
                self.lose(What::Damage, How::Approximated);
                return Ok(true);
            }
            let has_end =
                matches!(name, "field" | "fldrslt" | "pict" | "fonttbl" | "falt" | "defchp" | "defpap")
                    || matches!(name, "generator" | "bkmkstart" | "bkmkend" | "listlevel" | "pn");
            if has_end {
                self.lose(What::Damage, How::Dropped);
                self.state.dest = Dest::Skip;
                return Ok(true);
            }
        }
        let (to, end) = match name {
            "fonttbl" => (Dest::Fonts, End::Font),
            "falt" if dest == Dest::Fonts => (Dest::OtherFont, End::OtherFont),
            "colortbl" => (Dest::Colors, End::Nothing),
            "stylesheet" => (Dest::Styles, End::Nothing),
            "defchp" | "defpap" => {
                (self.state.chars, self.state.para) = (Chars::default(), Para::default());
                (Dest::Defaults, if name == "defchp" { End::DefaultChars } else { End::DefaultParas })
            }
            "generator" => (Dest::Generator, End::Generator),
            "info" => (Dest::Info, End::Nothing),
            "title" if dest == Dest::Info => (Dest::InfoText(InfoText::Title), End::Nothing),
            "subject" if dest == Dest::Info => (Dest::InfoText(InfoText::Subject), End::Nothing),
            "author" if dest == Dest::Info => (Dest::InfoText(InfoText::Author), End::Nothing),
            "keywords" if dest == Dest::Info => (Dest::InfoText(InfoText::Keywords), End::Nothing),
            "doccomm" if dest == Dest::Info => (Dest::InfoText(InfoText::Comment), End::Nothing),
            "upr" => (Dest::Upr, End::Nothing),
            // Where the text would go without the group around it.
            "ud" => {
                let around = self.stack.iter().rev().map(|state| state.dest).find(|&dest| dest != Dest::Upr);
                (around.unwrap_or(Dest::Skip), End::Nothing)
            }
            _ if dest == Dest::Upr => (Dest::Skip, End::Nothing),
            "pict" if matches!(dest, Dest::Text | Dest::Object) => {
                self.picture = Some(PictureBuild::default());
                (Dest::Picture, End::Picture)
            }
            "shppict" => return Ok(true),
            "shp" | "shpgrp" | "do" | "object" if is_text => {
                self.lose(What::Object, How::Replaced);
                (Dest::Object, End::Nothing)
            }
            "shp" | "shpgrp" | "shpinst" | "sp" | "sv" if dest == Dest::Object => return Ok(true),
            "result" if dest == Dest::Object => (Dest::Text, End::Nothing),
            "shptxt" | "dptxbxtext" if dest == Dest::Object => {
                self.start_story(End::TextBox)?;
                return Ok(true);
            }
            "field" if is_text => {
                self.settle_reference()?;
                self.budget.memory(size_of::<Frame>())?;
                self.story().frames.push(Frame::default());
                (Dest::Field, End::Field)
            }
            "field" => {
                self.lose(What::Field, How::Dropped);
                (Dest::Skip, End::Nothing)
            }
            "fldinst" if dest == Dest::Field => (Dest::Instruction, End::Nothing),
            "fldrslt" if dest == Dest::Field => {
                self.start_result();
                (Dest::Text, End::Result)
            }
            "footnote" if is_text => {
                self.start_note()?;
                return Ok(true);
            }
            "header" | "headerr" | "headerl" | "headerf" | "footer" | "footerr" | "footerl" | "footerf"
                if is_text =>
            {
                let pages = match name.as_bytes()[6..] {
                    [b'f'] => Pages::First,
                    [b'l'] => Pages::Even,
                    _ => Pages::Other,
                };
                self.start_story(End::Band { is_footer: name.starts_with('f'), pages })?;
                return Ok(true);
            }
            // A formula, and pictures of it for programs that know no formulas.
            "mmath" if is_text => return Ok(true),
            "mmathPict" if is_text => (Dest::Skip, End::Nothing),
            "moMathPara" if is_text => {
                self.has_formula = false;
                (Dest::Formulas, End::Nothing)
            }
            "moMath" if is_text || dest == Dest::Formulas => {
                self.start_formula(dest == Dest::Formulas)?;
                return Ok(true);
            }
            "nesttableprops" => (Dest::RowProps, End::Nothing),
            "listtext" | "pntext" if is_text => {
                if self.state.end == End::Nothing {
                    // Behind other text it is a part of that.
                    let is_label = self.story().start_label();
                    if is_label && name == "pntext" {
                        self.story().bare_label = Some(self.state.chars.clone());
                    }
                    self.state.end = if is_label { End::Label } else { End::ListNumber };
                }
                if self.state.end != End::Label {
                    self.lose(What::List, How::Replaced);
                }
                return Ok(true);
            }
            "pn" if is_text => {
                self.old_number = OldNumber::default();
                (Dest::OldNumber, End::OldNumber)
            }
            "pntxta" | "pntxtb" if dest == Dest::OldNumber => {
                self.state.chars = Chars::default();
                self.state.chars.font = self.old_number.font;
                (Dest::OldText, End::Nothing)
            }
            "listtable" | "listoverridetable" if is_text => {
                self.lists.start_table(name == "listoverridetable");
                (Dest::Lists, End::Nothing)
            }
            "leveltext" if dest == Dest::Level => (Dest::LevelText, End::Nothing),
            _ if dest == Dest::Lists && self.lists.start(name) => {
                if name != "listlevel" {
                    return Ok(true);
                }
                (self.state.chars, self.state.para) = (Chars::default(), Para::default());
                self.state.fonts = Fonts::default();
                (Dest::Level, End::Level)
            }
            // It may be in the instruction of a field.
            "bkmkstart" | "bkmkend" if matches!(dest, Dest::Text | Dest::Field | Dest::Instruction) => {
                self.bookmark.clear();
                (Dest::Bookmark, End::Bookmark { is_end: name == "bkmkend" })
            }
            "picprop" if dest == Dest::Picture => (Dest::PictureProps, End::Nothing),
            "sp" if dest == Dest::PictureProps => return Ok(true),
            "sn" | "sv" if dest == Dest::PictureProps => {
                self.picture.iter_mut().for_each(|picture| picture.start_prop(name == "sn"));
                (if name == "sn" { Dest::PropName } else { Dest::PropValue }, End::Nothing)
            }
            "annotation" => {
                self.lose(What::Comment, How::Dropped);
                (Dest::Skip, End::Nothing)
            }
            // What says the same as something else that is read, or says nothing of the document.
            "nonshppict" | "nonesttables" | "shprslt" | "bkmkstart" | "bkmkend" | "atnid" | "atnauthor"
            | "atnref" | "atndate" | "atntime" | "atnicn" | "atrfstart" | "atrfend" | "falt" | "fontemb"
            | "fontfile" | "fname" | "panose" | "pn" | "pnseclvl" | "listtable" | "listoverridetable"
            | "listname" | "liststylename" | "listpicture" | "leveltext" | "levelnumbers" | "rsidtbl"
            | "revtbl" | "filetbl" | "latentstyles" | "themedata" | "colorschememapping" | "datastore"
            | "xmlnstbl" | "mmathPr" | "wgrffmtfilter" | "pgdsctbl" | "background" | "ftnsep" | "ftnsepc"
            | "ftncn" | "aftnsep" | "aftnsepc" | "aftncn" | "datafield" | "blipuid" | "picprop"
            | "keycode" | "userprops" | "operator" | "category" | "manager" | "company" | "hlinkbase"
            | "creatim" | "revtim" | "printim" | "buptim" | "txe" | "rxe" | "objdata" | "objclass"
            | "objname" | "objalias" | "objsect" | "oleclsid" => (Dest::Skip, End::Nothing),
            "xe" | "tc" | "tcn" => {
                self.lose(What::Field, How::Dropped);
                (Dest::Skip, End::Nothing)
            }
            // The star is for what a program may not know, and Word 6 to 97 puts it before these in the text as well.
            "cs" | "ts" | "ds"
                if starred && (is_text || matches!(dest, Dest::Style | Dest::Instruction | Dest::Math)) =>
            {
                return Ok(false);
            }
            _ if starred => {
                self.lose(What::Unknown, How::Dropped);
                (Dest::Skip, End::Nothing)
            }
            _ => return Ok(false),
        };
        if let Dest::InfoText(which) = to {
            // A file may say it twice: the last holds.
            *self.info_text(which) = None;
        }
        self.state.dest = to;
        // A group in the font table ends its font also if it is something else itself.
        if end != End::Nothing {
            self.state.end = end;
        }
        Ok(true)
    }

    /// Words that stand for something in the text.
    fn text_word(&mut self, name: &str, n: Option<i32>) -> Result<bool, Error> {
        if self.state.chars.is_deleted && matches!(name, "tab" | "line" | "page" | "column") {
            self.lose(What::Revision, How::Dropped);
            return Ok(true);
        }
        let field = |kind| InlineKind::Field(docmeleon_text::Field { kind, result: Vec::new() });
        let kind = match name {
            "par" => {
                self.end_paragraph(None)?;
                return Ok(true);
            }
            "sect" => {
                self.end_section()?;
                return Ok(true);
            }
            "tab" => InlineKind::Tab,
            "line" => InlineKind::LineBreak,
            // A `\line` follows it.
            "lbr" => return Ok(true),
            "page" => InlineKind::Break(Break::Page),
            "column" => InlineKind::Break(Break::Column),
            "chpgn" => field(FieldKind::PageNumber),
            "sectnum" => field(FieldKind::SectionNumber),
            "chdate" | "chdpl" | "chdpa" => field(FieldKind::Date),
            "chtime" => field(FieldKind::Time),
            "chftn" => {
                self.settle_reference()?;
                let chars = self.state.chars.clone();
                self.story().reference = Some(chars);
                return Ok(true);
            }
            "ftnalt" => {
                if let End::Note(id) = self.state.end {
                    self.document.notes[id.0 as usize].kind = NoteKind::Endnote;
                }
                return Ok(true);
            }
            "revised" if n != Some(0) => {
                self.lose(What::Revision, How::Approximated);
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.put_inline(kind)?;
        Ok(true)
    }

    fn start_note(&mut self) -> Result<(), Error> {
        let reference = self.story().reference.take();
        self.budget.memory(size_of::<Note>() + size_of::<Own>() + size_of::<NoteId>())?;
        let id = NoteId(self.document.notes.len() as u32);
        if reference.is_none() {
            let typed = self.stack.last().map_or(0, |around| around.typed);
            self.typed_marks.push((id, typed));
        }
        self.document.notes.push(Note::default());
        let chars = reference.unwrap_or_else(|| self.state.chars.clone());
        let story = self.stories.last_mut().expect("the main text stays");
        self.budget.memory(story.put(InlineKind::Note(id), chars))?;
        self.start_story(End::Note(id))
    }

    /// The mark of a note without a `\chftn` is the text before it. If that is the number that the note has anyway, and it
    /// stands in the note as well, both are taken for that number.
    fn settle_mark(&mut self, id: NoteId, blocks: &mut [Block]) {
        // Notes in it have been settled.
        let Some((_, typed)) = self.typed_marks.pop_if(|(typed, _)| *typed == id) else { return };
        let is_footnote = self.document.notes[id.0 as usize].kind == NoteKind::Footnote;
        let numbers = &self.document.footnotes;
        if is_footnote
            && !self.has_own_numbers
            && numbers.again == NumbersAgain::Never
            && !self.options.has_kind_of("ftnn")
        {
            let number = numbers.kind.show(numbers.start.saturating_add(self.footnotes), None);
            if !number.is_empty() && self.story().take_number(&number, blocks) {
                return;
            }
        }
        let mark = self.story().take_mark(typed, blocks);
        self.document.notes[id.0 as usize].mark = Some(mark.into());
    }

    fn end_bookmark(&mut self, is_end: bool) -> Result<(), Error> {
        let name: Arc<str> = std::mem::take(&mut self.bookmark).into();
        if name.is_empty() {
            return Ok(());
        }
        let bookmark = if is_end { Bookmark::End(name) } else { Bookmark::Start(name) };
        self.settle_reference()?;
        let story = self.stories.last_mut().expect("the main text stays");
        self.budget.memory(story.put(InlineKind::Bookmark(bookmark), Chars::default()))
    }

    /// A word about how all notes are numbered. Whether it was one.
    fn note_word(&mut self, name: &str, n: Option<i32>) -> bool {
        let (name, is_endnote) = match name.strip_prefix('a') {
            Some(name) => (name, true),
            None => (name, false),
        };
        let Some(word) = name.strip_prefix("ftn") else { return false };
        let numbers = if is_endnote { &mut self.document.endnotes } else { &mut self.document.footnotes };
        match word {
            "start" => numbers.start = n.and_then(|n| u32::try_from(n).ok()).unwrap_or(1),
            "rstcont" => numbers.again = NumbersAgain::Never,
            "restart" => numbers.again = NumbersAgain::Section,
            "rstpg" if !is_endnote => numbers.again = NumbersAgain::Page,
            _ => {
                let Some(kind) = word.strip_prefix('n').and_then(numbers::of_notes) else { return false };
                numbers.kind = kind;
                self.has_endnote_kind |= is_endnote;
                self.options.keep(&kept::DOCUMENT, if is_endnote { "aftnnar" } else { "ftnnar" }, None);
            }
        }
        true
    }

    /// Words that say something of the document as a whole.
    fn document_word(&mut self, name: &str, n: Option<i32>) -> Result<(), Error> {
        let number = n.unwrap_or(0);
        match name {
            "ansi" => self.page = charset::WINDOWS_WEST,
            "mac" => self.page = charset::MAC_ROMAN,
            "pc" => self.page = 437,
            "pca" => self.page = 850,
            "ansicpg" => match u16::try_from(number).ok().filter(|&page| charset::is_known(page)) {
                Some(page) => self.page = page,
                // Some programs write 0 where they mean none.
                None if number == 0 => {}
                None => self.lose(What::Character, How::Approximated),
            },
            "deff" => self.default_font = Some(number),
            "stshfdbch" => self.east_font = Some(number),
            "deflang" => {
                self.default_language = u16::try_from(number).ok().and_then(language::name).map(Arc::from);
            }
            "deftab" => self.document.default_tab = Some(Length::twips(number.into())),
            "facingp" => self.document.even_pages_differ = n != Some(0),
            "margmirror" => self.document.mirrored_margins = n != Some(0),
            "htmautsp" => self.document.shared_room = n != Some(0),
            "widowctrl" => self.widow_control = n != Some(0),
            // By the specification this is the same.
            "nofeaturethrottle" if number == 1 => {
                self.options.keep(&kept::DOCUMENT, "nouicompat", None);
            }
            // What a style or a paragraph says rests on it.
            "hyphauto" if self.flat.is_none() => self.has_hyphens = n != Some(0),
            "hyphauto" => {}
            _ if self.note_word(name, n) => {}
            // They say something by 0 as well.
            _ if n != Some(0) || matches!(name, "hyphcaps" | "hyphhotz") => {
                self.options.keep(&kept::DOCUMENT, name, n);
                // What is kept is instead of what the model has.
                if self.options.has_kind_of("ftnn") {
                    self.document.footnotes.kind = NumberKind::Decimal;
                }
                if self.options.has_kind_of("aftnn") {
                    self.document.endnotes.kind = NumberKind::Decimal;
                    self.has_endnote_kind = true;
                }
            }
            _ => {}
        }
        Ok(())
    }

    // The end.

    fn finish(mut self) -> Result<(Document, Losses), Error> {
        self.flush()?;
        while !self.is_done && !self.stack.is_empty() {
            if self.stack.len() == 1 {
                self.lose(What::Damage, How::Approximated);
            }
            self.close()?;
        }
        if self.story().has_text() {
            self.end_paragraph(None)?;
        }
        self.enter(0)?;
        if self.story().is_empty() && self.sections.is_empty() {
            self.end_paragraph(Some(0))?;
        }
        // What comes after the last `\sect` is a section, if there is anything.
        if !self.story().is_empty() {
            self.story().settle_bookmarks();
            self.push_section()?;
        }
        let (pages, first_page) = (std::mem::take(&mut self.pages), self.first_page);
        let mut raw = std::mem::take(&mut self.sections);
        if let Some(last) = raw.last_mut() {
            self.story().settle_bookmarks_in(&mut last.blocks);
        }
        let has_notes = self.has_notes();
        // Then programs use small Roman numbers.
        if has_notes[1] && !self.has_endnote_kind {
            self.document.endnotes.kind = NumberKind::LowerRoman;
        }
        let says = self.says_of_notes();
        for section in &mut raw {
            section.props.kept.retain_notes(says, has_notes);
        }
        let sections = raw.into_iter().enumerate().map(|(i, raw)| {
            let mut section = raw.props.section(&pages);
            (section.headers, section.footers, section.blocks) = (raw.headers, raw.footers, raw.blocks);
            if i == 0 {
                section.first_page = section.first_page.or(first_page);
            }
            section
        });
        self.document.sections = sections.collect();
        self.settle_numbers()?;
        self.keep_options();
        for font in std::mem::take(&mut self.fonts).into_values() {
            let font = docmeleon_text::Font { name: font.name, ..font.known };
            if font.says_more() && !font.name.is_empty() {
                self.budget.memory(size_of::<docmeleon_text::Font>())?;
                self.document.fonts.push(font);
            }
        }
        room::settle(&mut self.document, &mut self.budget, &mut |own, now| {
            let mut spacing = Kept::default();
            for (word, room) in ["sbauto", "saauto"].into_iter().zip(now) {
                if let Some(room) = room {
                    spacing.push(word, Some(room.in_units(Unit::TWIP) as i32));
                }
            }
            own.push(spacing.own(&kept::SPACING));
        })?;
        Ok((self.document, self.losses))
    }

    /// Whether there are footnotes, and endnotes.
    fn has_notes(&self) -> [bool; 2] {
        let has = |kind| self.document.notes.iter().any(|note| note.kind == kind);
        [has(NoteKind::Footnote), has(NoteKind::Endnote)]
    }

    /// Whether the document says anything of its footnotes, and of its endnotes.
    fn says_of_notes(&self) -> [bool; 2] {
        let has = |start: &str, but: &[&str]| {
            self.options.iter().any(|(word, _)| word.starts_with(start) && !but.contains(&word))
        };
        let plain = NoteNumbers::default();
        [
            self.document.footnotes != plain || has("ftn", &["ftnlytwnine"]) || has("end", &[]),
            self.document.endnotes != plain || self.has_endnote_kind || has("aftn", &[]),
        ]
    }

    /// Keeps what the file says of the document that has no other place, unless it goes without saying.
    fn keep_options(&mut self) {
        let mut options = std::mem::take(&mut self.options);
        let [footnotes, endnotes] = self.has_notes();
        options.retain(|word| match word {
            "hyphcaps" | "hyphconsec" | "hyphhotz" => self.has_hyphens,
            "ftnlytwnine" => true,
            "aendnotes" => endnotes,
            "enddoc" | "endnotes" => footnotes,
            _ if word.starts_with("aftn") => endnotes,
            _ if word.starts_with("ftn") => footnotes,
            _ => true,
        });
        if options.has(PLAIN) || !self.has_spaces {
            let styles = self.document.styles.iter_mut();
            styles.for_each(|style| style.own.retain(|own| own.key != kept::NAMED));
        }
        if !options.has(PLAIN) {
            // One of the theme does not count for that in LibreOffice.
            let east = self.east_font.and_then(|n| self.fonts.get(&n)).filter(|font| !font.is_of_theme);
            if let Some(font) = east.filter(|font| self.has_spaces && !font.name.is_empty()) {
                self.document.own.push(Own { format: NAME, key: EAST, data: font.name.as_bytes().into() });
            }
            if options.is_empty() && !self.has_spaces {
                // Then it does not show.
                return;
            }
        } else if options.iter().count() == 1 {
            return;
        }
        self.document.own.push(options.own(&kept::DOCUMENT));
    }

    fn end_section(&mut self) -> Result<(), Error> {
        if self.stories.len() > 1 {
            // There are no sections in a header or a note.
            self.lose(What::Section, How::Dropped);
            return self.end_paragraph(None);
        }
        self.state.para.in_table = false;
        self.end_paragraph(Some(0))?;
        self.push_section()
    }

    fn push_section(&mut self) -> Result<(), Error> {
        self.budget.memory(size_of::<docmeleon_text::Section>() + self.section.size())?;
        if self.section.has_lost_widths() {
            self.lose(What::Section, How::Approximated);
        }
        let blocks = std::mem::take(&mut self.story().blocks);
        let (headers, footers) = (std::mem::take(&mut self.headers), std::mem::take(&mut self.footers));
        self.sections.push(RawSection { props: self.section.clone(), headers, footers, blocks });
        self.section.restart = None;
        Ok(())
    }

    fn style_of(&mut self, number: Option<i32>, is_char: bool) -> Option<StyleId> {
        let flat = self.flat.as_ref()?;
        let found = flat.numbers.get(&(is_char, number.unwrap_or(0))).copied();
        if found.is_none() && number.is_some_and(|n| n != 0) {
            self.lose(What::Style, How::Dropped);
        }
        found
    }
}
