//! From the parts of a file to a document.

use std::collections::BTreeMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Bands, Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Lines,
    Page, ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Section, Sides, TabKind,
    TabLeader, TabStop, Underline,
};

use crate::file::{Code, File, Part, Ruler, codes};

/// A letter is as wide as a column, and all places are counted in them.
const COLUMN: Unit = Unit::per_inch(10);
const LINE: Unit = Unit::per_inch(6);
/// The usual paper: 8 inches and a half, and 66 lines.
const WIDTH: Length = Length::points(612);
const LINES: u16 = 66;
/// The usual edges, if those in a file cannot be.
const EDGES: (u8, u8) = (5, 75);
/// Without stops of its own, a paragraph has one at each fifth column.
const DEFAULT_TAB: Length = Length::points(36);
/// Bits of a style.
const UNDERLINED: u8 = 4;
const BOLD: u8 = 8;
const ITALIC: u8 = 0x10;
/// Fonts whose numbers begin with this have another order.
const OTHER_ORDER: u8 = 0x80;
/// The version from which on there are more fonts.
const MORE_FONTS: u16 = 6;
/// The font of most text is called Roman, and its letters are as those of a typewriter. No other computer has it.
const ROMAN: &str = "Courier";

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let len = file.to_bytes().len();
    budget.work(len)?;
    budget.memory(len)?;
    let (parts, broken) = file.parts();
    let mut version = 0;
    let mut lines = [LINES, 0, 0];
    let mut is_body = false;
    let mut edges: BTreeMap<(u8, u8), usize> = BTreeMap::new();
    let mut ruler = Ruler::default();
    for (_, part) in &parts {
        match part {
            Part::Body => is_body = true,
            Part::Header | Part::Footer => is_body = false,
            Part::Version(number) => version = *number,
            Part::Page(page) if is_body => lines = *page,
            Part::Ruler(new) => ruler = *new,
            Part::Text(text) if is_body && ruler.left < ruler.right => {
                *edges.entry((ruler.left, ruler.right)).or_default() += text.len();
            }
            _ => {}
        }
    }
    let widest = edges.keys().map(|(_, right)| *right).max().unwrap_or(0);
    let edges = edges.into_iter().max_by_key(|(_, count)| *count).map_or(EDGES, |(edges, _)| edges);
    let document = Document {
        default_chars: CharProps {
            font: Some(ROMAN.into()),
            size: Some(Length::points(12)),
            ..CharProps::default()
        },
        default_tab: Some(DEFAULT_TAB),
        ..Document::default()
    };
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        document,
        version,
        edges,
        ruler: Ruler { left: edges.0, first: edges.0, right: edges.1, spacing: 1, ..Ruler::default() },
        font: 0,
        style: 0,
        inlines: Vec::new(),
        blocks: Default::default(),
        place: 0,
    };
    let mut section = Section { page: paper(lines, edges, widest, &mut reader.losses), ..Section::default() };
    reader.parts(&parts)?;
    if let Some(place) = broken {
        reader.lose(What::Damage, How::Dropped, place);
    }
    let [body, header, footer] = reader.blocks;
    let bands =
        |blocks: Vec<Block>| Bands { other: (!blocks.is_empty()).then_some(blocks), ..Bands::default() };
    [section.headers, section.footers] = [header, footer].map(bands);
    section.blocks = body;
    if section.blocks.is_empty() {
        section.blocks.push(Block::Paragraph(Paragraph::default()));
    }
    reader.document.sections = vec![section];
    Ok((reader.document, reader.losses))
}

