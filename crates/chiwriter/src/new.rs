//! Version 4: lists in brackets.

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, Unit, What};
use docmeleon_text::{Alignment, LineSpacing, Lines, Page, ParaProps, Sides};

use crate::file::{File, Node, Part};
use crate::model::{
    Band, Book, Column, Grid, GridCell, GridColumn, Item, Kind, NUMBERS, Para, Pitch, RubberBand, Sign, pay,
};
use crate::signs::{Face, Set};

/// The font that text starts with.
const FIRST_FONT: u8 = 1;
/// The code page of most of them.
const PAGE: u16 = 850;
/// `(SPACE 3)` is one line, and each more is half a half of it.
const ONE_LINE: i32 = 3;
/// What stands after the name of who the program belongs to.
const AFTER_NAME: &[u8] = b"!@#$%";
/// The style of what has none.
const NO_STYLE: &[u8] = b"<Default>";

pub(crate) fn read(file: &File<'_>, budget: &mut Budget) -> Result<Book, Error> {
    let (roots, broken) = file.nodes(budget)?;
    let find = |name: &[u8]| roots.iter().find(|node| node.name == name);
    let doc = find(b"DOC");
    let said = |name: &[u8]| doc.and_then(|doc| doc.node(name));
    let number = |name: &[u8]| said(name).and_then(|node| u32::try_from(node.number(0)?).ok());
    let mut book = Book {
        fonts: Vec::new(),
        set: Set::Page(number(b"CODEPAGE").and_then(|page| u16::try_from(page).ok()).unwrap_or(PAGE)),
        page: Page::default(),
        pitch: match (number(b"DPC"), number(b"DPI")) {
            // From 5 to 30 letters to the inch.
            (Some(parts @ 1..=600), Some(per_inch @ 1..=6000)) if (5..=30).contains(&(per_inch / parts)) => {
                Pitch { parts, per_inch }
            }
            _ => Pitch::PICA,
        },
        first_page: number(b"PGSTART").filter(|&number| number != 1),
        first_note: number(b"FNSTART").filter(|&number| number != 1),
        author: None,
        styles: Vec::new(),
        main: Vec::new(),
        bands: Vec::new(),
        notes: Vec::new(),
        losses: Losses::new(),
    };
    book.author = said(b"USER").map(|node| {
        let name = node.text();
        plain(name.strip_suffix(AFTER_NAME).unwrap_or(name).trim_ascii(), book.set)
    });
    let mut words = find(b"FONT").into_iter().flat_map(Node::words);
    while let (Some(number), Some(name)) = (words.next(), words.next()) {
        let number = std::str::from_utf8(number).ok().and_then(|number| number.parse::<u8>().ok());
        if let Some(number) = number.map(usize::from) {
            if book.fonts.len() <= number {
                book.fonts.resize(number + 1, None);
            }
            book.fonts[number] = Some(Face::of(name));
        }
    }
    let mut reader = Reader { budget, losses: Losses::new(), pitch: book.pitch, names: Vec::new() };
    let length = |name: &[u8]| said(name).and_then(|node| reader.length(node));
    let usual = Length::points(72);
    let edge = |name: &[u8], of: Length| {
        length(name).filter(|&edge| edge >= Length::ZERO && edge.scaled(5, 2) < of).unwrap_or(usual)
    };
    let side = |name: &[u8], usual| length(name).filter(|&side| side >= Length::points(72)).unwrap_or(usual);
    let (width, height) = (side(b"PWID", Length::points(612)), side(b"PLEN", Length::points(792)));
    let [top, bottom] = [b"TOP", b"BOT"].map(|name| edge(name, height));
    book.page = Page {
        width,
        height,
        margins: Sides { top, right: edge(b"RGT", width), bottom, left: edge(b"LFT", width) },
        header: top,
        footer: bottom,
        ..Page::default()
    };
    for style in find(b"STYLESHEET").into_iter().flat_map(Node::nodes).filter(|node| node.name == b"STYLE") {
        let name = |name: &[u8]| style.node(name).map(Node::text).filter(|name| !name.is_empty());
        let Some(own) = name(b"NAME") else { continue };
        let props = match style.node(b"PAR") {
            Some(node) => reader.para(node)?.props,
            None => ParaProps::default(),
        };
        reader.names.push(own.to_vec());
        book.styles.push((plain(name(b"LNAME").unwrap_or(own), book.set), props));
    }
    for root in &roots {
        match root.name {
            b"CHIWRITER" | b"FONT" | b"DOC" | b"STYLESHEET" | b"SEPARATOR" => {}
            b"MAIN" => {
                let paras = reader.block(root)?;
                book.main.extend(paras);
            }
            b"HEADER" | b"FOOTER" => {
                let pages = root.text().first().copied().unwrap_or(b'D');
                let paras = reader.block(root)?;
                book.bands.push((Band { is_footer: root.name == b"FOOTER", pages }, paras));
            }
            _ => reader.lose(What::Unknown, root.place),
        }
    }
    if let Some(place) = broken {
        reader.lose(What::Damage, place);
    }
    book.losses = reader.losses;
    Ok(book)
}

