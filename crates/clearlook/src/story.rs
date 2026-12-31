//! The text of a cell as paragraphs.

use docmeleon_core::{Error, How, Length, Losses, Place, Unit, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Break, CharProps, Field, FieldKind, Inline, InlineKind, LineSpacing, ParaProps, Paragraph, PlacedPicture,
    StyleId, TabKind, TabLeader, TabStop,
};

use crate::fields::{self, Shown};
use crate::file::{Cell, Mark};
use crate::looks::{Look, kind};
use crate::read::Reader;

/// The letters of OS/2 in western countries, and how the program shows those below the blank. A nought is a blank.
const PAGE: u16 = 850;
const LOW: &str = " ☺☻♥♦♣♠•◘○◙♂♀♪♫☼►◄↕‼¶§▬↨↑↓→←∟↔▲▼";
/// What stands in the text for something else.
const OBJECT: u8 = 0xff;
const END: u8 = 0x0d;
/// How high the letters of common fonts are, from the highest to the lowest, in hundredths of their size.
const HEIGHT: i64 = 111;

/// About how wide a letter of a common font is, in hundredths of its size.
fn breadth(letter: char) -> i64 {
    match letter {
        'i'
        | 'j'
        | 'l'
        | 't'
        | 'f'
        | 'r'
        | 'I'
        | ' '..='$'
        | '&'
        | '\''
        | '('
        | ')'
        | ','..='/'
        | ':'
        | ';'
        | '\u{a0}' => 28,
        'm' | 'w' | 'M' | 'W' | '%' | '@' => 83,
        'A'..='Z' => 68,
        _ => 51,
    }
}

/// All letters by their numbers.
pub(crate) fn letters() -> [char; 256] {
    let mut all = [' '; 256];
    for (byte, letter) in all.iter_mut().enumerate().skip(0x20) {
        *letter = charset::decode(PAGE, &[byte as u8]).chars().next().unwrap_or(charset::UNKNOWN);
    }
    for (letter, low) in all.iter_mut().zip(LOW.chars()) {
        *letter = low;
    }
    all[0x7f] = '⌂';
    all
}

/// Between which edges a text stands, from those of the text of the page or of a table's cell, and the room above and below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stand {
    pub left: i64,
    pub right: i64,
    /// How wide its lines are.
    pub width: i64,
    pub above: i64,
    pub below: i64,
}

/// A paragraph, or a table, and on which pages of the program it began and ended.
pub(crate) struct Placed<T> {
    pub what: T,
    pub from: usize,
    pub to: usize,
}

/// What is said of one letter only.
#[derive(Clone, Copy, Default)]
struct Here {
    tab: Option<u32>,
    /// How wide the text is that ends at a tab.
    before: Option<u32>,
    indent: Option<u32>,
    way: u32,
    object: Option<u32>,
    picture: Option<u32>,
    width: u32,
    height: u32,
    value: u32,
    note: u32,
    format: u32,
    field: Option<u32>,
    options: u32,
    /// Where the program divides a word, or does not.
    word: u32,
    is_new_page: bool,
}

impl Here {
    fn take(&mut self, mark: Mark) {
        let value = mark.value;
        match mark.kind {
            kind::TAB => self.tab = Some(value),
            kind::TAB_TEXT => self.before = Some(value),
            kind::INDENT => self.indent = Some(value),
            kind::TAB_WAY => self.way = value,
            kind::OBJECT => self.object = Some(value),
            kind::PICTURE => self.picture = Some(value),
            kind::WIDTH => self.width = value,
            kind::HEIGHT => self.height = value,
            kind::VALUE => self.value = value,
            kind::NOTE => self.note = value,
            kind::FORMAT => self.format = value,
            kind::FIELD => self.field = Some(value),
            kind::OPTIONS => self.options = value,
            kind::BREAK_IN_WORD => self.word = value,
            _ => {}
        }
    }
}

/// The bits that say what a tab does: a bullet stands before its room, the paragraph is indented on both sides, or all its lines but the
/// first.
const BULLET: u32 = 1;
const BOTH_SIDES: u32 = 2;
const HANGING: u32 = 4;

/// The paragraphs of a cell in the making.
struct Story<'r, 'a> {
    reader: &'r mut Reader<'a>,
    stand: Stand,
    /// Where the cell is in the file, for what is lost.
    place: Place,
    done: Vec<Placed<Paragraph>>,
    page: usize,
    /// On which page the paragraph began.
    from: usize,
    /// Whether the next paragraph begins a page.
    is_new_page: bool,
    /// The look at the start of the paragraph; its lines are as that says.
    first: Option<Look>,
    /// The letters that look alike, and what comes before them.
    text: String,
    look: Look,
    /// The parts of the paragraph with their looks.
    parts: Vec<(Look, InlineKind)>,
    tabs: Vec<TabStop>,
    /// About how far the first line goes, and the indent that a tab makes: how far, whether the first line too, and whether at the right
    /// too.
    at: i64,
    /// Where the text after the last tab starts.
    last_start: i64,
    indent: Option<(u32, bool, bool)>,
}

