//! Versions 1 to 3: lines with codes, as they stand on the screen.
//!
//! What stands above a line comes before it and what stands below it after it, each a line of its own of which the columns count.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, Unit, What};
use docmeleon_text::{Alignment, LineSpacing, Lines, Page, ParaProps, Sides, TabKind, TabLeader, TabStop};

use crate::file::File;
use crate::model::{Band, Book, Column, Item, Kind, Para, Pitch, STEPS, Sign, pay};
use crate::signs::{Face, Set};

/// The keys that choose a font, the first for font 1.
const FONT_KEYS: &[u8] = b"1234567890!\"#$%&'()*";
/// The fonts of a file that names none.
const FONTS: [&[u8]; 14] = [
    b"STANDARD",
    b"SMALL",
    b"ITALIC",
    b"BOLD",
    b"COMPUTER",
    b"SYMBOL",
    b"GREEK",
    b"LINEDRAW",
    b"MATHI",
    b"MATHII",
    b"UNDERLIN",
    b"ORATOR",
    b"SCRIPT",
    b"GOTHIC",
];
/// Letters are as wide as on a typewriter.
const PITCH: Pitch = Pitch::PICA;
/// What the numbers of the page count.
const HALF_LINE: Unit = Unit::per_inch(12);
/// The paper of nearly all of them, and what they are if nothing is said.
const PAPER: (Length, Length) = (Length::points(612), Length::points(792));
const LONG_PAPER: Length = Length::points(842);
const EDGE: u32 = 10;
const WIDTH: usize = 66;
/// No printer prints closer to the edge than this.
const LEAST: Length = Length::points(18);
/// A page that is so much shorter than others was ended by the writer.
const FULL: (usize, usize) = (3, 4);

/// Which part of a file lines are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Main,
    Band(Band),
    /// The line above footnotes.
    Separator,
    Note(u8),
}

/// A sign in a line.
#[derive(Clone, Copy, Debug)]
enum Code {
    Sign(Sign),
    /// Room that the program made, with a letter that fills it.
    Room(u8),
}

/// A line, or half a line above or below one.
#[derive(Clone, Debug, Default)]
struct Row {
    place: usize,
    columns: Vec<(usize, Code)>,
    /// Text starts at these columns, or ends there.
    stops: Vec<(usize, TabKind)>,
    /// How often it says that text is in the middle: at the start for text at the right too.
    centers: usize,
    is_from_right: bool,
    ends_para: bool,
    ends_page: bool,
    /// The hyphen at the end came with the end of the line.
    has_hyphen: bool,
    /// One stays that did not.
    keeps_hyphen: bool,
}

pub(crate) fn read(file: &File<'_>, budget: &mut Budget) -> Result<Book, Error> {
    let mut book = Book {
        fonts: vec![None; FONT_KEYS.len() + 1],
        set: Set::Page(437),
        page: Page::default(),
        pitch: PITCH,
        first_page: None,
        first_note: None,
        author: None,
        styles: Vec::new(),
        main: Vec::new(),
        bands: Vec::new(),
        notes: Vec::new(),
        losses: Losses::new(),
    };
    let mut setup = Setup::default();
    let mut lines = file.lines().peekable();
    if let Some((_, first)) = lines.next() {
        // The Czech versions say theirs in their own language.
        if first.windows(5).any(|word| word == b"Verze") {
            book.set = Set::Kamenicky;
        }
    }
    while let Some((_, line)) = lines.next_if(|(_, line)| matches!(line, [b'\\', b'U' | b'p', ..])) {
        match line {
            [_, b'U', key, name @ ..] => {
                if let Some(font) = font(*key) {
                    book.fonts[usize::from(font)] = Some(Face::of(name.trim_ascii()));
                }
            }
            [_, _, a, b, value @ ..] => setup.take([*a, *b], value),
            _ => {}
        }
    }
    if book.fonts.iter().all(Option::is_none) {
        for (font, name) in book.fonts.iter_mut().skip(1).zip(FONTS) {
            *font = Some(Face::of(name));
        }
    }
    book.page = setup.page();
    book.first_page = setup.first_page.filter(|&number| number != 1);

    let width = match setup.width {
        // It is the number of the last column.
        Some(width) if width > 0 => width as usize + 1,
        _ => usual_width(file, budget)?.unwrap_or(WIDTH),
    };
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        font: 1,
        width,
        above: Vec::new(),
        line: None,
        below: Vec::new(),
        lines: Vec::new(),
        paras: Vec::new(),
        height: 0,
        heights: Vec::new(),
    };
    let mut section = Section::Main;
    let mut starts = true;
    for (place, line) in lines {
        let next = section_of(line).filter(|_| starts);
        starts = false;
        if let Some(next) = next {
            section = next;
        } else if line == b"\\=" {
            let paras = reader.rest(section == Section::Main)?;
            take(&mut book, section, paras);
            section = Section::Main;
            starts = true;
        } else {
            reader.row(place, line)?;
        }
    }
    let paras = reader.rest(section == Section::Main)?;
    take(&mut book, section, paras);
    book.losses = reader.losses;
    Ok(book)
}

