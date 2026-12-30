//! Reads version 8 and later: text in UTF-16, with marks between the letters, and the changes of the looks behind it.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Losses, Rgb, What};
use docmeleon_packing::charset::decode;
use docmeleon_packing::ole::Ole;
use docmeleon_text::{Alignment, Border, CharProps, Info, Page, PictureKind, Position, Sides};

use crate::bytes::{high_long, high_word, long};
use crate::file::{File, TEXT};
use crate::looks::{HUNDREDTH, border, size, underline};
use crate::model::{Book, Column, End, HALF, Line, Teller, Thing, Writer};
use crate::old::feed;
use crate::streams::{Text, fields, texts, things};

/// The margins of a new document: 30 mm.
const MARGIN: u32 = 3000;
/// The letters of a new document: 10.5 points.
const SIZE: u32 = 370;
/// The font, if none is named.
const FONT: &str = "ＭＳ 明朝";
/// Shift JIS as Windows has it, for the title and the like.
const SHIFT_JIS: u16 = 932;
const TAB: Column = 8 * HALF;

/// The marks in the text.
const MARK: u16 = 0x1c;
/// A mark that text follows, up to an [`UNTIL`].
const WITH_TEXT: u16 = 0x1d;
const UNTIL: u16 = 0x1e;
const PARAGRAPH: u16 = 0x0a;
const ROW: u16 = 0x0e;

/// The kinds of marks.
mod kind {
    pub(super) const FIELD: u16 = 0;
    pub(super) const PART: u16 = 1;
    pub(super) const PARAGRAPH: u16 = 0x10;
    pub(super) const STRETCH: u16 = 0x30;
}

/// The kinds of fields.
mod field {
    pub(super) const SPREAD: u16 = 0x07;
    pub(super) const OBJECT: u16 = 0x09;
    pub(super) const NUMBER: u16 = 0x0a;
    pub(super) const REFERENCE: u16 = 0x0b;
    pub(super) const NOTE: u16 = 0x0f;
    pub(super) const DRAWING: u16 = 0x15;
    pub(super) const BUTTON: u16 = 0x22;
    pub(super) const FRAME: u16 = 0x30;
    pub(super) const PAGE: u16 = 0x35;
    pub(super) const LINK: u16 = 0x48;
}

/// A font: its name, and whether it is the bold or the slanted one.
#[derive(Clone, Debug)]
struct Font {
    name: Arc<str>,
    is_bold: bool,
    is_italic: bool,
}

/// What is said of letters, by the numbers of the things.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Look {
    font: u16,
    size: u16,
    wide: u8,
    high: u8,
    color: u32,
    /// Bits, and with them which kinds of lines and the like.
    bits: u32,
    kinds: u16,
    /// What they look like in the rows of rules: up, down and to the right.
    rules: [u16; 3],
    rule_colors: [u32; 3],
}

const NO_COLOR: u32 = u32::MAX;

impl Look {
    const PLAIN: Look = Look {
        font: u16::MAX,
        size: 0,
        wide: 0,
        high: 0,
        color: NO_COLOR,
        bits: 0,
        kinds: 0,
        rules: [0; 3],
        rule_colors: [NO_COLOR; 3],
    };
}

/// The looks of a text, from its start on.
struct Changes<'a> {
    rest: &'a [u8],
    /// Up to this unit the look holds.
    until: usize,
    look: Look,
    is_whole: bool,
}

impl Changes<'_> {
    /// The look of a unit. The places asked for never go back.
    fn at(&mut self, at: usize) -> Look {
        while at >= self.until && !self.rest.is_empty() {
            match self.rest {
                [0, _, _, _, _, rest @ ..] => {
                    let count = high_long(self.rest, 1) as usize;
                    self.rest = if count == 0 { &[] } else { rest };
                    self.until = self.until.saturating_add(count);
                }
                [0xfe, rest @ ..] => {
                    self.rest = self.look.change(rest);
                    self.until += 1;
                    if at < self.until {
                        break;
                    }
                }
                _ => {
                    self.is_whole &= self.rest.iter().all(|&byte| byte == 0);
                    self.rest = &[];
                }
            }
        }
        self.look
    }
}