struct Reader {
    budget: Budget,
    losses: Losses,
    document: Document,
    version: u16,
    /// The left and the right edge that most of the text has.
    edges: (u8, u8),
    ruler: Ruler,
    font: u8,
    style: u8,
    /// What there is of the next paragraph.
    inlines: Vec<Inline>,
    /// Those of the text, the header and the footer.
    blocks: [Vec<Block>; 3],
    /// Which of them the next paragraph goes to.
    place: usize,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn parts(&mut self, parts: &[(usize, Part<'_>)]) -> Result<(), Error> {
        for &(place, part) in parts {
            match part {
                Part::Body | Part::Header | Part::Footer => {
                    self.rest(place)?;
                    self.place = match part {
                        Part::Header => 1,
                        Part::Footer => 2,
                        _ => 0,
                    };
                    (self.font, self.style) = (0, 0);
                }
                Part::Ruler(ruler) => {
                    self.rest(place)?;
                    self.ruler = ruler;
                }
                Part::Text(text) => self.text(place, text)?,
                Part::Picture(data) => self.picture(place, data)?,
                Part::Unknown => self.lose(What::Unknown, How::Dropped, place),
                Part::Version(_) | Part::Page(_) => {}
            }
        }
        self.rest(0)
    }

    fn text(&mut self, from: usize, text: &[u8]) -> Result<(), Error> {
        for (at, code) in codes(text) {
            let place = from + at;
            match code {
                Code::Letters(letters) => self.letters(place, letters)?,
                Code::End => self.end(place)?,
                Code::PageNumber if self.place > 0 => {
                    self.put(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }))?;
                }
                Code::PageNumber | Code::Unknown => self.lose(What::Unknown, How::Dropped, place),
                Code::Font(number) => self.font = number,
                Code::Style(bits) => {
                    if bits & !(UNDERLINED | BOLD | ITALIC) != 0 {
                        self.lose(What::CharacterFormat, How::Dropped, place);
                    }
                    self.style = bits;
                }
            }
        }
        Ok(())
    }

    fn letters(&mut self, place: usize, letters: &[u8]) -> Result<(), Error> {
        let which = Face::of(self.font, self.version);
        if which == Face::Unknown {
            self.lose(What::Font, How::Dropped, place);
        }
        for (at, piece) in letters.split(|&byte| byte == b'\t').enumerate() {
            if at > 0 {
                self.put(InlineKind::Tab)?;
            }
            let letter = |&byte: &u8| if which == Face::Symbols { symbol(byte) } else { char::from(byte) };
            let text: String = piece.iter().map(letter).collect();
            if text.contains(charset::UNKNOWN) {
                self.lose(What::Character, How::Replaced, place);
            }
            if !text.is_empty() {
                self.budget.memory(text.len())?;
                self.put(InlineKind::Text(text))?;
            }
        }
        Ok(())
    }

    fn put(&mut self, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        let on = |bit: u8| (self.style & bit != 0).then_some(true);
        let mut props = CharProps {
            bold: on(BOLD),
            italic: on(ITALIC),
            underline: on(UNDERLINED).map(|_| Underline::Single),
            ..CharProps::default()
        };
        if let Face::Roman(size) = Face::of(self.font, self.version) {
            // The letters of all sizes are as wide as a column. Those of a font that is like them are not.
            props.size = Some(Length::points(size));
            props.spacing = Some(Length::new(1, COLUMN) - Length::points(size).scaled(3, 5));
        }
        self.inlines.push(Inline { props, ..Inline::new(kind) });
        Ok(())
    }

    /// Ends the paragraph, if there is something of one that did not end yet.
    fn rest(&mut self, place: usize) -> Result<(), Error> {
        if self.inlines.is_empty() { Ok(()) } else { self.end(place) }
    }

    fn end(&mut self, place: usize) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>())?;
        let props = self.props(place);
        let inlines = std::mem::take(&mut self.inlines);
        self.blocks[self.place].push(Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() }));
        Ok(())
    }

    fn picture(&mut self, place: usize, data: &[u8]) -> Result<(), Error> {
        self.rest(place)?;
        self.budget.memory(data.len() + size_of::<Picture>())?;
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Ilbm, data: Arc::from(data) });
        let placed = PlacedPicture {
            picture: id,
            width: None,
            height: None,
            crop: Sides::default(),
            description: None,
        };
        self.inlines.push(Inline::new(InlineKind::Picture(placed)));
        let left = if self.ruler.is_for_picture { columns(self.ruler.left, self.edges.0) } else { None };
        let inlines = std::mem::take(&mut self.inlines);
        let props = ParaProps { left, ..ParaProps::default() };
        self.blocks[self.place].push(Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() }));
        Ok(())
    }

    fn props(&mut self, place: usize) -> ParaProps {
        let ruler = self.ruler;
        let (left, right) = self.edges;
        let mut props = ParaProps::default();
        if ruler.is_for_picture {
            return props;
        }
        if ruler.right > ruler.left.max(ruler.first) {
            props.left = columns(ruler.left, left);
            props.first_line = columns(ruler.first, ruler.left);
            props.right = columns(right, ruler.right);
        } else {
            self.lose(What::ParagraphFormat, How::Dropped, place);
        }
        props.alignment = match ruler.alignment {
            0 => None,
            1 => Some(Alignment::Center),
            2 => Some(Alignment::Right),
            3 => Some(Alignment::Justify),
            _ => {
                self.lose(What::ParagraphFormat, How::Dropped, place);
                None
            }
        };
        props.line_spacing = match ruler.spacing {
            1 => None,
            2 | 3 => Some(LineSpacing::Multiple(Lines::new(ruler.spacing.into(), 1))),
            _ => {
                self.lose(What::ParagraphFormat, How::Dropped, place);
                None
            }
        };
        let mut stops: Vec<u8> = ruler.stops.into_iter().filter(|&stop| stop > left).collect();
        stops.sort_unstable();
        stops.dedup();
        let stop = |stop| TabStop {
            position: Length::new(i64::from(stop) - i64::from(left), COLUMN),
            kind: TabKind::Left,
            leader: TabLeader::None,
        };
        props.tabs = (!stops.is_empty()).then(|| stops.into_iter().map(stop).collect());
        props
    }
}

