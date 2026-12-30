//! Reads versions 3 to 7: text in Shift JIS, with marks between the letters.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Losses, Rgb, Unit, What};
use docmeleon_packing::charset::{UNKNOWN, decode};
use docmeleon_text::{Alignment, Border, CharProps, Info, Page, Position, Sides};

use crate::bytes::{from, long, word};
use crate::dos::{DRAWING, FRAMES, LOOKS, MACROS, Parts, RUNS, SETTINGS, TEXT};
use crate::file::{File, Version};
use crate::looks::{FORTIETH, border, color, size, strike, underline};
use crate::model::{Book, Column, End, HALF, Line, Teller, Thing, Writer};

/// Shift JIS as Windows has it.
const SHIFT_JIS: u16 = 932;
/// Where the title stands.
const TITLE: usize = 0x40;
const TITLE_ROOM: usize = 80;
/// The font, if none is named.
const FONT: &str = "ＭＳ 明朝";
/// The size of letters of versions 3 and 4, that do not say it.
const SIZE: u32 = 135;
/// A tab goes to the next eighth letter of half the width.
const TAB: Column = 8 * HALF;

/// The marks that say what a letter is like: its form, and in the bits above what is raised.
const WIDE: u16 = 0x02;
const TALL: u16 = 0x20;
const QUARTER: u16 = 0x11;
const RAISED: u16 = 0x100;
/// It gives a size instead.
const SIZED: u16 = 0x8000;

/// Which looks hold up to where in the text.
struct Runs<'a> {
    looks: &'a [u8],
    lengths: &'a [u8],
    next: usize,
    until: usize,
    look: [u8; 4],
}

impl Runs<'_> {
    const NONE: Runs<'static> = Runs { looks: &[], lengths: &[], next: 0, until: usize::MAX, look: [0; 4] };

    /// Those at a place in the text. The places asked for never go back.
    fn at(&mut self, at: usize) -> [u8; 4] {
        while at >= self.until {
            if 4 * self.next >= self.lengths.len() {
                self.until = usize::MAX;
                self.look = [0; 4];
                break;
            }
            self.until = self.until.saturating_add(long(self.lengths, 4 * self.next) as usize);
            self.look = long(self.looks, 4 * self.next).to_le_bytes();
            self.next += 1;
        }
        self.look
    }
}

/// What a letter is like: the look of its run, its font and its form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Look {
    own: [u8; 4],
    font: u16,
    form: u16,
}

struct Reader<'b> {
    budget: &'b mut Budget,
    version: Version,
    tell: Teller,
    size: Length,
    pitch: Length,
    fonts: HashMap<u16, Arc<str>>,
    /// The looks so far, and whether something of each is lost.
    looks: Vec<(CharProps, bool)>,
    known: HashMap<Look, usize>,
}

/// Letters that are alike and next to each other.
#[derive(Default)]
struct Letters {
    bytes: Vec<u8>,
    width: Column,
    look: usize,
}