impl Look {
    /// Takes the changes up to their end, and gives what follows them.
    fn change<'a>(&mut self, data: &'a [u8]) -> &'a [u8] {
        let mut rest = data;
        loop {
            match rest {
                [0xff, _, after @ ..] => return after,
                [number, length, after @ ..] if after.len() >= usize::from(*length) => {
                    let (own, after) = after.split_at(usize::from(*length));
                    self.set(*number, own);
                    rest = after;
                }
                _ => return &[],
            }
        }
    }

    fn set(&mut self, number: u8, own: &[u8]) {
        let (word, long) = (high_word(own, 0), high_long(own, 0));
        let byte = own.first().copied().unwrap_or_default();
        match number {
            1 => self.rules[0] = word,
            2 => (self.rules[1], self.size) = (word, word),
            3 => (self.rules[2], self.font) = (word, word),
            4 => self.wide = byte,
            5 => self.high = byte,
            0x0d => self.kinds = word,
            0x0f => (self.color, self.rule_colors[0]) = (long, long),
            0x10 => self.rule_colors[1] = long,
            0x11 => self.rule_colors[2] = long,
            0x14 => self.bits = long,
            _ => {}
        }
    }
}

/// A colour: blue, green and red.
fn color(number: u32) -> Color {
    let [none, blue, green, red] = number.to_be_bytes();
    if none == 0 { Color::Rgb(Rgb::from_bytes([red, green, blue])) } else { Color::Auto }
}

/// What a field shows, as far as it is not in the text.
#[derive(Debug)]
struct Field {
    kind: u16,
    look: usize,
    /// The text that is shown, for a link.
    shown: String,
    /// Where it goes.
    target: String,
}

struct Reader<'b> {
    budget: &'b mut Budget,
    tell: Teller,
    fonts: HashMap<u16, Font>,
    size: Length,
    pitch: Length,
    looks: Vec<CharProps>,
    known: HashMap<Look, usize>,
}

pub(crate) fn read(file: &File<'_>, budget: &mut Budget) -> Result<Book, Error> {
    let ole = Ole::open(file.data(), budget)?;
    let mut is_whole = ole.is_whole();
    let mut stream = |name: &str, budget: &mut Budget| -> Result<Vec<u8>, Error> {
        let Some(stream) = ole.stream(name, budget)? else { return Ok(Vec::new()) };
        is_whole &= stream.is_whole;
        Ok(stream.data.into_owned())
    };
    let style = stream("DocumentViewStyles", budget)?;
    let fonts = fonts(&stream("Font", budget)?);
    let (mut book, font) = settings(&style);
    let font = fonts.get(&font).map_or_else(|| FONT.into(), |font| font.name.clone());
    book.font = Some(font);
    book.info = info(&stream("\u{5}SummaryInformation", budget)?);
    // An empty document has no such stream.
    let main = texts(&stream(TEXT, budget)?, budget)?.unwrap_or_default();
    let header = texts(&stream("Header", budget)?, budget)?.unwrap_or_default();
    let notes = texts(&stream("Footnote", budget)?, budget)?.unwrap_or_default();
    let frames = texts(&stream("LayoutBoxText", budget)?, budget)?.unwrap_or_default();

    let has_macros = ole.names().any(|name| name.ends_with("/SRCAREA1"));
    let sizes = stream("EmbedItems/EmbeddingInfo", budget)?;
    // They have numbers, with gaps where one was taken out again.
    for number in 1..=256 {
        let name = format!("EmbedItems/Embedding {number}/Contents");
        if !ole.has(&name) {
            continue;
        }
        let data = stream(&name, budget)?;
        if let Some((kind, data)) = picture(&data) {
            budget.memory(data.len())?;
            book.pictures.push((kind, data.to_vec(), size_of_picture(&sizes, number)));
        }
    }
    let mut reader = Reader {
        budget,
        tell: Teller::default(),
        fonts,
        size: book.size,
        pitch: book.pitch,
        looks: vec![CharProps::default()],
        known: HashMap::from([(Look::PLAIN, 0)]),
    };
    if !is_whole {
        reader.tell.lose(What::Damage, How::Dropped, 0);
    }
    if has_macros {
        reader.tell.lose(What::Own, How::Dropped, 0);
    }
    for (_, text) in &main {
        let lines = reader.lines(text)?;
        book.lines.extend(lines);
    }
    // The first text is the form of the numbers of the pages. It is in every document, and nothing says whether it is shown.
    for (number, text) in &header {
        if *number != 0 {
            book.header.extend(reader.lines(text)?);
        }
    }
    // The first is the form of the marks of notes.
    for (number, _) in &notes {
        if *number != 0 {
            reader.tell.lose(What::Note, How::Dropped, 0);
        }
    }
    for (_, text) in &frames {
        book.frames.push(reader.lines(text)?);
    }
    book.looks = reader.looks;
    book.losses = reader.tell.losses;
    Ok(book)
}

