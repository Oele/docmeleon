//! From a file of Quill's to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Alignment, Bands, Block, Break, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing,
    ParaProps, Paragraph, Position, Section, TabKind, TabStop, Underline,
};

use crate::file::{Band, File, Shape};
use crate::letters::letter;
use crate::pages::{Edges, LINE, columns, page};

/// All letters of the program are as wide.
const FONT: &str = "Courier New";

/// Signs in the text. The first is at the end of a paragraph, and the four after the tab each turn a look on and off.
const END: u8 = 0;
const TAB: u8 = 9;
const PAGE: u8 = 0x0c;
const BOLD: u8 = 0x0f;
const UNDERLINE: u8 = 0x10;
const SUB: u8 = 0x11;
const SUPER: u8 = 0x12;
const HYPHEN: u8 = 0x1e;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let mut losses = Losses::new();
    let (text, start) = file.text();
    budget.work(2 * text.len())?;

    // How paragraphs stand, by where they start.
    let mut shapes = HashMap::new();
    let mut is_whole = true;
    for shape in file.paragraphs() {
        let Some((at, shape)) = shape else {
            is_whole = false;
            break;
        };
        budget.work(1)?;
        budget.memory(2 * size_of::<(usize, Shape)>())?;
        shapes.insert(at, shape);
    }
    let layout = file.layout().unwrap_or_default();
    is_whole &= layout.is_whole;

    // What follows the sign at the end of the last paragraph is no other one.
    let body = text.strip_suffix(&[END]).unwrap_or(text);
    let mut lines = Vec::new();
    let mut at = start;
    let mut last = Shape::default();
    for line in body.split(|&byte| byte == END) {
        budget.memory(2 * size_of::<Line<'_>>())?;
        let shape = shapes.get(&at).copied();
        is_whole &= shape.is_some();
        // One that the table does not have stands as the one before it.
        last = shape.unwrap_or(last);
        lines.push(Line { text: line, place: at, shape: last });
        at += line.len() + 1;
    }
    if !is_whole {
        losses.add(What::Damage, How::Approximated, Place::Document);
    }

    let (bands, lines) = lines.split_at(lines.len().min(2));
    let main = usual(lines);
    // The margin of the pages is where the text goes the most to the left: there are no tab stops before it.
    let shapes = || lines.iter().filter(|line| !line.text.is_empty()).map(|line| line.shape);
    let mut edges = Edges {
        left: shapes().map(|shape| shape.left.min(shape.indent)).min().unwrap_or(main.left),
        right: main.right,
        widest: shapes().map(|shape| shape.right).max().unwrap_or(main.right),
    };
    let tabs = layout.tabs.iter().map(|(number, stops)| (*number, tab_stops(stops, edges.left))).collect();
    budget.memory(layout.tabs.iter().map(|(_, stops)| stops.len() * size_of::<TabStop>()).sum())?;
    let mut reader = Reader {
        budget,
        losses,
        is_ql: file.is_ql(),
        edges,
        tabs,
        paras: ParaProps::default(),
        starts_page: false,
    };
    // Tab stops are said by each paragraph with a tab: not every program takes those that hold for a whole document.
    reader.paras = reader.stand(&main, false);
    reader.paras.line_spacing =
        Some(LineSpacing::Exactly(Length::points(LINE * (1 + i64::from(layout.gap.min(9))))));
    reader.paras.widow_control = Some(false);

    let mut section = Section { blocks: reader.text(lines)?, ..Section::default() };
    let mut made = [Bands::default(), Bands::default()];
    for (out, (band, line)) in made.iter_mut().zip(layout.bands.iter().zip(bands)) {
        let shape = Shape { tabs: main.tabs, ..band_shape(line.text, band.place, edges) };
        edges.widest = edges.widest.max(shape.right);
        out.other = reader.band(line, &shape, band)?;
    }
    section.page = page(&layout, edges, [&made[0], &made[1]].map(|band| band.other.is_some()));
    [section.headers, section.footers] = made;
    section.first_page = Some(u32::from(layout.first)).filter(|&number| number != 1);
    let document = Document {
        default_chars: CharProps {
            font: Some(FONT.into()),
            size: Some(Length::points(12)),
            ..CharProps::default()
        },
        default_paras: reader.paras,
        default_tab: Some(columns(10)),
        sections: vec![section],
        ..Document::default()
    };
    Ok((document, reader.losses))
}