/// Puts the paragraphs of a section where they belong.
fn take(book: &mut Book, section: Section, paras: Vec<Para>) {
    match section {
        Section::Main => book.main.extend(paras),
        Section::Band(band) => book.bands.push((band, paras)),
        Section::Note(mark) => book.notes.push((mark, paras)),
        // Every program has a line of its own there.
        Section::Separator => {}
    }
}

fn section_of(line: &[u8]) -> Option<Section> {
    match *line {
        [b'\\', what @ (b'H' | b'F'), pages] => Some(Section::Band(Band { is_footer: what == b'F', pages })),
        [b'\\', b'S'] => Some(Section::Separator),
        [b'\\', b'N', mark] => Some(Section::Note(mark)),
        _ => None,
    }
}

/// The number of the font that a key chooses.
fn font(key: u8) -> Option<u8> {
    match key {
        // Version 2 has letters for them from font 11 on.
        b'a'..=b'j' => Some(key - b'a' + 11),
        _ => FONT_KEYS.iter().position(|own| *own == key).map(|at| at as u8 + 1),
    }
}

/// How many columns the lines have that the program filled, if nearly all have as many.
fn usual_width(file: &File<'_>, budget: &mut Budget) -> Result<Option<usize>, Error> {
    let mut counts = BTreeMap::new();
    let mut all = 0;
    for (_, line) in file.lines() {
        budget.work(line.len())?;
        // Room in the middle of a line that does not end a paragraph.
        let mut columns = 0;
        let mut text = 0;
        let mut is_filled = false;
        let mut has_room = false;
        let mut at = 0;
        while let Some(&byte) = line.get(at) {
            at += 1;
            let code = if byte == b'\\' { line.get(at).copied() } else { None };
            at += usize::from(code.is_some());
            match code {
                Some(b' ') => {
                    columns += 1;
                    has_room = text > 0;
                }
                Some(b'+' | b'-' | b',' | b'^' | b'[' | b']' | b'/' | b'U' | b'p') => {
                    is_filled = false;
                    break;
                }
                Some(b'\\' | b'@' | b'F') | None => {
                    columns += 1;
                    if byte != b' ' {
                        is_filled |= has_room;
                        text = columns;
                    }
                    at += usize::from(code == Some(b'F'));
                }
                Some(_) => {}
            }
        }
        if is_filled {
            all += 1;
            *counts.entry(text).or_insert(0) += 1;
        }
    }
    let most = counts.into_iter().max_by_key(|(_, count)| *count);
    Ok(most.filter(|(_, count)| *count >= 3 && count * 2 > all).map(|(width, _)| width))
}

/// What is said of the page.
#[derive(Default)]
struct Setup {
    height: Option<u32>,
    left: Option<u32>,
    width: Option<u32>,
    top: Option<u32>,
    bottom: Option<u32>,
    first_page: Option<u32>,
}