pub(crate) fn read(file: &File<'_>, budget: &mut Budget) -> Result<Book, Error> {
    let data = file.data();
    let version = file.version();
    let parts = Parts::new(data, version, budget)?;
    let mut book = settings(parts.get(SETTINGS), version);
    let title = from(data, TITLE, TITLE_ROOM);
    let title = decode(SHIFT_JIS, title.split(|&byte| byte == 0).next().unwrap_or_default());
    book.info.title = Some(title.trim().to_owned()).filter(|title| !title.is_empty());

    let mut reader = Reader {
        budget,
        version,
        tell: Teller::default(),
        size: book.size,
        pitch: book.pitch,
        fonts: fonts(parts.get(SETTINGS), version),
        looks: vec![(CharProps::default(), false)],
        known: HashMap::from([(Look::default(), 0)]),
    };
    if !parts.is_whole {
        reader.tell.lose(What::Damage, How::Dropped, 0);
    }
    if let Some(name) = book.font.as_mut() {
        *name = reader.fonts.get(&default_font(parts.get(SETTINGS))).cloned().unwrap_or_else(|| FONT.into());
        if let Some(better) = in_the_printer(name) {
            *name = better.into();
            reader.tell.lose(What::Font, How::Replaced, 0);
        }
    }
    for (part, what) in [(DRAWING, What::Object), (MACROS, What::Own)] {
        if !parts.get(part).is_empty() {
            reader.tell.lose(what, How::Dropped, 0);
        }
    }
    if says_number(parts.get(SETTINGS), version) {
        reader.tell.lose(What::Header, How::Dropped, 0);
    }
    let runs = Runs {
        looks: parts.get(LOOKS),
        lengths: if version == Version::Four { &[] } else { parts.get(RUNS) },
        next: 0,
        until: 0,
        look: [0; 4],
    };
    book.lines = reader.lines(parts.get(TEXT), runs)?;
    for (tag, own) in records(parts.get(FRAMES)) {
        match tag {
            0x4022 => {
                let lines = reader.lines(own.get(4..).unwrap_or_default(), Runs::NONE)?;
                book.notes = reader.notes(lines);
            }
            // Documents in frames.
            0x4102 => reader.tell.lose(What::Object, How::Dropped, 0),
            _ => {}
        }
    }
    book.looks = reader.looks.into_iter().map(|(props, _)| props).collect();
    book.losses = reader.tell.losses;
    Ok(book)
}

/// The records of a part: a number, the length with this head, and what it says.
fn records(data: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let (tag, length) = (word(rest, 0), usize::from(word(rest, 2)));
        let own = rest.get(4..length)?;
        rest = &rest[length..];
        Some((tag, own))
    })
}

fn record(data: &[u8], tag: u16) -> &[u8] {
    records(data).find(|(own, _)| *own == tag).map_or(&[], |(_, data)| data)
}

/// The page and its grid of letters.
fn settings(data: &[u8], version: Version) -> Book {
    let [height, width, left, right, top, bottom, halves, lines, pitch, letter, first] = match version {
        // A row of numbers.
        Version::Four => {
            let [height, width] = [21, 22].map(|at| word(data, 2 * at));
            let [first, _, left, right, top, bottom, halves, lines] =
                [24, 25, 26, 27, 28, 29, 30, 31].map(|at| word(data, 2 * at));
            let room = height.saturating_sub(top).saturating_sub(bottom);
            let pitch = room.checked_div(lines).unwrap_or(0);
            [height, width, left, right, top, bottom, halves, lines, pitch, 0, first]
        }
        _ => {
            let (paper, grid) = (record(data, 0x3061), record(data, 0x3062));
            let [height, width, left, right, top, bottom] = [2, 3, 4, 5, 6, 7].map(|at| word(paper, 2 * at));
            let [halves, lines, pitch, letter] = [1, 7, 8, 10].map(|at| word(grid, 2 * at));
            let first = word(record(data, 0x3069), 2);
            [height, width, left, right, top, bottom, halves, lines, pitch, letter, first]
        }
    };
    let of = |n: u16| Length::new(i64::from(n), FORTIETH);
    let is_said = height > 0 && width > 0;
    // A4, with the margins of a new document.
    let [height, width] = if is_said { [height, width] } else { [11880, 8400] };
    let [left, right, top, bottom] =
        if is_said { [left, right, top, bottom] } else { [1000, 1000, 1080, 1280] };
    let halves = if halves == 0 { 72 } else { halves };
    let text = of(width) - of(left) - of(right);
    let letter = size(if letter == 0 { SIZE } else { u32::from(letter) }, FORTIETH);
    let pitch = if pitch == 0 || lines == 0 { letter.scaled(3, 2) } else { of(pitch) };
    let margins = Sides { top: of(top), right: of(right), bottom: of(bottom), left: of(left) };
    Book {
        info: Info::default(),
        page: Page {
            width: of(width),
            height: of(height),
            margins,
            gutter: Length::ZERO,
            header: of(top).scaled(1, 2),
            footer: of(bottom).scaled(1, 2),
        },
        first_page: (first > 1).then_some(u32::from(first)),
        font: Some(FONT.into()),
        size: letter,
        pitch,
        column: text.max(Length::points(72)).scaled(1, i64::from(halves) * i64::from(HALF)),
        looks: Vec::new(),
        lines: Vec::new(),
        header: Vec::new(),
        notes: Vec::new(),
        frames: Vec::new(),
        pictures: Vec::new(),
        losses: Losses::default(),
    }
}