/// From one column to another, if they are not the same.
fn columns(to: u8, from: u8) -> Option<Length> {
    (to != from).then(|| Length::new(i64::from(to) - i64::from(from), COLUMN))
}

/// The fonts, by what is known of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// The usual one.
    Usual,
    /// The same in another size.
    Roman(i64),
    Symbols,
    Unknown,
}

impl Face {
    fn of(number: u8, version: u16) -> Face {
        let symbols = match number & 0xf0 {
            OTHER_ORDER => 6,
            _ if version >= MORE_FONTS => 8,
            _ => 5,
        };
        match number & 15 {
            0 => Face::Usual,
            1 => Face::Roman(8),
            2 => Face::Roman(14),
            which if which == symbols => Face::Symbols,
            _ => Face::Unknown,
        }
    }
}

/// The signs of the font for them, by their keys. A few are left out for which there is no letter.
fn symbol(byte: u8) -> char {
    match byte.to_ascii_lowercase() {
        b' ' => ' ',
        b',' => '•',
        b'-' => '†',
        b'.' => '●',
        b'0' => '~',
        b'1' => '┌',
        b'2' => '┬',
        b'3' => '┐',
        b'4' => '×',
        b'5' => '‡',
        b';' => '▶',
        b'=' => '∞',
        b'a' => '└',
        b'b' => '♀',
        b'c' => '©',
        b'd' => '┘',
        b'e' => '┤',
        b'f' => '→',
        b'g' => '←',
        b'h' => '↑',
        b'i' => '↓',
        b'j' => '▲',
        b'k' => '▼',
        b'l' => '◀',
        b'o' => '♂',
        b'p' => '¶',
        b'q' => '├',
        b'r' => '®',
        b's' => '┴',
        b't' => '™',
        b'u' => '♫',
        b'v' => '♪',
        b'w' => '┼',
        b'x' => '─',
        b'y' => '§',
        b'z' => '│',
        _ => charset::UNKNOWN,
    }
}

/// The paper and the margins.
fn paper([lines, top, bottom]: [u16; 3], (left, right): (u8, u8), widest: u8, losses: &mut Losses) -> Page {
    let column = |count: u8| Length::new(count.into(), COLUMN);
    let line = |count: u16| Length::new(count.into(), LINE);
    // Labels are lower than any text that is worth a page.
    let is_likely = (20..=200).contains(&lines) && top.saturating_add(bottom) < lines / 2;
    let [lines, top, bottom] = if is_likely { [lines, top, bottom] } else { [LINES, 3, 3] };
    if !is_likely {
        losses.add(What::Section, How::Replaced, Place::Document);
    }
    // Paper is as wide as usual, or so wide that there is as much beside the text as most have.
    let width = WIDTH.max(column(widest) + column(EDGES.0));
    Page {
        width,
        height: line(lines),
        margins: Sides {
            top: line(top),
            bottom: line(bottom),
            left: column(left),
            right: width - column(right),
        },
        header: line(top),
        footer: line(bottom),
        ..Page::default()
    }
}
