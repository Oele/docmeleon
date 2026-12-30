//! From the tags of a file to a document.
//!
//! What a tag says holds until another says something else, also in the next paragraphs, cells and sections.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Alignment, Block, Border, CharProps, Counter, Document, Inline, InlineKind, Item, Label, LineSpacing,
    ListId, ParaProps, Paragraph, Position, Strike, StyleKind, Underline,
};

use crate::fields::Link;
use crate::file::{File, Part, Tag, parts};
use crate::letters::{Letters, in_order};
use crate::lists::ListStyle;
use crate::looks::{Fonts, Look, Said, said};
use crate::pages::Sheet;
use crate::styles::{self, Definition, Styles};
use crate::tables::Room;

/// The width in which a file counts from left to right, if it says "CM"; otherwise it is an inch.
const CENTIMETRE: i64 = Length::PER_INCH * 100 / 254;
/// More tab stops than this no paragraph has.
const MOST_TABS: usize = 200;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.memory(file.to_bytes().len())?;
    let (text, is_whole) = file.text(&mut budget)?;
    budget.work(text.len())?;
    let mut reader = Reader::new(budget);
    for (place, part) in parts(&text) {
        reader.place = place;
        reader.budget.work(64)?;
        match part {
            Part::Text(bytes) => reader.text(bytes)?,
            Part::Tag(tag) => reader.tag(&tag)?,
            Part::Picture(tag, head, data) => reader.picture(&tag, head, data)?,
            Part::Broken => reader.lose(What::Damage, How::Dropped),
        }
    }
    reader.place = text.len();
    if !is_whole {
        reader.lose(What::Damage, How::Dropped);
    }
    reader.finish()
}

pub(crate) struct Reader {
    pub(crate) budget: Budget,
    losses: Losses,
    /// Where the part is that is being read.
    place: usize,
    pub(crate) document: Document,
    fonts: Fonts,
    /// The length in which the file counts from left to right.
    pub(crate) unit: i64,
    /// How everything looks of which nothing is said.
    default: Look,
    styles: Styles,
    /// The style, or the style of a list, of which the tags are being read.
    definition: Option<Definition>,
    list_definition: Option<(Vec<u8>, ListStyle)>,
    list_styles: HashMap<Vec<u8>, ListStyle>,
    run: Run,
    /// What is open: the text itself, and in it a header or cells of tables in each other.
    pub(crate) rooms: Vec<Room>,
    pub(crate) sheet: Sheet,
    /// What there is of the paragraph, if one is open.
    pub(crate) inlines: Option<Vec<Inline>>,
    pub(crate) link: Option<Link>,
    /// How thick a line across is that the paragraph is.
    pub(crate) rule: Option<Length>,
    list: Option<OpenList>,
    counter: Counter,
    /// Whether a bracket is open in a text from right to left.
    is_open: bool,
}

/// How text looks where the reader is.
#[derive(Debug, Default)]
struct Run {
    /// The style of the paragraph and that of the letters.
    paragraph: Option<usize>,
    letters: Option<usize>,
    /// What tags said themselves, and what they said that the styles say.
    own: Look,
    as_style: Look,
    /// What it comes to, until something changes.
    now: Option<Now>,
}

/// What everything comes to.
#[derive(Clone, Debug)]
struct Now {
    look: Look,
    /// Of the letters, what the styles do not say.
    chars: CharProps,
    letters: Letters,
}

/// A list that goes on with the next paragraph.
#[derive(Clone, Copy, Debug)]
struct OpenList {
    id: ListId,
    /// How far the text is behind the sign.
    hang: Length,
    is_last: bool,
}