impl<'a> Reader<'a> {
    /// The paragraphs of a cell; always at least one. The pages are counted on from that on which it begins.
    pub(crate) fn story(
        &mut self,
        cell: &Cell<'a>,
        stand: Stand,
        page: usize,
    ) -> Result<Vec<Placed<Paragraph>>, Error> {
        let mut story = Story {
            place: Place::Byte(cell.place as u64),
            reader: self,
            stand,
            done: Vec::new(),
            page,
            from: page,
            is_new_page: false,
            first: None,
            text: String::new(),
            look: Look::default(),
            parts: Vec::new(),
            tabs: Vec::new(),
            at: 0,
            last_start: 0,
            indent: None,
        };
        let mut look = Look::default();
        for text in &cell.texts {
            let mut marks = text.marks().peekable();
            for (at, &letter) in text.letters.iter().enumerate() {
                let mut here = Here::default();
                while let Some(mark) = marks.next_if(|mark| mark.at <= at) {
                    story.mark(mark, at, &mut look, &mut here);
                }
                story.letter(letter, look, here)?;
            }
            // Behind the last letter there can still be the end of a page, and how the next letter would look.
            let end = text.letters.len();
            let mut here = Here::default();
            for mark in marks {
                story.mark(mark, end, &mut look, &mut here);
            }
            story.is_new_page |= here.is_new_page;
        }
        story.end(look)?;
        let mut done = story.done;
        let is_new_page = story.is_new_page;
        self.is_new_page |= is_new_page;
        if let Some(first) = done.first_mut().filter(|_| stand.above > 0) {
            first.what.props.above = Some(Length::twips(stand.above));
        }
        if let Some(last) = done.last_mut().filter(|_| stand.below > 0) {
            last.what.props.below = Some(Length::twips(stand.below));
        }
        Ok(done)
    }
}

impl Story<'_, '_> {
    fn losses(&mut self) -> &mut Losses {
        &mut self.reader.losses
    }

    fn mark(&mut self, mark: Mark, at: usize, look: &mut Look, here: &mut Here) {
        if look.take(mark) {
            return;
        }
        match mark.kind {
            // The first is asked for, the other is where the program came to the end of a page.
            kind::PAGE => {
                self.page += 1;
                here.is_new_page |= mark.value == 1;
            }
            // In all files it is 1, the language of the document.
            kind::LANGUAGE => {
                if mark.value > 1 {
                    self.reader.losses.add(What::Language, How::Dropped, Place::Document);
                }
            }
            0x20..=0x3f | kind::TAB..=kind::TAB_WAY | kind::PICTURE => {
                if mark.at == at {
                    here.take(mark);
                }
            }
            _ => self.reader.losses.add(What::Unknown, How::Dropped, self.place),
        }
    }