/// A paragraph as the file has it.
#[derive(Clone, Copy, Debug)]
struct Line<'a> {
    text: &'a [u8],
    /// Where in the file it starts.
    place: usize,
    shape: Shape,
}

/// How the most of the paragraphs with something in them stand.
fn usual(lines: &[Line<'_>]) -> Shape {
    let mut counts: HashMap<Shape, (usize, usize)> = HashMap::new();
    for (at, line) in lines.iter().enumerate().filter(|(_, line)| !line.text.is_empty()) {
        // Of two that are as common the one that comes first.
        counts.entry(line.shape).or_insert((0, usize::MAX - at)).0 += 1;
    }
    counts.into_iter().max_by_key(|(_, count)| *count).map_or_else(Shape::default, |(shape, _)| shape)
}

/// How a header or a footer stands: between the edges of the text, or beyond them if it is longer, for it is one line.
fn band_shape(text: &[u8], place: u8, edges: Edges) -> Shape {
    let Edges { left, right, .. } = edges;
    let len = text.iter().filter(|&&byte| byte >= b' ').count();
    let more =
        u8::try_from((len + usize::from(left)).saturating_sub(usize::from(right) + 1)).unwrap_or(u8::MAX);
    let before = match place {
        2 => more / 2,
        3 => more,
        _ => 0,
    };
    let before = before.min(left);
    let left = left - before;
    Shape { left, indent: left, right: right.saturating_add(more - before), justified: 0, tabs: 0 }
}

/// Tab stops, from the left edge of the text.
fn tab_stops(stops: &[u8], left: u8) -> Vec<TabStop> {
    let mut stops: Vec<TabStop> = stops
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|stop| stop[0] > left)
        .map(|stop| TabStop {
            position: columns(i64::from(stop[0]) - i64::from(left)),
            kind: match stop[1] {
                1 => TabKind::Center,
                2 => TabKind::Right,
                3 => TabKind::Decimal,
                _ => TabKind::Left,
            },
            ..TabStop::default()
        })
        .collect();
    stops.sort_by_key(|stop| stop.position);
    stops.dedup_by_key(|stop| stop.position);
    stops
}

/// Codes for the number of the page in a header or a footer: in small letters or in capitals.
const NUMBERS: [(&[u8], &str); 3] =
    [(b"nnn", ""), (b"rrr", "PAGE \\* ROMAN"), (b"aaa", "PAGE \\* ALPHABETIC")];

struct Reader {
    budget: Budget,
    losses: Losses,
    is_ql: bool,
    edges: Edges,
    /// Tab stops by their numbers.
    tabs: HashMap<u8, Vec<TabStop>>,
    /// How paragraphs stand that do not say it.
    paras: ParaProps,
    /// The next paragraph starts a page.
    starts_page: bool,
}

impl Reader {
    /// How a paragraph of this shape stands.
    fn stand(&self, shape: &Shape, has_tab: bool) -> ParaProps {
        let [left, right, indent] = [shape.left, shape.right, shape.indent].map(i64::from);
        ParaProps {
            alignment: Some(match shape.justified & 3 {
                1 => Alignment::Center,
                2 => Alignment::Justify,
                _ => Alignment::Left,
            }),
            left: Some(columns(left - i64::from(self.edges.left))),
            right: Some(columns(i64::from(self.edges.right) - right)),
            first_line: Some(columns(indent - left)),
            tabs: self.tabs.get(&shape.tabs).filter(|_| has_tab).cloned(),
            ..ParaProps::default()
        }
    }

    fn text(&mut self, lines: &[Line<'_>]) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        for line in lines {
            self.budget.memory(size_of::<Block>())?;
            // A new page is a sign in a paragraph of its own, or at the end of one.
            let shown =
                line.text.iter().rposition(|&byte| byte != b' ' && byte != TAB).map_or(0, |last| last + 1);
            let (text, ends_page) = match line.text[..shown].strip_suffix(&[PAGE]) {
                Some(before) => (before, true),
                None => (line.text, false),
            };
            if ends_page && text.iter().all(|&byte| byte < b'!') {
                self.starts_page = true;
                continue;
            }
            let props = self.stand(&line.shape, text.contains(&TAB)).without(&self.paras);
            self.budget.memory(props.tabs.as_ref().map_or(0, |tabs| tabs.len() * size_of::<TabStop>()))?;
            let mut paragraph = Paragraph { props, ..Paragraph::default() };
            if std::mem::replace(&mut self.starts_page, ends_page) {
                paragraph.props.page_break_before = Some(true);
            }
            self.letters(text, line.place, false, &mut paragraph.inlines)?;
            blocks.push(Block::Paragraph(paragraph));
        }
        if self.starts_page || blocks.is_empty() {
            let props =
                ParaProps { page_break_before: self.starts_page.then_some(true), ..ParaProps::default() };
            blocks.push(Block::Paragraph(Paragraph { props, ..Paragraph::default() }));
        }
        Ok(blocks)
    }