/// A name, in the usual letters.
fn plain(name: &[u8], set: Set) -> String {
    let face = Face::of(b"STANDARD");
    let signs = name.iter().filter(|&&byte| byte != b'\\').map(|&byte| face.glyph(byte, set));
    signs.filter_map(|glyph| if let crate::signs::Glyph::Char(c) = glyph { Some(c) } else { None }).collect()
}

struct Reader<'b> {
    budget: &'b mut Budget,
    losses: Losses,
    pitch: Pitch,
    /// The names of the styles.
    names: Vec<Vec<u8>>,
}

impl Reader<'_> {
    fn lose(&mut self, what: What, place: usize) {
        self.losses.add(what, How::Dropped, Place::Byte(place as u64));
    }

    /// `(LFT 1.25 in)`.
    fn length(&self, node: &Node<'_>) -> Option<Length> {
        let mut words = node.words();
        let number = std::str::from_utf8(words.next()?).ok()?;
        let (number, sign) = number.strip_prefix('-').map_or((number, 1), |rest| (rest, -1));
        let (whole, part) = number.split_once('.').unwrap_or((number, ""));
        let part = format!("{part:0<2}");
        let whole = whole.parse::<u16>().ok()?;
        let count = sign * (i64::from(whole) * 100 + i64::from(part.get(..2)?.parse::<u16>().ok()?));
        let per_inch = |hundredths| Length::new(count, Unit::per_inch(hundredths));
        Some(match words.next().unwrap_or(b"in") {
            b"col" => self.pitch.hundredths(count),
            b"ln" => per_inch(600),
            b"cm" => per_inch(254),
            b"mm" => per_inch(2540),
            b"pt" => per_inch(7200),
            _ => per_inch(100),
        })
    }

    /// The paragraphs of the block in a list.
    fn block(&mut self, node: &Node<'_>) -> Result<Vec<Para>, Error> {
        let mut paras = Vec::new();
        for block in node.nodes().filter(|node| node.name == b"BLOCK") {
            for node in block.nodes() {
                match node.name {
                    b"PAR" => {
                        pay::<Para>(self.budget, 1)?;
                        paras.push(self.para(node)?);
                    }
                    b"NPARS" => {}
                    _ => self.lose(What::Unknown, node.place),
                }
            }
        }
        Ok(paras)
    }

    fn para(&mut self, node: &Node<'_>) -> Result<Para, Error> {
        let mut para = Para { place: node.place, ..Para::default() };
        let props = &mut para.props;
        for part in node.nodes() {
            let said = |length: Option<Length>| length.filter(|&length| length != Length::ZERO);
            match part.name {
                b"STYLE" => {
                    let name = part.text();
                    para.style = self.names.iter().position(|own| own == name);
                    if para.style.is_none() && name != NO_STYLE {
                        self.lose(What::Style, part.place);
                    }
                }
                b"LFT" => props.left = said(self.length(part)),
                b"RGT" => props.right = said(self.length(part)),
                b"INDENT" => props.first_line = said(self.length(part)),
                b"ABOVE" => props.above = said(self.length(part)),
                b"BELOW" => props.below = said(self.length(part)),
                b"ALIGN" => match part.text() {
                    b"F" => props.alignment = Some(Alignment::Justify),
                    b"C" => props.alignment = Some(Alignment::Center),
                    b"R" => props.alignment = Some(Alignment::Right),
                    b"D" => para.kind = Kind::Drawing,
                    b"T" => para.kind = Kind::Table,
                    b"L" => {}
                    _ => self.lose(What::ParagraphFormat, part.place),
                },
                b"SPACE" => {
                    let more = part.number(0).map(|number| number - ONE_LINE);
                    if let Some(more @ 1..=36) = more {
                        props.line_spacing = Some(LineSpacing::Multiple(Lines::new(4 + more as u32, 4)));
                    }
                }
                b"T" => {
                    let mut text = Text::default();
                    self.text(part, &mut text)?;
                    para.items = text.items;
                    match text.last_end {
                        Some(b'H') => para.ends_page = true,
                        Some(b'I') => props.keep_with_next = Some(true),
                        _ => {}
                    }
                }
                b"GRAPHICS" => self.lose(What::Picture, part.place),
                b"CSIZE" if part.text() == b"NORMAL" => {}
                b"CSIZE" => self.lose(What::CharacterFormat, part.place),
                // How high a drawing is, and what is said again in the text.
                b"LINE" | b"IHIBREAK" | b"HARDBREAK" => {}
                _ => self.lose(What::Unknown, part.place),
            }
        }
        if para.kind == Kind::Text {
            for item in &mut para.items {
                if matches!(item, Item::LineEnd) {
                    *item = Item::SoftEnd;
                }
            }
        }
        Ok(para)
    }

    fn text(&mut self, node: &Node<'_>, text: &mut Text) -> Result<(), Error> {
        for part in &node.parts {
            match part {
                Part::Text(place, bytes) => self.letters(*place, bytes, text)?,
                Part::Node(node) => self.code(node, text)?,
            }
        }
        text.leave_hyphen();
        if let Some(Item::PageEnd | Item::LineEnd) = text.items.last() {
            text.items.pop();
        }
        Ok(())
    }

    fn letters(&mut self, from: usize, bytes: &[u8], text: &mut Text) -> Result<(), Error> {
        pay::<Item>(self.budget, bytes.len())?;
        self.budget.work(bytes.len())?;
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            let place = from + at;
            at += 1;
            let key = match byte {
                b'\r' => continue,
                // Lines of the file end where the text has a blank, or behind the end of one of the text.
                b'\n' if text.is_after_end => {
                    text.is_after_end = false;
                    continue;
                }
                b'\n' => b' ',
                b'\\' => {
                    let code = bytes.get(at).copied().unwrap_or(b' ');
                    at += 1;
                    match code {
                        b'c' => {
                            text.is_covered = true;
                            continue;
                        }
                        // A word may be parted here, or is.
                        b'h' => {
                            text.leave_hyphen();
                            text.hyphen = Some(text.items.len());
                            text.items.push(Item::Column(Column { place, ..Column::default() }));
                            continue;
                        }
                        b'H' => continue,
                        letter if letter.is_ascii_alphanumeric() => {
                            self.lose(What::Unknown, place);
                            continue;
                        }
                        sign => sign,
                    }
                }
                0..0x20 => {
                    self.lose(What::Unknown, place);
                    continue;
                }
                key => key,
            };
            let sign = match (text.font, key) {
                (NUMBERS, b'h') => Sign::PageNumber,
                (NUMBERS, b'x') => Sign::Note(b'!'),
                // `>` is before the names that a text for the help of a program is looked up by.
                (NUMBERS, key) if key != b' ' => {
                    self.lose(What::Unknown, place);
                    continue;
                }
                (font, key) => Sign::Key { key, font },
            };
            self.sign(place, sign, text)?;
        }
        Ok(())
    }

    /// Puts a sign in a column of its own, or above or below the one before it.
    fn sign(&mut self, place: usize, sign: Sign, text: &mut Text) -> Result<(), Error> {
        text.is_after_end = false;
        let Some(level) = text.level.take() else {
            text.leave_hyphen();
            text.items.push(Item::Column(Column { place, sign: Some(sign), over: Vec::new() }));
            return Ok(());
        };
        if level != 0 {
            text.leave_hyphen();
        }
        text.hyphen = None;
        if !matches!(text.items.last(), Some(Item::Column(_))) {
            text.items.push(Item::Column(Column { place, ..Column::default() }));
        }
        if let Some(Item::Column(column)) = text.items.last_mut() {
            if level == 0 && column.is_blank() {
                column.sign = Some(sign);
            } else {
                pay::<(i16, Sign)>(self.budget, 1)?;
                column.over.push((level, sign));
            }
        }
        Ok(())
    }

    fn code(&mut self, node: &Node<'_>, text: &mut Text) -> Result<(), Error> {
        match node.name {
            b"F" => match node.number(0).and_then(|number| u8::try_from(number).ok()) {
                Some(number) => text.font = number,
                None => self.lose(What::Font, node.place),
            },
            b"S" => {
                // No page is a thousand steps high.
                let level = node.number(0).filter(|level| level.abs() < 1000);
                text.level = level.and_then(|level| i16::try_from(level).ok());
            }
            b"E" => {
                text.leave_hyphen();
                text.is_after_end = true;
                text.last_end = node.text().first().copied();
                text.items.push(if text.last_end == Some(b'H') { Item::PageEnd } else { Item::LineEnd });
                return Ok(());
            }
            b"BOX" => {
                text.leave_hyphen();
                let grid = self.grid(node)?;
                text.items.push(Item::Grid(Box::new(grid)));
            }
            b"N" => {
                text.leave_hyphen();
                let paras = self.block(node)?;
                text.items.push(Item::Note(paras));
            }
            // Where the index leads to this place.
            b"I" => self.lose(What::Field, node.place),
            b"MCELL" => {
                let align = node.text().first().copied().unwrap_or(b'L');
                let count = node.number(1).and_then(|count| usize::try_from(count).ok());
                text.joined = count.filter(|&count| count > 1).map(|count| (count, align));
            }
            _ => self.lose(What::Unknown, node.place),
        }
        text.is_after_end = false;
        Ok(())
    }

    fn grid(&mut self, node: &Node<'_>) -> Result<Grid, Error> {
        let mut grid = Grid { place: node.place, ..Grid::default() };
        let mut count = 0;
        for part in node.nodes() {
            match part.name {
                b"DIM" => count = part.number(1).and_then(|count| usize::try_from(count).ok()).unwrap_or(0),
                b"BINFO" => self.about(part, &mut grid)?,
                b"T" => {
                    pay::<GridCell>(self.budget, 1)?;
                    let mut text = Text::default();
                    self.text(part, &mut text)?;
                    let Text { items, is_covered, joined, .. } = text;
                    grid.cells.push(GridCell { is_covered: is_covered && items.is_empty(), joined, items });
                }
                _ => self.lose(What::Unknown, part.place),
            }
        }
        // It is said how many there are, and then they come.
        let count = count.clamp(1, grid.cells.len().max(1));
        grid.columns.resize(count, GridColumn::default());
        grid.rows = grid.cells.len().div_ceil(count);
        Ok(grid)
    }

    /// What is said of a grid.
    fn about(&mut self, node: &Node<'_>, grid: &mut Grid) -> Result<(), Error> {
        for part in node.nodes() {
            match part.name {
                b"NAME" => grid.name = part.text().to_vec(),
                b"CINFO" => {
                    let mut words = part.words();
                    while let (Some(width), Some(room)) = (words.next(), words.next()) {
                        let align = words.next().and_then(|align| align.first().copied()).unwrap_or(b'L');
                        // Below zero if the width was set.
                        let number = |word: &[u8]| std::str::from_utf8(word).ok()?.parse::<i16>().ok();
                        let width = number(width).map_or(0, i16::unsigned_abs);
                        let room = number(room).map_or(0, i16::unsigned_abs);
                        pay::<GridColumn>(self.budget, 1)?;
                        grid.columns.push(GridColumn { width: u32::from(width) + u32::from(room), align });
                    }
                }
                b"RB" => {
                    let said = |name: &[u8]| part.node(name);
                    let number = |node: Option<&Node<'_>>, at| {
                        usize::try_from(node?.number(at)?)
                            .ok()
                            .filter(|&number| number < usize::from(u16::MAX))
                    };
                    let position = said(b"POSITION");
                    let extent = said(b"EXTENT");
                    let (Some(at), Some(from), Some(to)) =
                        (number(position, 1), number(extent, 0), number(extent, 1))
                    else {
                        self.lose(What::Unknown, part.place);
                        continue;
                    };
                    let is_upright = position.is_some_and(|node| node.text().first() == Some(&b'V'));
                    let name = said(b"NAME").map(|node| node.text().to_vec()).unwrap_or_default();
                    pay::<RubberBand>(self.budget, 1)?;
                    grid.bands.push(RubberBand { name, is_upright, at, from, to });
                }
                b"BPOINT" | b"BASE" | b"BLINE" | b"RINFO" => {}
                _ => self.lose(What::Unknown, part.place),
            }
        }
        Ok(())
    }
}

/// Text while it is read.
struct Text {
    items: Vec<Item>,
    font: u8,
    /// How far above the line the next sign is.
    level: Option<i16>,
    is_after_end: bool,
    /// What the last line ended with.
    last_end: Option<u8>,
    /// Where a word may be parted, if nothing followed yet.
    hyphen: Option<usize>,
    is_covered: bool,
    joined: Option<(usize, u8)>,
}

impl Default for Text {
    fn default() -> Text {
        Text {
            items: Vec::new(),
            font: FIRST_FONT,
            level: None,
            is_after_end: false,
            last_end: None,
            hyphen: None,
            is_covered: false,
            joined: None,
        }
    }
}

impl Text {
    /// Nothing stands in the column where a word may be parted.
    fn leave_hyphen(&mut self) {
        if let Some(at) = self.hyphen.take() {
            self.items.truncate(at);
        }
    }
}