impl Setup {
    fn take(&mut self, name: [u8; 2], value: &[u8]) {
        let value = std::str::from_utf8(value.trim_ascii()).ok().and_then(|value| value.parse().ok());
        // No page has so many columns or lines.
        let Some(value) = value.filter(|&value: &u32| value < 1000) else { return };
        let place = match &name {
            b"PL" => &mut self.height,
            b"LM" => &mut self.left,
            b"RM" => &mut self.width,
            b"TM" => &mut self.top,
            b"BM" => &mut self.bottom,
            b"PS" => &mut self.first_page,
            _ => return,
        };
        *place = Some(value);
    }

    fn page(&self) -> Page {
        let (width, usual) = PAPER;
        let lines = |count: u32| Length::new(count.into(), HALF_LINE);
        let height = match self.height {
            Some(count @ 138..) => lines(count).max(LONG_PAPER),
            // The program counts what the printer prints.
            None | Some(0..36 | 120..) => usual,
            Some(count) => lines(count),
        };
        let left = PITCH.columns(self.left.unwrap_or(EDGE) as usize);
        let text =
            PITCH.columns(self.width.filter(|&width| width > 0).map_or(WIDTH, |width| width as usize + 1));
        let [top, bottom] = [self.top, self.bottom].map(|count| {
            let room = lines(count.unwrap_or(0)).max(LEAST);
            if room.scaled(3, 1) > height { LEAST } else { room }
        });
        Page {
            width: width.max(left + text + LEAST),
            height,
            margins: Sides { top, right: (width - left - text).max(LEAST), bottom, left },
            header: top,
            footer: bottom,
            ..Page::default()
        }
    }
}

struct Reader<'b> {
    budget: &'b mut Budget,
    losses: Losses,
    font: u8,
    /// How many columns a line has.
    width: usize,
    above: Vec<Row>,
    line: Option<Row>,
    below: Vec<Row>,
    /// The lines of the paragraph that did not end yet.
    lines: Vec<Line>,
    paras: Vec<Para>,
    /// How many halves of lines there are on this page up to here.
    height: usize,
    /// Those of whole pages, each with the paragraph that is the last of it if it ends there.
    heights: Vec<(usize, Option<usize>)>,
}

/// A line with what is above and below it.
#[derive(Clone, Debug)]
struct Line {
    row: Row,
    columns: Vec<Column>,
    /// How many halves of a line it takes.
    height: usize,
}