/// The page and its grid of letters, and the number of the font of the text.
fn settings(data: &[u8]) -> (Book, u16) {
    // The first record is about the whole document.
    let own = data.get(10..).unwrap_or_default();
    let own = &own[..own.len().min(high_long(data, 6) as usize)];
    let find = |tag: u16| things(own).find(|(own, _)| *own == tag).map_or(&[][..], |(_, data)| data);
    let [width, height] = match fields(find(0x1001), [0, 4, 4]) {
        [_, Some(width), Some(height)] if width > 0 && height > 0 => [width, height],
        _ => [21000, 29700],
    };
    let margins = find(0x1002).get(1..).unwrap_or_default();
    let [_, _, _, top, bottom, left, right] =
        fields(margins, [0, 0, 0, 2, 2, 2, 2]).map(|margin| margin.unwrap_or(MARGIN));
    let [font, letter] = fields(find(0x1006), [2, 2]);
    let letter = letter.filter(|&letter| letter > 0).unwrap_or(SIZE);
    let [_, gap, _, _, _, _, _, halves] = fields(find(0x100b), [1, 2, 0, 0, 0, 0, 1, 2]);
    let of = |n: u32| Length::new(i64::from(n), HUNDREDTH);
    let text = of(width) - of(left) - of(right);
    let text = if text > Length::points(36) { text } else { of(width) };
    // As many as there is room for, if nothing is said.
    let column = match halves {
        Some(halves @ 1..) => text.scaled(1, i64::from(halves) * i64::from(HALF)),
        _ => of(letter).scaled(1, 2 * i64::from(HALF)),
    };
    let book = Book {
        info: Info::default(),
        page: Page {
            width: of(width),
            height: of(height),
            margins: Sides { top: of(top), right: of(right), bottom: of(bottom), left: of(left) },
            gutter: Length::ZERO,
            header: of(top).scaled(1, 2),
            footer: of(bottom).scaled(1, 2),
        },
        first_page: None,
        font: None,
        size: size(letter, HUNDREDTH),
        pitch: of(letter) + gap.map_or(of(letter).scaled(1, 2), of),
        column,
        looks: Vec::new(),
        lines: Vec::new(),
        header: Vec::new(),
        notes: Vec::new(),
        frames: Vec::new(),
        pictures: Vec::new(),
        losses: Losses::default(),
    };
    (book, font.unwrap_or_default() as u16)
}

/// The fonts by their numbers. Each is as Windows describes a font, and the name of its variant follows.
fn fonts(data: &[u8]) -> HashMap<u16, Font> {
    let mut all = HashMap::new();
    let Some(mut rest) = data.strip_prefix(b"FontV.01").and_then(|data| data.get(2..)) else { return all };
    let name = |data: &[u8]| {
        let units: Vec<u16> = (0..data.len() / 2)
            .map(|at| high_word(data, 2 * at))
            .take_while(|&unit| unit != 0)
            .take(64)
            .collect();
        (String::from_utf16_lossy(&units), 2 * units.len() + 2)
    };
    for _ in 0..high_word(data, 8) {
        let Some(after) = rest.get(30..) else { break };
        let (own, length) = name(after);
        let font =
            Font { name: own.as_str().into(), is_bold: high_long(rest, 18) >= 600, is_italic: rest[22] != 0 };
        if !own.is_empty() {
            all.insert(high_word(rest, 0), font);
        }
        let Some(variant) = after.get(length + 12..) else { break };
        rest = variant.get(name(variant).1..).unwrap_or_default();
    }
    all
}