/// Whether the user gave the numbers of the pages a form. The one that is there from the start is in every document, and nothing
/// says whether it is shown.
fn says_number(data: &[u8], version: Version) -> bool {
    let form = record(data, 0x306a).get(4..).unwrap_or_default();
    let form = form.split(|&byte| byte == 0).next().unwrap_or_default();
    version != Version::Four && !form.is_empty() && !form.starts_with(b"- ? -")
}

/// The names of the fonts by their numbers.
fn fonts(data: &[u8], version: Version) -> HashMap<u16, Arc<str>> {
    const ENTRY: usize = 64;
    if version == Version::Four {
        return HashMap::new();
    }
    let list = record(data, 0x30a1).get(2..).unwrap_or_default();
    let mut all = HashMap::new();
    for entry in list.as_chunks::<ENTRY>().0 {
        let name = entry[32..].split(|&byte| byte == 0).next().unwrap_or_default();
        let name = decode(SHIFT_JIS, name);
        if !name.is_empty() {
            all.insert(word(entry, 2), Arc::from(&*name));
        }
    }
    all
}

/// The number of the font of the text.
fn default_font(data: &[u8]) -> u16 {
    word(record(data, 0x30b1), 2)
}

/// A font that has the letters of one that only a printer or the program itself had.
fn in_the_printer(name: &str) -> Option<&'static str> {
    let own = name.strip_prefix("ｼｽﾃﾑ")?;
    Some(if own.starts_with("ｺﾞ") { "ＭＳ ゴシック" } else { FONT })
}

/// Whether a byte is the first of two.
fn is_first(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9f | 0xe0..=0xfc)
}

/// The signs that are not in Shift JIS, as far as files show what they are.
fn own_sign(sign: u16) -> Option<char> {
    match sign {
        // The mark for a seal.
        0xf54b => Some('㊞'),
        0xf66d => Some('✓'),
        // Letters in circles.
        0xf8ae..=0xf8c7 => char::from_u32(u32::from('Ⓐ') + u32::from(sign - 0xf8ae)),
        _ => None,
    }
}

/// The feed to the next line: the whole, a part of it, or a measure of its own.
pub(crate) fn feed(value: u16, pitch: Length, unit: Unit) -> Option<Length> {
    let (part, whole) = match value {
        2 => (1, 2),
        3 => (1, 3),
        4 => (1, 4),
        5 => (2, 3),
        6 => (3, 4),
        0x8001.. => return Some(Length::new(i64::from(value & 0x7fff), unit)),
        _ => return None,
    };
    Some(pitch.scaled(part, whole))
}