    /// The letters of a paragraph. `is_bold` is how they start.
    fn letters(
        &mut self,
        text: &[u8],
        place: usize,
        is_bold: bool,
        out: &mut Vec<Inline>,
    ) -> Result<(), Error> {
        // On the QL some letters take three bytes here and one there.
        self.budget.memory(3 * text.len())?;
        let mut look = Look { is_bold, ..Look::default() };
        let mut now = String::new();
        for (&byte, place) in text.iter().zip(place..) {
            if let Some(letter) = letter(byte, self.is_ql) {
                now.push(letter);
                continue;
            }
            if byte == HYPHEN {
                now.push('\u{ad}');
                continue;
            }
            self.budget.memory(2 * size_of::<Inline>())?;
            if !now.is_empty() {
                out.push(Inline { props: look.props(), ..Inline::text(std::mem::take(&mut now)) });
            }
            match byte {
                TAB => out.push(Inline { props: look.props(), ..Inline::new(InlineKind::Tab) }),
                PAGE => out.push(Inline::new(InlineKind::Break(Break::Page))),
                BOLD => look.is_bold ^= true,
                UNDERLINE => look.is_underlined ^= true,
                SUB => look.position = look.toggled(Position::Sub),
                SUPER => look.position = look.toggled(Position::Super),
                _ => self.losses.add(What::Character, How::Dropped, Place::Byte(place as u64)),
            }
        }
        if !now.is_empty() {
            self.budget.memory(size_of::<Inline>())?;
            out.push(Inline { props: look.props(), ..Inline::text(now) });
        }
        Ok(())
    }

    /// A header or a footer; none if the file says that there is none.
    fn band(&mut self, line: &Line<'_>, shape: &Shape, band: &Band) -> Result<Option<Vec<Block>>, Error> {
        let is_bold = band.is_bold;
        let alignment = match band.place {
            1 => Alignment::Left,
            2 => Alignment::Center,
            3 => Alignment::Right,
            _ => return Ok(None),
        };
        if line.text.trim_ascii().is_empty() {
            return Ok(None);
        }
        let mut inlines = Vec::new();
        let mut text = line.text;
        let mut place = line.place;
        while !text.is_empty() {
            let code = |three: &[u8]| {
                NUMBERS.iter().find(|(code, _)| {
                    three.eq_ignore_ascii_case(code) && three[0] == three[1] && three[1] == three[2]
                })
            };
            let found = text.windows(3).enumerate().find_map(|(at, three)| Some((at, code(three)?.1)));
            let (at, number) = found.map_or((text.len(), None), |(at, number)| (at, Some(number)));
            self.letters(&text[..at], place, is_bold, &mut inlines)?;
            let Some(number) = number else { break };
            let kind =
                if number.is_empty() { FieldKind::PageNumber } else { FieldKind::Word(number.to_owned()) };
            self.budget.memory(2 * size_of::<Inline>() + number.len())?;
            let props = Look { is_bold, ..Look::default() }.props();
            let field = InlineKind::Field(Field { kind, result: Vec::new() });
            inlines.push(Inline { props, ..Inline::new(field) });
            text = &text[at + 3..];
            place += at + 3;
        }
        let mut props = self.stand(shape, line.text.contains(&TAB));
        props.alignment = Some(alignment);
        props.line_spacing = Some(LineSpacing::Exactly(Length::points(LINE)));
        let props = props.without(&self.paras);
        Ok(Some(vec![Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() })]))
    }
}

/// How letters look from a place on.
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    is_bold: bool,
    is_underlined: bool,
    position: Position,
}

impl Look {
    /// The position after the sign for this one: back on the line if they had it.
    fn toggled(&self, position: Position) -> Position {
        if self.position == position { Position::Normal } else { position }
    }

    fn props(&self) -> CharProps {
        CharProps {
            bold: self.is_bold.then_some(true),
            underline: self.is_underlined.then_some(Underline::Single),
            position: Some(self.position).filter(|position| *position != Position::Normal),
            ..CharProps::default()
        }
    }
}