/// The title and the like, that are kept as Windows has it: a list of numbers and places, and the texts.
fn info(data: &[u8]) -> Info {
    const TEXT: u32 = 30;
    let mut info = Info::default();
    let set = data.get(long(data, 44) as usize..).unwrap_or_default();
    for at in 0..long(set, 4).min(64) as usize {
        let (number, place) = (long(set, 8 + 8 * at), long(set, 12 + 8 * at) as usize);
        let Some(value) = set.get(place..).filter(|value| long(value, 0) == TEXT) else { continue };
        let own = value.get(8..).unwrap_or_default();
        let own = own[..own.len().min(long(value, 4) as usize)].split(|&byte| byte == 0).next();
        let text = decode(SHIFT_JIS, own.unwrap_or_default());
        let text = Some(text.trim().to_owned()).filter(|text| !text.is_empty());
        match number {
            2 => info.title = text,
            3 => info.subject = text,
            4 => info.author = text,
            5 => info.keywords = text,
            // The program puts its own name there.
            6 => info.comment = text.filter(|text| !text.starts_with("一太郎")),
            _ => {}
        }
    }
    info
}

/// A picture that was read from a file: the name of this, some numbers, and the file.
fn picture(data: &[u8]) -> Option<(PictureKind, &[u8])> {
    const NAME: usize = 17;
    const NUMBERS: usize = 25;
    let end = NAME + usize::from(*data.get(NAME - 1)?);
    let name = decode(SHIFT_JIS, data.get(NAME..end)?);
    PictureKind::in_file(data.get(end + NUMBERS..)?, &name)
}

/// How large an embedded thing is shown.
fn size_of_picture(data: &[u8], number: u16) -> Option<[Length; 2]> {
    // Each has a head with its number, the size that it has by itself, a name, and the size that it was given.
    let head = [&[1, 0, 0, 2, 0, 0, 0][..], &u32::from(number).to_le_bytes(), &[0; 2]].concat();
    let start = data.windows(head.len()).position(|own| own == head)?;
    let name = long(data, start + 41) as usize;
    let at = start.checked_add(49)?.checked_add(name)?;
    let sizes = [long(data, at), long(data, at + 4)];
    sizes
        .iter()
        .all(|&size| (1..100_000).contains(&size))
        .then(|| sizes.map(|size| Length::new(i64::from(size), HUNDREDTH)))
}