impl Reader {
    fn new(budget: Budget) -> Reader {
        let chars = CharProps {
            font: Some("Times New Roman".into()),
            size: Some(Length::points(12)),
            ..CharProps::default()
        };
        Reader {
            budget,
            losses: Losses::new(),
            place: 0,
            document: Document::default(),
            fonts: Fonts::new(),
            unit: Length::PER_INCH,
            default: Look { chars, ..Look::default() },
            styles: Styles::default(),
            definition: None,
            list_definition: None,
            list_styles: HashMap::new(),
            run: Run::default(),
            rooms: vec![Room::default()],
            sheet: Sheet::default(),
            inlines: None,
            link: None,
            rule: None,
            list: None,
            counter: Counter::new(),
            is_open: false,
        }
    }

    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    fn finish(mut self) -> Result<(Document, Losses), Error> {
        self.end_section()?;
        self.styles.settle(&self.default, &mut self.document, &mut self.budget)?;
        self.finish_pages();
        self.document.default_paras = self.default.paragraph();
        self.document.default_chars = self.default.chars;
        Ok((self.document, self.losses))
    }

    fn tag(&mut self, tag: &Tag<'_>) -> Result<(), Error> {
        let name = tag.name();
        if self.in_definition(tag)? {
            return Ok(());
        }
        if let Some(said) = said(tag, &self.fonts, self.unit) {
            self.say(said);
            return Ok(());
        }
        match name {
            b"P" | b"LP" | b"RP" | b"NP" => self.begin_paragraph(name)?,
            b"/P" if self.inlines.is_some() => self.end_paragraph()?,
            b"M" => self.style(tag.rest())?,
            b"NL" => self.put(InlineKind::LineBreak)?,
            b"PNM" => self.begin_list(tag.rest())?,
            b"PNLEVEL" if tag.rest() == b"1" => {}
            b"PNLEVEL" => self.lose(What::List, How::Dropped),
            b"PNLAST" => {
                if let Some(list) = &mut self.list {
                    list.is_last = true;
                }
            }
            b"DMP" | b"DMC" | b"DMPN" => {
                self.budget.memory(tag.rest().len() + size_of::<Definition>())?;
                let name = tag.rest().to_vec();
                if tag.name() == b"DMPN" {
                    self.list_definition = Some((name, ListStyle::default()));
                } else {
                    let kind = if tag.name() == b"DMC" { StyleKind::Character } else { StyleKind::Paragraph };
                    self.definition = Some(Definition { name, kind, ..Definition::default() });
                }
            }
            _ if self.about_document(tag)? => {}
            _ if self.about_page(tag)? || self.about_table(tag)? || self.about_field(tag)? => {}
            _ => self.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    /// The tags about the document as a whole.
    fn about_document(&mut self, tag: &Tag<'_>) -> Result<bool, Error> {
        let words = &mut tag.words();
        match tag.name() {
            b"FTNUM" => {
                let number = words.next().and_then(|word| word.parse().ok());
                let set = words.next().and_then(|word| word.parse().ok());
                let name = words.collect::<Vec<_>>().join(" ");
                match number.zip(set) {
                    Some((number, set)) if !name.is_empty() => {
                        self.budget.memory(name.len() + 100)?;
                        self.fonts.insert(number, (name.into(), set));
                    }
                    _ => self.lose(What::Font, How::Dropped),
                }
            }
            b"DHM" => {
                self.unit = if tag.rest() == b"CM" { CENTIMETRE } else { Length::PER_INCH };
            }
            b"DD" => {
                self.default.paras.right_to_left = (tag.rest() == b"R").then_some(true);
                self.run.now = None;
                return self.about_page(tag);
            }
            b"TITLE" => {
                self.budget.memory(2 * tag.rest().len())?;
                let title = docmeleon_packing::charset::decode(1252, tag.rest());
                let title = title.replace(char::is_control, " ").trim().to_owned();
                self.document.info.title = Some(title).filter(|title| !title.is_empty());
            }
            // What the colour of the page is, or a picture behind the text; and the data for letters to many people.
            b"BODY" | b"DATAFILE" => self.lose(What::Own, How::Dropped),
            // Who made the file, and how it is kept. That it uses a sheet with styles is told where one of them is not known.
            b"VER" | b"FILEFORMAT" | b"MACROFILE" | b"EOF" => {}
            // Which of two ways the program has to put letters from the left and from the right in one line, and something that was
            // the same in all files.
            b"BIDILAYU" | b"BIDILAYO" | b"SAP" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Takes a tag for the style that is being read, if there is one. False if there is none, or if its end was not there.
    fn in_definition(&mut self, tag: &Tag<'_>) -> Result<bool, Error> {
        if self.definition.is_none() && self.list_definition.is_none() {
            return Ok(false);
        }
        let name = tag.name();
        if let Some((_, list)) = &mut self.list_definition
            && list.take(tag, &self.fonts, self.unit)
        {
            self.budget.memory(tag.rest().len())?;
            return Ok(true);
        }
        if let Some(style) = &mut self.definition {
            let paras = &mut style.look.paras;
            match name {
                b"P" => return Ok(true),
                b"LP" | b"RP" => {
                    paras.right_to_left = Some(name == b"RP");
                    return Ok(true);
                }
                b"M" => {
                    self.budget.memory(tag.rest().len())?;
                    style.base = Some(tag.rest().to_vec());
                    return Ok(true);
                }
                _ => {}
            }
            match said(tag, &self.fonts, self.unit) {
                Some(Said::Is(look)) => {
                    style.look = look.over(&style.look);
                    return Ok(true);
                }
                Some(Said::Tab(tab)) => {
                    let tabs = paras.tabs.get_or_insert_default();
                    if tabs.len() < MOST_TABS {
                        tabs.push(tab);
                    }
                    return Ok(true);
                }
                Some(Said::Lost(what)) => {
                    self.lose(what, How::Dropped);
                    return Ok(true);
                }
                Some(Said::AsStyle(_) | Said::TabsAsStyle | Said::Nothing) => return Ok(true),
                None => {}
            }
        }
        if let Some(style) = self.definition.take() {
            self.styles.add(style, &mut self.budget)?;
        }
        if let Some((name, list)) = self.list_definition.take() {
            self.budget.memory(size_of::<ListStyle>())?;
            self.list_styles.insert(name, list);
        }
        if name != b"/DM" {
            self.lose(What::Damage, How::Approximated);
        }
        Ok(name == b"/DM")
    }

    /// Takes what a tag says of how text looks from here on.
    fn say(&mut self, said: Said) {
        let Run { own, as_style, now, .. } = &mut self.run;
        *now = None;
        match said {
            Said::Is(look) => *own = look.over(own),
            Said::AsStyle(look) => {
                *own = own.except(&look);
                *as_style = look.over(as_style);
            }
            Said::Tab(tab) => {
                let tabs = own.paras.tabs.get_or_insert_default();
                if tabs.len() < MOST_TABS {
                    tabs.push(tab);
                }
            }
            Said::TabsAsStyle => own.paras.tabs = None,
            Said::Nothing => {}
            Said::Lost(what) => self.lose(what, How::Dropped),
        }
    }

    /// Whether all goes from right to left from here on.
    pub(crate) fn go_back(&mut self, is_backward: bool) {
        self.run.own.paras.right_to_left = Some(is_backward);
        self.run.now = None;
    }

    /// Takes a style, for paragraphs or for letters.
    fn style(&mut self, name: &[u8]) -> Result<(), Error> {
        // What the styles say has to be said again.
        self.run.as_style = Look::default();
        self.run.now = None;
        match name {
            b"_NOP" => self.run.paragraph = None,
            b"_NOC" => self.run.letters = None,
            _ => {
                let found = self.styles.find(name, &self.default, &mut self.document, &mut self.budget)?;
                if found.is_missing {
                    self.lose(What::Style, How::Dropped);
                }
                match self.styles.kind(found.at) {
                    StyleKind::Paragraph => self.run.paragraph = Some(found.at),
                    StyleKind::Character => self.run.letters = Some(found.at),
                }
            }
        }
        Ok(())
    }

    /// How a paragraph looks by its style alone.
    fn by_style(&self) -> Look {
        match self.run.paragraph {
            Some(at) => self.styles.look(at).over(&self.default),
            None => self.default.clone(),
        }
    }

    /// What everything comes to at this place.
    fn now(&mut self) -> &Now {
        if self.run.now.is_none() {
            let mut below = self.by_style();
            if let Some(at) = self.run.letters {
                below = self.styles.look(at).over(&below);
            }
            let look = self.run.own.over(&self.run.as_style).over(&below);
            let chars = look.chars.beyond(&below.chars, &plain_chars());
            let letters = look.letters();
            self.run.now = Some(Now { look, chars, letters });
        }
        let Some(now) = &self.run.now else { unreachable!("it was just made") };
        now
    }

    /// How a paragraph stands here, in the words of the model.
    pub(crate) fn stand(&mut self) -> ParaProps {
        self.now().look.paragraph()
    }

    fn text(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let is_outside = self.inlines.is_none();
        // The old mark for the end of a file may stand at its end.
        if is_outside && bytes.iter().all(|byte| matches!(byte, b'\r' | b'\n' | 0x1a)) {
            return Ok(());
        }
        if is_outside {
            self.lose(What::Damage, How::Approximated);
            if self.definition.is_some() || self.list_definition.is_some() {
                return Ok(());
            }
        }
        let is_backward = self.stand().right_to_left == Some(true);
        let Now { letters, look, .. } = self.now();
        let (letters, way) = (*letters, look.way.unwrap_or_default());
        self.budget.work(8 * bytes.len())?;
        for (at, piece) in bytes.split(|&byte| byte == b'\t').enumerate() {
            if at > 0 {
                self.put(InlineKind::Tab)?;
            }
            // Three bytes of UTF-8 are the most that a letter takes.
            self.budget.memory(3 * piece.len())?;
            let (text, is_known) = letters.decode(piece);
            if !is_known {
                self.lose(What::Character, How::Replaced);
            }
            let text = in_order(text, letters, way, is_backward, &mut self.is_open);
            self.letters(text)?;
        }
        Ok(())
    }

    /// Puts letters at the end of the paragraph.
    fn letters(&mut self, text: String) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        let style = self.run.letters.map(styles::id);
        let is_same = |inline: &Inline, chars: &CharProps| inline.style == style && inline.props == *chars;
        let chars = self.now().chars.clone();
        // What stands before a link does not go on in it.
        let start = self.link.as_ref().map_or(0, |link| link.start);
        if let Some(inlines) = &mut self.inlines
            && inlines.len() > start
            && let Some(last) = inlines.last_mut()
            && is_same(last, &chars)
            && let InlineKind::Text(before) = &mut last.kind
        {
            before.push_str(&text);
            return Ok(());
        }
        self.put(InlineKind::Text(text))
    }

    /// Puts a space behind a word, where something is left out.
    pub(crate) fn apart(&mut self) -> Result<(), Error> {
        let last = self.inlines.as_ref().and_then(|inlines| inlines.last());
        let is_word = last.is_some_and(
            |inline| matches!(&inline.kind, InlineKind::Text(text) if !text.ends_with(char::is_whitespace)),
        );
        if is_word { self.letters(" ".into()) } else { Ok(()) }
    }

    /// Puts something at the end of the paragraph, and begins one if none is open.
    pub(crate) fn put(&mut self, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        if self.inlines.is_none() {
            self.begin_paragraph(b"P")?;
        }
        let style = self.run.letters.map(styles::id);
        let props = self.now().chars.clone();
        let inline = Inline { style, props, ..Inline::new(kind) };
        self.inlines.get_or_insert_default().push(inline);
        Ok(())
    }

    fn begin_paragraph(&mut self, name: &[u8]) -> Result<(), Error> {
        if self.inlines.is_some() {
            self.lose(What::Damage, How::Approximated);
            self.end_paragraph()?;
        }
        match name {
            b"LP" | b"RP" => self.go_back(name == b"RP"),
            b"NP" => {
                self.run.own.paras.right_to_left = None;
                self.run.now = None;
            }
            _ => {}
        }
        self.is_open = false;
        self.inlines = Some(Vec::new());
        if let Some(link) = &mut self.link {
            link.start = 0;
        }
        Ok(())
    }

    /// Ends the paragraph, if one is open.
    pub(crate) fn end_paragraph(&mut self) -> Result<(), Error> {
        if self.inlines.is_none() {
            return Ok(());
        }
        self.end_link(false)?;
        let inlines = self.inlines.take().unwrap_or_default();
        let below = self.by_style();
        let look = self.now().look.clone();
        let stand = look.paragraph();
        let mut props = stand.beyond(&below.paragraph(), &plain_paras());
        // Lines are as high as is said also where the letters are higher, but a picture makes room for itself.
        if let Some(LineSpacing::Exactly(height)) = stand.line_spacing
            && inlines.iter().any(has_picture)
        {
            props.line_spacing = Some(LineSpacing::AtLeast(height));
        }
        if let Some(width) = self.rule.take() {
            let mut borders = stand.borders.unwrap_or_default();
            borders.sides.bottom = Some(Border { width, color: Color::Auto, ..Border::default() });
            props.borders = Some(borders);
        }
        let mark = look.chars.beyond(&below.chars, &plain_chars());
        let label = self.label(&stand, &mut props, &mark)?;
        self.budget.memory(size_of::<Block>() + 32 * stand.tabs.as_ref().map_or(0, Vec::len))?;
        let style = self.run.paragraph.map(styles::id);
        let paragraph = Paragraph { style, props, label, inlines, mark, ..Paragraph::default() };
        self.push(Block::Paragraph(paragraph));
        Ok(())
    }

    /// Puts a paragraph or a table where the reader is.
    pub(crate) fn push(&mut self, block: Block) {
        if let Some(room) = self.rooms.last_mut() {
            room.blocks.push(block);
        }
    }

    fn begin_list(&mut self, name: &[u8]) -> Result<(), Error> {
        let Some(style) = self.list_styles.get(name) else {
            self.lose(What::List, How::Dropped);
            return Ok(());
        };
        let (list, hang) = style.list();
        self.budget.memory(2 * size_of_val(&list.levels[..]) + 200)?;
        let id = ListId(u32::try_from(self.document.lists.len()).unwrap_or(u32::MAX));
        self.document.lists.push(list);
        self.list = Some(OpenList { id, hang, is_last: false });
        Ok(())
    }

    /// What stands before the paragraph, if it is in a list, and where its text is then.
    fn label(
        &mut self,
        stand: &ParaProps,
        props: &mut ParaProps,
        mark: &CharProps,
    ) -> Result<Option<Label>, Error> {
        let Some(open) = self.list else { return Ok(None) };
        if open.is_last {
            self.list = None;
        }
        let Some(list) = self.document.lists.get(open.id.0 as usize) else { return Ok(None) };
        let item = Item { list: open.id, level: 0, start: None };
        self.counter.count(list, item);
        self.budget.memory(4 * size_of::<Inline>())?;
        let inlines = self.counter.show(list, item, mark, None);
        let [left, right, first_line] =
            [stand.left, stand.right, stand.first_line].map(Option::unwrap_or_default);
        let (left, right) = match stand.right_to_left {
            Some(true) => (left, right + open.hang),
            _ => (left + open.hang, right),
        };
        props.left = Some(left);
        props.right = Some(right);
        props.first_line = Some(first_line - open.hang);
        Ok(Some(Label { inlines, item: Some(item) }))
    }
}

/// Whether something in a paragraph is a picture, or has one.
fn has_picture(inline: &Inline) -> bool {
    match &inline.kind {
        InlineKind::Picture(_) => true,
        InlineKind::Field(field) => {
            field.result.iter().any(|inline| matches!(inline.kind, InlineKind::Picture(_)))
        }
        _ => false,
    }
}

/// How letters look of which nothing is said.
fn plain_chars() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        hidden: Some(false),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        ..CharProps::default()
    }
}

/// How a paragraph stands of which nothing is said.
fn plain_paras() -> ParaProps {
    let none = Some(Length::ZERO);
    ParaProps {
        alignment: Some(Alignment::Left),
        left: none,
        right: none,
        first_line: none,
        above: none,
        below: none,
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        right_to_left: Some(false),
        borders: Some(docmeleon_text::Borders::default()),
        ..ParaProps::default()
    }
}

/// Names for the parts of the text that are shared.
pub(crate) fn shared(text: &str) -> Arc<str> {
    text.into()
}