impl Reader<'_> {
    fn row(&mut self, place: usize, line: &[u8]) -> Result<(), Error> {
        self.budget.work(line.len())?;
        match line {
            [b'\\', b'+', rest @ ..] => {
                self.line()?;
                let row = self.codes(place + 2, rest)?;
                self.above.push(row);
            }
            [b'\\', b'-', rest @ ..] => {
                let row = self.codes(place + 2, rest)?;
                self.below.push(row);
            }
            _ => {
                self.line()?;
                self.line = Some(self.codes(place, line)?);
            }
        }
        Ok(())
    }

    fn codes(&mut self, from: usize, line: &[u8]) -> Result<Row, Error> {
        pay::<(usize, Code)>(self.budget, line.len())?;
        let mut row = Row { place: from, ..Row::default() };
        let mut at = 0;
        while let Some(&byte) = line.get(at) {
            let place = from + at;
            at += 1;
            if byte != b'\\' {
                match byte {
                    // The next page begins here for the printer.
                    0x0c => {}
                    0..0x20 => self.losses.add(What::Unknown, How::Dropped, Place::Byte(place as u64)),
                    _ => row.columns.push((place, Code::Sign(Sign::Key { key: byte, font: self.font }))),
                }
                continue;
            }
            let code = line.get(at).copied();
            at += 1;
            let column = row.columns.len();
            match code {
                Some(b' ' | b'.' | b'-' | b'=') => {
                    row.columns.push((place, Code::Room(code.unwrap_or(b' '))));
                }
                Some(b'\\') => {
                    row.columns.push((place, Code::Sign(Sign::Key { key: b'\\', font: self.font })));
                }
                Some(b'@') => row.columns.push((place, Code::Sign(Sign::PageNumber))),
                Some(b'F') => {
                    let mark = line.get(at).copied().unwrap_or(b'!');
                    at += 1;
                    row.columns.push((place, Code::Sign(Sign::Note(mark))));
                }
                Some(b',') => row.ends_para = true,
                Some(b'/') => row.ends_page = true,
                Some(b'^') => row.centers += 1,
                Some(b'[') => {
                    // It is the last column of the room before the text.
                    let letter = match row.columns.last() {
                        Some((_, Code::Room(letter))) => *letter,
                        _ => b' ',
                    };
                    row.columns.push((place, Code::Room(letter)));
                    row.stops.push((column + 1, TabKind::Left));
                }
                Some(b']') => {
                    // Text ends here, or has this letter below the stop.
                    let letter = line.get(at).copied();
                    at += if letter == Some(b'\\') { 2 } else { 1 };
                    let is_letter = |&(_, code): &(usize, Code)| matches!(code, Code::Sign(Sign::Key { key, .. }) if Some(key) == letter);
                    let decimal = letter.filter(|letter| matches!(letter, b'.' | b','));
                    let found = decimal.and_then(|_| row.columns.iter().rposition(is_letter));
                    let room = row.columns.iter().rposition(|(_, code)| matches!(code, Code::Room(_)));
                    row.stops.push(match found.filter(|&found| room.is_none_or(|room| room < found)) {
                        Some(found) => (found, TabKind::Decimal),
                        None => (column, TabKind::Right),
                    });
                }
                Some(b'A') => row.has_hyphen = true,
                Some(b'B') => row.keeps_hyphen = true,
                Some(b'_') => row.is_from_right = true,
                Some(key) if font(key).is_some() => self.font = font(key).unwrap_or(1),
                _ => self.losses.add(What::Unknown, How::Dropped, Place::Byte(place as u64)),
            }
        }
        Ok(row)
    }

    /// Ends the line that is there, if there is one.
    fn line(&mut self) -> Result<(), Error> {
        if self.line.is_none() && self.below.is_empty() {
            return Ok(());
        }
        let row = self.line.take().unwrap_or_default();
        let above = std::mem::take(&mut self.above);
        let below = std::mem::take(&mut self.below);
        let height = above.len() + 1 + below.len();
        self.height += height;
        let mut columns: Vec<Column> = Vec::new();
        pay::<Column>(self.budget, row.columns.len())?;
        for &(place, code) in &row.columns {
            let sign = match code {
                Code::Sign(sign) => Some(sign),
                Code::Room(_) => None,
            };
            columns.push(Column { place, sign, over: Vec::new() });
        }
        let half = STEPS / 2;
        let count = above.len() as i16;
        let above = above.into_iter().zip(0i16..).map(|(row, at)| (half * (count - at), row));
        let below = below.into_iter().zip(1i16..).map(|(row, at)| (-half * at, row));
        let (mut ends_page, mut centers) = (row.ends_page, row.centers);
        let mut ends_para = row.ends_para;
        for (level, other) in above.chain(below) {
            ends_page |= other.ends_page;
            centers = centers.max(other.centers);
            ends_para |= other.ends_para;
            for (at, &(place, code)) in other.columns.iter().enumerate() {
                let Code::Sign(sign) = code else { continue };
                if sign.is_blank() {
                    continue;
                }
                if at >= columns.len() {
                    pay::<Column>(self.budget, at + 1 - columns.len())?;
                    columns.resize(at + 1, Column { place, ..Column::default() });
                }
                pay::<(i16, Sign)>(self.budget, 1)?;
                columns[at].over.push((level, sign));
            }
        }
        self.lines.push(Line { row: Row { centers, ends_page, ends_para, ..row }, columns, height });
        if ends_para {
            self.para()?;
        }
        if ends_page {
            let last = self.lines.is_empty().then(|| self.paras.len().checked_sub(1)).flatten();
            self.heights.push((std::mem::take(&mut self.height), last));
        }
        Ok(())
    }

    /// Ends the paragraph, if there is one.
    fn para(&mut self) -> Result<(), Error> {
        let mut lines = std::mem::take(&mut self.lines);
        let Some(first) = lines.first() else { return Ok(()) };
        let place = first.row.place;
        let centers = lines.iter().map(|line| line.row.centers).max().unwrap_or(0);
        let is_centered = centers > 0;
        let is_from_right = lines.iter().any(|line| line.row.is_from_right);
        let height = lines.iter().map(|line| line.height).min().unwrap_or(2);
        let mut props = ParaProps {
            line_spacing: (height > 2).then(|| LineSpacing::Multiple(Lines::new(height as u32, 2))),
            right_to_left: is_from_right.then_some(true),
            ..ParaProps::default()
        };
        // Where the lines start: the first one, and the others.
        let starts: Vec<usize> = lines.iter().map(|line| start(&line.columns)).collect();
        let others = starts[1..].iter().copied().min();
        let mut tabs = Vec::new();
        let mut is_justified = false;
        if is_centered {
            // Text at the right has the mark only before it, and ends where the lines do.
            let is_blank = |column: &&Column| column.is_blank() && column.over.is_empty();
            let end =
                |line: &Line| line.columns.len() - line.columns.iter().rev().take_while(is_blank).count();
            let is_right = centers == 1 && lines.iter().all(|line| end(line) + 1 >= self.width);
            props.alignment = Some(if is_right { Alignment::Right } else { Alignment::Center });
        } else {
            let left = others.unwrap_or(starts[0]);
            let length = |count| PITCH.columns(count);
            props.left = (left > 0).then(|| length(left));
            props.first_line = (starts[0] != left).then(|| length(starts[0]) - length(left));
        }
        let mut items = Vec::new();
        let count = lines.len();
        // How long the first word of each line is.
        let words: Vec<usize> =
            lines.iter().zip(&starts).map(|(line, &start)| word(&line.columns[start..])).collect();
        for (number, line) in lines.iter_mut().enumerate() {
            let next = words.get(number + 1).copied().unwrap_or(0);
            let cut = match (is_centered, number) {
                (true, _) | (_, 0) => starts[number],
                _ => others.unwrap_or(0),
            };
            is_justified |= self.columns(line, cut, is_centered, &mut items, &mut tabs)?;
            if number + 1 < count {
                self.join(line, next, is_centered, &mut items);
            }
        }
        if is_justified {
            props.alignment = Some(Alignment::Justify);
        }
        tabs.sort_unstable_by_key(|stop: &TabStop| stop.position);
        tabs.dedup_by_key(|stop| stop.position);
        props.tabs = (!tabs.is_empty()).then_some(tabs);
        pay::<Para>(self.budget, 1)?;
        self.paras.push(Para { place, kind: Kind::Text, style: None, props, items, ends_page: false });
        Ok(())
    }

    /// Puts the end of a line before the next one of the same paragraph.
    fn join(&mut self, line: &Line, next: usize, is_centered: bool, items: &mut Vec<Item>) {
        let is_hyphen = |column: &Column| matches!(column.sign, Some(Sign::Key { key: b'-', .. }));
        let is_blank = |column: &Column| column.is_blank() && column.over.is_empty();
        // One that the writer made is followed by a blank that says nothing.
        if let [.., Item::Column(hyphen), Item::Column(blank)] = &items[..]
            && is_hyphen(hyphen)
            && is_blank(blank)
        {
            items.pop();
        }
        let last = items.last();
        let ends_blank = matches!(last, Some(Item::Column(column)) if is_blank(column));
        if line.row.has_hyphen {
            if matches!(last, Some(Item::Column(column)) if is_hyphen(column)) {
                items.pop();
            }
        } else if is_centered {
            items.push(Item::LineEnd);
        } else if !line.row.keeps_hyphen && !line.columns.is_empty() {
            let ends_with_hyphen = matches!(last, Some(Item::Column(column)) if is_hyphen(column));
            let is_blank = |column: &&Column| is_blank(column);
            let blanks = line.columns.iter().rev().take_while(is_blank).count();
            // The next word would have stood here.
            if line.columns.len() - blanks + 1 + next <= self.width {
                items.push(Item::LineEnd);
                return;
            }
            if !ends_with_hyphen && !ends_blank {
                items.push(Item::Column(Column { place: line.row.place, ..Column::default() }));
            }
        }
        if !is_centered {
            items.push(Item::SoftEnd);
        }
    }

    /// The columns of a line from one on, with the room that the program made as what it stands for. Whether that was made in the
    /// middle of a line to fill it.
    fn columns(
        &mut self,
        line: &mut Line,
        cut: usize,
        is_centered: bool,
        items: &mut Vec<Item>,
        tabs: &mut Vec<TabStop>,
    ) -> Result<bool, Error> {
        let mut fills = false;
        let columns = std::mem::take(&mut line.columns);
        let is_blank = |column: &Column| column.is_blank() && column.over.is_empty();
        let end = columns.iter().rposition(|column| !is_blank(column)).map_or(0, |at| at + 1);
        let codes = &line.row.columns;
        let leader = |at: usize| match codes.get(at) {
            Some((_, Code::Room(letter))) => Some(*letter),
            _ => None,
        };
        pay::<Item>(self.budget, columns.len())?;
        let mut at = cut.min(columns.len());
        while at < columns.len() {
            let room = columns[at..].iter().zip(at..);
            let room =
                room.take_while(|(column, at)| leader(*at).is_some() && column.over.is_empty()).count();
            if room == 0 {
                items.push(Item::Column(columns[at].clone()));
                at += 1;
                continue;
            }
            let next = at + room;
            // A stop at the end of the room is for text that starts there, and one behind it for text that ends there.
            let stop = line.row.stops.iter().find(|(stop, kind)| match kind {
                TabKind::Left => *stop == next,
                _ => *stop >= next && !(next..*stop).any(|at| leader(at).is_some()),
            });
            if let Some(&(to, kind)) = stop.filter(|_| !is_centered) {
                let leader = match leader(at) {
                    Some(b'.') => TabLeader::Dots,
                    Some(b'-') => TabLeader::Hyphens,
                    Some(b'=') => TabLeader::Equals,
                    _ => TabLeader::None,
                };
                items.push(Item::Tab(room));
                pay::<TabStop>(self.budget, 1)?;
                tabs.push(TabStop { position: PITCH.columns(to), kind, leader });
            } else if at < end {
                let is_beside_blank = |at: Option<usize>| {
                    at.and_then(|at| columns.get(at))
                        .is_some_and(|column| is_blank(column) && column.sign.is_some())
                };
                let is_filled = !is_centered && !line.row.ends_para;
                fills |= is_filled && next < end;
                // In a line that was not filled it is as wide as it is.
                if !is_filled || !is_beside_blank(at.checked_sub(1)) && !is_beside_blank(Some(next)) {
                    let place = columns[at].place;
                    let blank = Column { place, ..Column::default() };
                    let letter = leader(at).filter(|&letter| letter != b' ');
                    let count = if letter.is_some() || !is_filled { room } else { 1 };
                    let sign = letter.map(|key| Sign::Key { key, font: 1 });
                    items.extend((0..count).map(|_| Item::Column(Column { sign, ..blank.clone() })));
                }
            }
            at = next;
        }
        line.columns = columns;
        Ok(fills)
    }

    /// Ends all that did not end yet, and gives the paragraphs.
    fn rest(&mut self, has_pages: bool) -> Result<Vec<Para>, Error> {
        self.line()?;
        if !self.above.is_empty() {
            // Something above a line that is not there.
            self.line = Some(Row::default());
            self.line()?;
        }
        self.para()?;
        let mut paras = std::mem::take(&mut self.paras);
        let heights = std::mem::take(&mut self.heights);
        self.height = 0;
        if has_pages {
            let most = heights.iter().map(|(height, _)| *height).max().unwrap_or(0);
            for (height, last) in heights {
                let is_short = (height * FULL.1).cmp(&(most * FULL.0)) == Ordering::Less;
                if let Some(para) = last.filter(|_| is_short).and_then(|last| paras.get_mut(last)) {
                    para.ends_page = true;
                }
            }
        }
        Ok(paras)
    }
}

/// How many columns the word has that comes first.
fn word(columns: &[Column]) -> usize {
    columns.iter().take_while(|column| !column.is_blank() || !column.over.is_empty()).count()
}

/// How many columns at the start of a line are blank.
fn start(columns: &[Column]) -> usize {
    let is_blank = |column: &&Column| column.is_blank() && column.over.is_empty();
    let count = columns.iter().take_while(is_blank).count();
    if count == columns.len() { 0 } else { count }
}