impl Reader<'_> {
    /// The place of a look among the looks.
    fn look(&mut self, look: Look, at: usize) -> Result<usize, Error> {
        /// Bits whose meaning is known.
        const BOLD: u32 = 0x0400_0000;
        const UNDERLINED: u32 = 0x10;
        const RAISED: u32 = 0x0c00;
        const SAID: u32 = 0x8000_0000;
        // What there is for rows of rules only is no other look.
        let look = Look { rules: [0; 3], rule_colors: [NO_COLOR; 3], ..look };
        if let Some(&number) = self.known.get(&look) {
            return Ok(number);
        }
        self.budget.memory(size_of::<(Look, usize, CharProps)>())?;
        let mut props = CharProps::default();
        let mut is_lost = look.bits & !(BOLD | UNDERLINED | RAISED | SAID) != 0;
        if let Some(font) = self.fonts.get(&look.font) {
            props.font = Some(font.name.clone());
            props.bold = font.is_bold.then_some(true);
            props.italic = font.is_italic.then_some(true);
        }
        // Smaller numbers belong to rules.
        let mut own = (look.size >= 0x40).then(|| size(u32::from(look.size), HUNDREDTH));
        // Percents of the width and the height; 0 and 1 stand for as it is.
        match [look.wide, look.high].map(|part| if part <= 1 { 100 } else { part }) {
            [100, 100] => {}
            [wide, high] if look.bits & RAISED != 0 && wide <= 60 && high <= 60 => {
                props.position = Some(Position::Super);
            }
            [wide, high] => {
                is_lost |= wide != high;
                own = Some(own.unwrap_or(self.size).scaled(i64::from(high), 100));
            }
        }
        props.size = own;
        if look.bits & BOLD != 0 {
            props.bold = Some(true);
        }
        if look.bits & UNDERLINED != 0 {
            props.underline = Some(underline((look.kinds & 0xf) as u8));
        }
        if color(look.color) != Color::Auto {
            props.color = Some(color(look.color));
        }
        self.looks.push(props);
        self.known.insert(look, self.looks.len() - 1);
        if is_lost {
            self.tell.lose(What::CharacterFormat, How::Dropped, at);
        }
        Ok(self.looks.len() - 1)
    }

    fn lines(&mut self, text: &Text) -> Result<Vec<Line>, Error> {
        let units = &text.units;
        self.budget.work(units.len() + text.changes.len())?;
        let mut writer = Writer::default();
        let mut changes = Changes { rest: &text.changes, until: 0, look: Look::PLAIN, is_whole: true };
        // The field that is being read, and the part of it that text goes to.
        let mut field: Option<Field> = None;
        let mut part = None;
        // The line is a row of rules, and its text stands in stretches.
        let mut is_row = false;
        let mut at = 0;
        while let Some(&unit) = units.get(at) {
            let look = changes.at(at);
            let is_mark = unit == MARK && units.len() > at + 2;
            let mark = units.get(at + 1).copied().unwrap_or_default();
            if part.is_none() && field.is_some() && !(is_mark && mark == kind::PART) {
                self.end_field(&mut field, &mut writer, at)?;
            }
            if is_mark {
                let length = usize::from(units[at + 2]).max(4).min(units.len() - at);
                let own = &units[at + 3..at + length - usize::from(length > 3)];
                let has_text = units[at + length - 1] == WITH_TEXT;
                match mark {
                    kind::PARAGRAPH => {
                        is_row |= self.about_line(own, &mut writer, &mut changes, at + 3)?;
                    }
                    kind::STRETCH => writer.go(Column::from(own.get(1).copied().unwrap_or_default())),
                    kind::FIELD => {
                        let kind = own.get(1).copied().unwrap_or_default();
                        let look = self.look(look, at)?;
                        field = Some(Field { kind, look, shown: String::new(), target: String::new() });
                    }
                    kind::PART if has_text => part = own.get(1).copied(),
                    _ => self.tell.lose(What::Unknown, How::Dropped, at),
                }
                at += length;
                continue;
            }
            if unit == UNTIL {
                part = None;
                at += usize::from(units.get(at + 1).copied().unwrap_or_default()).max(1);
                continue;
            }
            at += 1;
            let into_field = match (&mut field, part) {
                (Some(own), Some(0)) if own.kind == field::LINK => Some(&mut own.shown),
                (Some(own), Some(2)) => Some(&mut own.target),
                // The number of a note and the like.
                (Some(own), Some(0 | 4)) if own.kind == field::NOTE || own.kind == field::PAGE => continue,
                (Some(_), Some(1)) => continue,
                _ => None,
            };
            // What stands for the letter of a line in three documents about geometry.
            let mut letter = [if unit == 0x8d { 'ℓ' as u16 } else { unit }, 0];
            let mut count = 1;
            if (0xd800..0xdc00).contains(&unit)
                && let Some(&low @ 0xdc00..0xe000) = units.get(at)
            {
                letter[1] = low;
                (count, at) = (2, at + 1);
            }
            if let Some(into) = into_field {
                self.budget.memory(2 * count)?;
                into.push_str(&String::from_utf16_lossy(&letter[..count]));
                continue;
            }
            match unit {
                PARAGRAPH if is_row => {}
                PARAGRAPH => writer.end(End::Paragraph, self.budget)?,
                ROW => {
                    is_row = false;
                    writer.end(End::Paragraph, self.budget)?;
                }
                0x09 => {
                    let width = TAB - writer.at() % TAB;
                    writer.thing(Thing::Tab, width, 0, self.budget)?;
                }
                0x0c => writer.end(End::Page, self.budget)?,
                // The places of frames and objects: the field says it.
                0..0x20 if field.is_some() => {}
                0..0x20 => self.tell.lose(What::Unknown, How::Dropped, at),
                _ => {
                    let own = self.look(look, at)?;
                    let text = String::from_utf16_lossy(&letter[..count]);
                    if text.contains(char::REPLACEMENT_CHARACTER) {
                        self.tell.lose(What::Character, How::Replaced, at);
                    }
                    let is_half = unit < 0x0100 || (0xff61..=0xff9f).contains(&unit);
                    writer.text(&text, if is_half { HALF } else { 2 * HALF }, own, self.budget)?;
                }
            }
        }
        self.end_field(&mut field, &mut writer, at)?;
        if !changes.is_whole {
            self.tell.lose(What::Damage, How::Dropped, at);
        }
        writer.finish(self.budget)
    }

    /// Puts what a field stands for on the line.
    fn end_field(&mut self, field: &mut Option<Field>, writer: &mut Writer, at: usize) -> Result<(), Error> {
        let Some(field) = field.take() else { return Ok(()) };
        match field.kind {
            field::LINK => {
                let is_mail = !field.shown.contains(':') && field.shown.contains('@');
                let target = match field.target.is_empty() {
                    true if is_mail => format!("mailto:{}", field.shown),
                    true => field.shown.clone(),
                    false => field.target,
                };
                let width = field.shown.chars().count() as Column * HALF;
                writer.thing(Thing::Link(target, field.shown), width, field.look, self.budget)?;
            }
            field::PAGE => writer.thing(Thing::PageNumber, HALF, field.look, self.budget)?,
            field::SPREAD => self.tell.lose(What::CharacterFormat, How::Dropped, at),
            field::NUMBER | field::REFERENCE => self.tell.lose(What::Field, How::Replaced, at),
            field::BUTTON => self.tell.lose(What::Object, How::Replaced, at),
            field::OBJECT | field::DRAWING | field::FRAME => {
                self.tell.lose(What::Object, How::Dropped, at);
            }
            field::NOTE => {}
            _ => self.tell.lose(What::Field, How::Replaced, at),
        }
        Ok(())
    }

    /// What stands before a paragraph or a row of rules: a list of things, each with its number, how many there are of it, and
    /// these. Says whether it is a row.
    fn about_line(
        &mut self,
        units: &[u16],
        writer: &mut Writer,
        changes: &mut Changes<'_>,
        start: usize,
    ) -> Result<bool, Error> {
        let mut is_row = false;
        let mut at = 1;
        while let Some(&kind) = units.get(at) {
            let Some(&count) = units.get(at + 1).filter(|_| kind != u16::MAX) else { break };
            let own = units.get(at + 2..).unwrap_or_default();
            let own = &own[..own.len().min(usize::from(count))];
            let place = start + at + 2;
            match (kind, own) {
                (0x20, [_, _, value, ..]) => writer.line().pitch = feed(*value, self.pitch, HUNDREDTH),
                (0x24, [alignment, ..]) => {
                    writer.line().alignment = match alignment {
                        1 => Some(Alignment::Center),
                        2 => Some(Alignment::Right),
                        _ => None,
                    }
                }
                (0x26, [_, others, _, first, ..]) => {
                    writer.line().indents = Some((Column::from(*first) * HALF, Column::from(*others) * HALF));
                }
                (0x2a, _) => self.tell.lose(What::Style, How::Dropped, place),
                // Pairs of a sign and how often it comes once more, behind the number of them all.
                (0x8f, [_, pairs @ ..]) => {
                    is_row = true;
                    let mut column = 0;
                    for (pair, &[sign, more]) in pairs.as_chunks::<2>().0.iter().enumerate() {
                        let end = Column::from(more).saturating_add(column).saturating_add(1);
                        let look = changes.at(place + 1 + 2 * pair);
                        self.sign(sign, look, column, end, writer)?;
                        column = end;
                    }
                }
                (0x90, _) => {
                    is_row = true;
                    for (column, &sign) in own.iter().enumerate() {
                        let look = changes.at(place + column);
                        self.sign(sign, look, column as Column, column as Column + 1, writer)?;
                    }
                }
                _ => self.tell.lose(What::ParagraphFormat, How::Dropped, place),
            }
            at += 2 + own.len();
        }
        if is_row {
            writer.go(0);
        }
        Ok(is_row)
    }

    /// The rules of a sign that stands in some columns.
    fn sign(
        &mut self,
        sign: u16,
        look: Look,
        from: Column,
        to: Column,
        writer: &mut Writer,
    ) -> Result<(), Error> {
        let of = |bit: u16, which: usize| -> Option<Border> {
            // A thin one is 0 here.
            let kind = if look.rules[which] < 0x0f { look.rules[which] as u8 + 1 } else { 1 };
            (sign & bit != 0).then(|| border(kind, color(look.rule_colors[which])))?
        };
        let (up, down) = (of(1, 0), of(2, 1));
        if up.is_some() || down.is_some() {
            writer.go(from);
            writer.thing(Thing::Upright(up, down), 0, 0, self.budget)?;
        }
        if let Some(right) = of(4, 2) {
            writer.across(from, to, Thing::Across, right, self.budget)?;
        }
        if let Some(below) = of(8, 2) {
            writer.across(from, to, Thing::Below, below, self.budget)?;
        }
        Ok(())
    }
}