    fn letter(&mut self, letter: u8, look: Look, here: Here) -> Result<(), Error> {
        if here.is_new_page {
            if self.first.is_none() {
                self.is_new_page = true;
                self.from = self.page;
            } else {
                self.put(look, InlineKind::Break(Break::Page))?;
            }
        }
        self.first.get_or_insert(look);
        if self.look != look {
            self.flush()?;
            self.look = look;
        }
        if letter == END {
            return self.end(look);
        }
        if let Some(to) = here.tab {
            return self.tab(letter, to, look, here);
        }
        if letter == OBJECT {
            return self.object(look, here);
        }
        // A division that shows only at the end of a line stands before the letter.
        if here.word == 1 {
            self.text.push('\u{ad}');
        }
        let letter = self.reader.letters[usize::from(letter)];
        self.at += look.size().scaled(breadth(letter), 100).in_units(Unit::per_inch(1440));
        self.text.push(match letter {
            // No line ends here.
            ' ' if here.word == 2 => '\u{a0}',
            '-' if here.word == 2 => '\u{2011}',
            letter => letter,
        });
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Error> {
        if !self.text.is_empty() {
            self.reader.budget.memory(self.text.len())?;
            let text = std::mem::take(&mut self.text);
            self.part(self.look, InlineKind::Text(text))?;
        }
        Ok(())
    }

    fn put(&mut self, look: Look, kind: InlineKind) -> Result<(), Error> {
        self.flush()?;
        self.look = look;
        self.part(look, kind)
    }

    fn part(&mut self, look: Look, kind: InlineKind) -> Result<(), Error> {
        self.reader.budget.memory(size_of::<(Look, InlineKind)>() + size_of::<Inline>() + 80)?;
        self.parts.push((look, kind));
        Ok(())
    }

    fn tab(&mut self, letter: u8, to: u32, look: Look, here: Here) -> Result<(), Error> {
        let is_bullet = here.way & BULLET != 0;
        let is_first = self.parts.is_empty() && self.text.is_empty();
        if is_bullet {
            self.text.push(self.reader.letters[usize::from(letter)]);
        }
        let hangs = here.way & HANGING != 0;
        if let Some(indent) = here.indent {
            // Where the paragraph begins with it, all lines are alike.
            let is_whole = is_first && !is_bullet && !hangs;
            self.indent = Some((indent, is_whole, here.way & BOTH_SIDES != 0));
            if is_whole {
                self.at = to.into();
            }
            if is_whole || hangs {
                return Ok(());
            }
        }
        // A tab that the text went past has no room.
        let to = i64::from(to);
        let start = to - here.before.map_or(0, i64::from);
        if start <= self.at {
            // The words stay apart.
            if !self.text.ends_with(' ') {
                self.text.push(' ');
            }
            return Ok(());
        }
        self.at = start;
        let leader = match letter {
            _ if is_bullet => TabLeader::None,
            b' ' => TabLeader::None,
            b'.' => TabLeader::Dots,
            b'-' => TabLeader::Hyphens,
            b'_' => TabLeader::Line,
            b'=' => TabLeader::Equals,
            _ => {
                self.losses().add(What::ParagraphFormat, How::Dropped, Place::Document);
                TabLeader::None
            }
        };
        let (kind, to) = match here.before {
            // The edge of the text is as far as it goes.
            Some(_) => (TabKind::Right, if self.stand.width > 0 { to.min(self.stand.width) } else { to }),
            None => (TabKind::Left, to),
        };
        // Of two tabs with nothing between them the second goes over the first, where that is not before it.
        if self.text.is_empty()
            && let Some((_, InlineKind::Tab)) = self.parts.last()
            && self.tabs.last().is_some_and(|last| last.position >= Length::twips(self.stand.left + to))
        {
            self.parts.pop();
            self.tabs.pop();
        }
        // Where the text after a tab is not at the right of it but has a tab itself, only where it starts is of use.
        if let Some(last) = self.tabs.last_mut().filter(|last| last.kind == TabKind::Right)
            && last.position >= Length::twips(self.stand.left + to)
        {
            *last = TabStop {
                position: Length::twips(self.stand.left + self.last_start),
                kind: TabKind::Left,
                ..*last
            };
        }
        self.last_start = start;
        self.reader.budget.memory(2 * size_of::<TabStop>())?;
        self.tabs.push(TabStop { position: Length::twips(self.stand.left + to), kind, leader });
        self.put(look, InlineKind::Tab)
    }

    fn object(&mut self, look: Look, here: Here) -> Result<(), Error> {
        match (here.object, here.field, here.picture) {
            (Some(1), _, Some(number)) => {
                let Some(picture) = self.reader.picture(number)? else {
                    self.reader.losses.add(What::Picture, How::Dropped, self.place);
                    return Ok(());
                };
                let side = |twips: u32| Some(Length::twips(twips.into())).filter(|&side| side > Length::ZERO);
                let placed = PlacedPicture {
                    width: side(here.width),
                    height: side(here.height),
                    ..PlacedPicture::new(picture)
                };
                self.put(look, InlineKind::Picture(placed))
            }
            (Some(0x10), ..) => {
                let Reader { made, is_german, .. } = *self.reader;
                let (shown, is_exact) = fields::shown(here.value, here.format, made, is_german);
                if !is_exact {
                    self.losses().add(What::Field, How::Approximated, Place::Document);
                }
                match shown {
                    Shown::Field(kind) => {
                        self.put(look, InlineKind::Field(Field { kind, result: Vec::new() }))
                    }
                    Shown::Text(text) => {
                        self.losses().add(What::Field, How::Replaced, Place::Document);
                        self.text += &text;
                        Ok(())
                    }
                    Shown::Note if self.reader.is_in_note => self.put(look, InlineKind::NoteNumber),
                    Shown::Note => match self.reader.note(here.note & 0xfff)? {
                        Some(note) => self.put(look, InlineKind::Note(note)),
                        None => {
                            self.reader.losses.add(What::Note, How::Dropped, self.place);
                            Ok(())
                        }
                    },
                }
            }
            (None, Some(number), _) => {
                // How long it is, whether in capitals, and what goes away with it where there is nothing.
                self.losses().add(What::Field, How::Approximated, Place::Document);
                let name = fields::data_name(number);
                let mut shown = Inline::text(format!("«{name}»"));
                shown.props = self.reader.props(look, None);
                let kind = FieldKind::Word(format!("MERGEFIELD \"{name}\""));
                self.put(look, InlineKind::Field(Field { kind, result: vec![shown] }))
            }
            _ => {
                self.reader.losses.add(What::Object, How::Dropped, self.place);
                Ok(())
            }
        }
    }

    /// Ends the paragraph. An end of this look has the height of an empty line.
    fn end(&mut self, look: Look) -> Result<(), Error> {
        self.flush()?;
        let first = self.first.take().unwrap_or(look);
        let mut parts = std::mem::take(&mut self.parts);
        self.show_line(&mut parts);
        // The style of a paragraph is that of all its letters.
        let mut styles = parts.iter().map(|part| part.0.style);
        let style = styles.next().unwrap_or(look.style);
        let style = if styles.all(|other| other == style) { style } else { 0 };
        let style: Option<StyleId> = self.reader.paragraph_style(style);
        let mut paragraph = Paragraph { style, ..Paragraph::default() };
        self.reader.budget.memory(size_of::<Placed<Paragraph>>() + size_of::<Paragraph>() + 80)?;
        for (look, kind) in parts.drain(..) {
            let (style, props) = self.reader.chars(look, paragraph.style)?;
            paragraph.inlines.push(Inline { style, props, ..Inline::new(kind) });
        }
        // An end that is not shown would join two paragraphs.
        paragraph.mark = CharProps { hidden: None, ..self.reader.props(look, paragraph.style) };
        paragraph.props = self.props(first, paragraph.style);
        let what = paragraph;
        let from = std::mem::replace(&mut self.from, self.page);
        self.done.push(Placed { what, from, to: self.page });
        Ok(())
    }

    /// Blanks at the end of a line that are underlined or struck out are a line of their own. Programs of today show it only where the line
    /// may not end, and one that is too long would go on below, so blanks past the edge are not kept.
    fn show_line(&self, parts: &mut [(Look, InlineKind)]) {
        let Some((look, InlineKind::Text(text))) = parts.last_mut() else { return };
        let look = self.reader.whole(*look);
        let blanks = text.len() - text.trim_end_matches(' ').len();
        if !look.has_line() || blanks == 0 {
            return;
        }
        let width = |hundredths| look.size().scaled(hundredths, 100).in_units(Unit::per_inch(1440)).max(1);
        // Letters without serifs have wider blanks.
        let font = self.reader.font(look.font);
        let blank = width(if ["Helv", "Arial", "Swiss", "Sans"].iter().any(|name| font.contains(name)) {
            28
        } else {
            25
        });
        let room = self.stand.width - (self.at - blanks as i64 * width(breadth(' ')));
        let shown = if self.stand.width > 0 { blanks.min((room / blank).max(0) as usize) } else { blanks };
        text.truncate(text.len() - blanks);
        text.push_str(&"\u{a0}".repeat(shown));
    }

    fn props(&mut self, look: Look, style: Option<StyleId>) -> ParaProps {
        let Stand { left, right, .. } = self.stand;
        let twips = |n: i64| Some(Length::twips(n)).filter(|&length| length != Length::ZERO);
        let mut props = ParaProps { left: twips(left), right: twips(right), ..ParaProps::default() };
        if let Some((indent, is_whole, is_both)) = self.indent.take() {
            let indent = i64::from(indent);
            props.left = twips(left + indent);
            if !is_whole {
                props.first_line = twips(-indent);
            }
            if is_both {
                props.right = twips(right + indent);
            }
        }
        let look = self.reader.whole(look);
        let alignment = Some(look.alignment());
        if alignment != self.reader.alignment_of(style) {
            props.alignment = alignment;
        }
        if look.is_spread() {
            self.losses().add(What::ParagraphFormat, How::Approximated, Place::Document);
        }
        if look.distance != 0 {
            props.line_spacing = Some(LineSpacing::Exactly(Length::twips(look.distance.into())));
        } else if look.leading != 0 {
            // How high the letters are only the fonts know.
            let height = look.size().scaled(HEIGHT, 100) + Length::twips(look.leading.into());
            props.line_spacing = Some(LineSpacing::AtLeast(height));
            self.losses().add(What::ParagraphFormat, How::Approximated, Place::Document);
        }
        if !self.tabs.is_empty() {
            props.tabs = Some(std::mem::take(&mut self.tabs));
        }
        self.at = 0;
        if std::mem::take(&mut self.is_new_page) || std::mem::take(&mut self.reader.is_new_page) {
            props.page_break_before = Some(true);
        }
        props
    }
}