impl Reader<'_> {
    /// The place of a look among the looks.
    fn look(&mut self, look: Look, at: usize) -> Result<usize, Error> {
        if let Some(&number) = self.known.get(&look) {
            return Ok(number);
        }
        self.budget.memory(size_of::<(Look, usize, CharProps)>())?;
        let mut is_lost = false;
        let mut props = CharProps::default();
        let [first, turned, colors, lines] = look.own;
        props.bold = (first & 0x10 != 0).then_some(true);
        props.italic = (first & 0x40 != 0).then_some(true);
        props.outline = (first & 0x80 != 0).then_some(true);
        is_lost |= turned & 3 != 0;
        if colors & 7 != 0 {
            props.color = Some(color(colors & 7));
        }
        props.strike = (colors & 0x40 != 0).then_some(strike(true));
        if lines & 0xf != 0 {
            props.underline = Some(underline(lines & 0xf));
        }
        if lines >> 4 != 0 {
            let own = color(colors >> 3 & 7);
            let grey = Color::Rgb(Rgb::from_bytes([0xd9; 3]));
            props.background = Some(if own == Color::Auto { grey } else { own });
        }
        if first & 0x20 != 0 {
            props.color = Some(Color::Rgb(Rgb::WHITE));
            props.background = Some(Color::Rgb(Rgb::BLACK));
        }
        if look.font != 0 {
            let name = self.fonts.get(&look.font).cloned();
            is_lost |= name.is_none();
            props.font = name.map(|name| in_the_printer(&name).map_or(name, Arc::from));
        }
        let form = look.form;
        if form & SIZED != 0 {
            props.size = Some(size(u32::from(form & 0x1ff), FORTIETH));
        } else if form & 0xff == QUARTER {
            props.position = Some(if form & RAISED != 0 { Position::Super } else { Position::Sub });
        } else if form & 0xff == WIDE | TALL {
            props.size = Some(self.size.scaled(2, 1));
        } else {
            is_lost |= form != 0;
        }
        self.looks.push((props, is_lost));
        let number = self.looks.len() - 1;
        self.known.insert(look, number);
        if is_lost {
            self.tell.lose(What::CharacterFormat, How::Dropped, at);
        }
        Ok(number)
    }

    fn write(&mut self, letters: &mut Letters, writer: &mut Writer, at: usize) -> Result<(), Error> {
        if letters.bytes.is_empty() {
            return Ok(());
        }
        let text = match letters.bytes[..] {
            // Rules between letters, that a PC-98 had there.
            [0x86, sign @ 0xa2..=0xed] => {
                char::from_u32(0x2500 + u32::from(sign - 0xa2)).unwrap_or_default().to_string()
            }
            _ => decode(SHIFT_JIS, &letters.bytes).into_owned(),
        };
        for _ in text.matches(UNKNOWN) {
            self.tell.lose(What::Character, How::Replaced, at);
        }
        writer.text(&text, letters.width, letters.look, self.budget)?;
        letters.bytes.clear();
        letters.width = 0;
        Ok(())
    }

    fn lines(&mut self, data: &[u8], mut runs: Runs<'_>) -> Result<Vec<Line>, Error> {
        let mut writer = Writer::default();
        self.stretch(data, &mut runs, 0, &mut writer)?;
        writer.finish(self.budget)
    }

    /// Reads a stretch of text. Those in fields are in one.
    fn stretch(
        &mut self,
        data: &[u8],
        runs: &mut Runs<'_>,
        start: usize,
        writer: &mut Writer,
    ) -> Result<(), Error> {
        self.budget.work(data.len())?;
        let mut letters = Letters::default();
        // What was said of the next letter.
        let (mut font, mut form) = (0, 0);
        let mut at = 0;
        while let Some(&byte) = data.get(at) {
            let place = start + at;
            let own = runs.at(place);
            let is_letter = (0x20..0xfd).contains(&byte);
            if !is_letter && !matches!(byte, 0x11 | 0x12 | 0x1d) {
                self.write(&mut letters, writer, place)?;
            }
            let after = match byte {
                0x11 => {
                    font = word(data, at + 1);
                    3
                }
                0x12 => {
                    form = word(data, at + 1);
                    3
                }
                0x1d => {
                    form = match data.get(at + 1) {
                        Some(0x15) => QUARTER | RAISED,
                        Some(0x14) => QUARTER,
                        Some(&own) => u16::from(own & 2) | if own & 8 != 0 { TALL } else { 0 },
                        None => 0,
                    };
                    2
                }
                0x1c => {
                    let sign = own_sign(word(data, at + 1).swap_bytes());
                    if sign.is_none() {
                        self.tell.lose(What::Character, How::Replaced, place);
                    }
                    let look = self.look(Look { own, font, form }, place)?;
                    let text = sign.unwrap_or(char::REPLACEMENT_CHARACTER).to_string();
                    writer.text(&text, 2 * HALF, look, self.budget)?;
                    3
                }
                0x1e => self.field(&data[at..], own, writer, place)?,
                0x1f => {
                    let length = usize::from(word(data, at + 1).swap_bytes()).max(3);
                    self.about_line(from(data, at + 3, length - 3), writer, place)?;
                    length
                }
                0xfd => {
                    let sign = data.get(at + 1).copied().unwrap_or_default();
                    let width = if sign & 0x80 != 0 { 2 * HALF } else { HALF };
                    self.sign(rules(sign, own), width, writer)?;
                    2
                }
                0xfe => {
                    let end = match data.get(at + 1) {
                        Some(0x42) => End::Page,
                        Some(0x49) => End::Note,
                        Some(0x41..=0x4f) => End::Paragraph,
                        _ => {
                            self.tell.lose(What::Unknown, How::Dropped, place);
                            at += 2;
                            continue;
                        }
                    };
                    writer.end(end, self.budget)?;
                    2
                }
                b'\t' => {
                    let width = TAB - writer.at() % TAB;
                    writer.thing(Thing::Tab, width, 0, self.budget)?;
                    1
                }
                0..0x20 => {
                    self.tell.lose(What::Unknown, How::Dropped, place);
                    1
                }
                _ => {
                    let look = self.look(Look { own, font, form }, place)?;
                    // Signs that only a PC-98 had are written by themselves.
                    if look != letters.look || byte == 0x86 || letters.bytes.first() == Some(&0x86) {
                        self.write(&mut letters, writer, place)?;
                        letters.look = look;
                    }
                    let count = if is_first(byte) && data.len() > at + 1 { 2 } else { 1 };
                    let bytes = from(data, at, count);
                    self.budget.memory(count)?;
                    letters.bytes.extend_from_slice(bytes);
                    let is_wide = form & SIZED == 0 && form & WIDE != 0;
                    letters.width += count as Column * HALF * if is_wide { 2 } else { 1 };
                    count
                }
            };
            if !matches!(byte, 0x11 | 0x12 | 0x1d) {
                (font, form) = (0, 0);
            }
            at += after;
        }
        self.write(&mut letters, writer, start + at)
    }

    /// Puts the rules of a sign on the line.
    fn sign(&mut self, rules: [Option<Border>; 4], width: Column, writer: &mut Writer) -> Result<(), Error> {
        let start = writer.at();
        let (middle, end) = (start.saturating_add(width / 2), start.saturating_add(width));
        let [down, up, right, left] = rules;
        if let Some(left) = left {
            writer.across(start, middle, Thing::Across, left, self.budget)?;
        }
        if up.is_some() || down.is_some() {
            writer.go(middle);
            writer.thing(Thing::Upright(up, down), 0, 0, self.budget)?;
        }
        if let Some(right) = right {
            writer.across(middle, end, Thing::Across, right, self.budget)?;
        }
        writer.go(end);
        Ok(())
    }

    /// Something in the text that is more than letters. It says how long it is, how many columns it takes, and mostly has the text
    /// that is shown for it.
    fn field(
        &mut self,
        data: &[u8],
        own: [u8; 4],
        writer: &mut Writer,
        place: usize,
    ) -> Result<usize, Error> {
        /// The head of the text in it.
        const INNER: usize = 12;
        let length = usize::from(word(data, 2)).max(2);
        let field = from(data, 0, length);
        let columns = Column::from(word(field, 4)) * HALF;
        let start = writer.at();
        let mut runs = Runs { look: own, ..Runs::NONE };
        match data.get(1) {
            // Text that is spread over a room.
            Some(4) if self.version != Version::Four => {
                let inner = field.get(12 + INNER..).unwrap_or_default();
                self.stretch(inner, &mut runs, place, writer)?;
                writer.go(start.saturating_add(columns));
                self.tell.lose(What::CharacterFormat, How::Dropped, place);
            }
            Some(5) if self.version != Version::Four => {
                writer.thing(Thing::Note(long(field, 26)), columns, 0, self.budget)?;
            }
            // A button that starts a macro. What it is called stands behind what it does.
            Some(7) if self.version != Version::Four => {
                let inner = usize::from(word(field, 28)).saturating_add(30);
                let is_button = word(field, 26) == u16::MAX && field.len() > inner + INNER;
                if is_button {
                    self.stretch(&field[inner + INNER..], &mut runs, place, writer)?;
                }
                let how = if is_button { How::Replaced } else { How::Dropped };
                self.tell.lose(What::Object, how, place);
                writer.go(start.saturating_add(columns));
            }
            // Where a frame hangs.
            Some(1) => self.tell.lose(What::Object, How::Dropped, place),
            // Something for a list of contents or an index.
            Some(0) => self.tell.lose(What::Own, How::Dropped, place),
            _ => self.tell.lose(What::Unknown, How::Dropped, place),
        }
        Ok(length)
    }

    /// What stands before a line: a list of things, each with its length.
    fn about_line(&mut self, data: &[u8], writer: &mut Writer, place: usize) -> Result<(), Error> {
        let mut rest = data.get(1..).unwrap_or_default();
        while let [kind, length, own @ ..] = rest {
            let (own, after) = own.split_at(own.len().min(usize::from(*length)));
            rest = after;
            match (kind, own) {
                // With rules.
                (0 | 1, _) => {}
                (4, [_, _, low, high]) => {
                    writer.line().pitch = feed(u16::from_le_bytes([*low, *high]), self.pitch, FORTIETH)
                }
                (5, [first, others]) => {
                    writer.line().indents = Some((Column::from(*first) * HALF, Column::from(*others) * HALF));
                }
                // Rules between this line and the next: a sign for each half letter.
                (2, _) => {
                    for (at, &sign) in (0..).zip(own) {
                        let (start, end) = (at * HALF, (at + 1) * HALF);
                        let middle = start + HALF / 2;
                        let [_, _, right, left] = rules(sign, [0; 4]);
                        for (from, to, rule) in [(start, middle, left), (middle, end, right)] {
                            if let Some(rule) = rule {
                                writer.across(from, to, Thing::Below, rule, self.budget)?;
                            }
                        }
                    }
                }
                (12, [2]) => writer.line().alignment = Some(Alignment::Center),
                (12, [3]) => writer.line().alignment = Some(Alignment::Right),
                (12, [0 | 1]) => {}
                // A remark that is not printed.
                (10, _) => self.tell.lose(What::Comment, How::Replaced, place),
                _ => self.tell.lose(What::ParagraphFormat, How::Dropped, place),
            }
        }
        Ok(())
    }

    /// Notes stand one behind the other. Each starts with its own number.
    fn notes(&mut self, lines: Vec<Line>) -> Vec<(u32, Vec<Line>)> {
        let mut all: Vec<(u32, Vec<Line>)> = Vec::new();
        let mut starts = true;
        for mut line in lines {
            if starts {
                let number = line.pieces.iter().position(|piece| matches!(piece.thing, Thing::Note(_)));
                let number = match number.map(|at| line.pieces.remove(at).thing) {
                    Some(Thing::Note(number)) => number,
                    _ => 0,
                };
                all.push((number, Vec::new()));
            }
            starts = line.end == End::Note;
            if let Some((_, own)) = all.last_mut() {
                own.push(line);
            }
        }
        all
    }
}

/// The kinds of the rules that go down, up, right and left from a sign. Which there are stands in the sign, and of what kind each
/// is in its look; versions 3 and 4 have one kind.
fn rules(sign: u8, look: [u8; 4]) -> [Option<Border>; 4] {
    let mut bit = 1;
    look.map(|stroke| {
        let is_there = sign & bit != 0;
        bit <<= 1;
        let kind = (stroke & 0xf).max(1);
        if is_there { border(kind, color(stroke >> 4 & 7)) } else { None }
    })
}
