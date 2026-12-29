//! Random documents.

use std::sync::Arc;

use docmeleon_core::{Color, Length, Rgb, Unit};
use docmeleon_text::*;

use crate::Random;

/// What a format has, so that random documents have nothing that it would lose.
#[derive(Clone, Copy, Debug, Default)]
pub struct Has {
    /// Tables in cells.
    pub nested_tables: bool,
    /// Notes.
    pub notes: bool,
    /// What today's formats have, and those of before 1990 have not: lists, lines around paragraphs, places with names.
    pub today: bool,
    /// From which size on letters stand closer in pairs. Without this it is for any size or for none.
    pub kerning_from: bool,
    /// Names of fonts that can take the place of others.
    pub other_fonts: bool,
}

const FONTS: [&str; 5] = ["Geneva", "Times New Roman", "Symbol", "Ünï {x}", "7<&>Up"];
const LANGUAGES: [&str; 4] = ["nl-NL", "en-GB", "de-DE", "ja-JP"];
const TEXTS: [&str; 16] = [
    "a",
    "The quick brown fox",
    " ",
    "  two  ",
    "7up",
    "-1",
    "\\par {b} \\'e9;",
    "“café” — €5",
    "\u{a0}\u{ad}\u{2011}",
    "αβγ π",
    "日本語",
    "😀👩\u{200d}👧",
    "e\u{301}",
    "\"q\"",
    "\u{fffd}",
    "x\u{e001}y",
];

struct Maker<'r> {
    random: &'r mut Random,
    has: Has,
    document: Document,
    counter: Counter,
    /// How many places with names there are, and which have started and not ended.
    places: usize,
    open: Vec<Arc<str>>,
}

/// A random document with only what [`Has`] says and what all formats have. Lengths are whole twips, sizes half points,
/// colours of 8 bits.
pub fn document(random: &mut Random, has: Has) -> Document {
    let mut maker = Maker {
        random,
        has,
        document: Document::default(),
        counter: Counter::new(),
        places: 0,
        open: Vec::new(),
    };
    maker.start();
    for i in 0..=maker.random.below(3) {
        let section = maker.section(i == 0);
        maker.document.sections.push(section);
    }
    // Only between sections something has to end the table.
    let last = maker.document.sections.len() - 1;
    for section in &mut maker.document.sections[..last] {
        if matches!(section.blocks.last(), Some(Block::Table(_))) {
            section.blocks.push(Block::Paragraph(Paragraph::default()));
        }
    }
    maker.document
}

impl Maker<'_> {
    fn length(&mut self, most: usize) -> Length {
        Length::twips(self.random.below(most) as i64)
    }

    fn signed(&mut self, most: usize) -> Length {
        let length = self.length(most);
        if self.random.one_in(3) { -length } else { length }
    }

    fn color(&mut self) -> Color {
        let parts = [0, 17, 128, 255];
        if self.random.one_in(4) {
            return Color::Auto;
        }
        Color::Rgb(Rgb::from_bytes([self.random.of(&parts), self.random.of(&parts), self.random.of(&parts)]))
    }

    fn text(&mut self) -> String {
        let count = 1 + self.random.below(3);
        (0..count).map(|_| self.random.of(&TEXTS)).collect()
    }

    fn start(&mut self) {
        self.document.default_chars = CharProps {
            font: self.random.maybe(2, |r| r.of(&FONTS).into()),
            size: self.random.maybe(2, |r| Length::new(13 + r.below(20) as i64, Unit::HALF_POINT)),
            language: self.random.maybe(2, |r| r.of(&LANGUAGES).into()),
            ..CharProps::default()
        };
        if self.random.one_in(4) {
            self.document.default_chars = self.chars(3);
        }
        if self.random.one_in(4) {
            self.document.default_paras = self.paras(4);
        }
        self.document.default_tab = self.random.maybe(2, |r| Length::twips(r.below(2000) as i64));
        self.document.even_pages_differ = self.random.one_in(3);
        self.document.mirrored_margins = self.random.one_in(3);
        self.document.shared_room = self.has.today && self.random.one_in(3);
        self.document.info.title = self.random.maybe(3, |r| format!("t{}", r.of(&TEXTS)));
        self.document.info.author = self.random.maybe(3, |r| format!("a{}", r.of(&TEXTS)));
        self.document.info.comment = self.random.maybe(5, |r| format!("c{}", r.of(&TEXTS)));
        if self.has.today {
            for name in FONTS {
                if self.random.one_in(3) {
                    let family = FontFamily::from_windows(self.random.below(6) as u8);
                    let is_fixed = self.random.maybe(2, |r| r.one_in(2));
                    let other =
                        self.random.maybe(2, |r| r.of(&FONTS).into()).filter(|_| self.has.other_fonts);
                    self.document.fonts.push(Font { name: name.into(), family, is_fixed, other });
                }
            }
            for _ in 0..self.random.below(4) {
                let list = self.list();
                self.document.lists.push(list);
            }
            if self.random.one_in(3) {
                self.document.footnotes = self.note_numbers();
                self.document.endnotes = self.note_numbers();
            }
        }
        for i in 0..self.random.below(7) {
            let kind = self.random.of(&[StyleKind::Paragraph, StyleKind::Character]);
            let before: Vec<StyleId> = self.styles(kind);
            let is_paragraph = kind == StyleKind::Paragraph;
            let style = Style {
                name: format!("{}{i}", self.random.of(&["Heading ", "7", "Ü{<&>", "\\x"])),
                kind,
                based_on: if before.is_empty() { None } else { self.random.maybe(2, |r| r.of(&before)) },
                next: if before.is_empty() || !is_paragraph {
                    None
                } else {
                    self.random.maybe(2, |r| r.of(&before))
                },
                chars: self.chars(4),
                paras: if is_paragraph { self.paras(4) } else { ParaProps::default() },
                item: if is_paragraph { self.item(5).map(|item| Item { start: None, ..item }) } else { None },
                own: Vec::new(),
            };
            self.document.styles.push(style);
        }
    }

    fn styles(&self, kind: StyleKind) -> Vec<StyleId> {
        let all = self.document.styles.iter().enumerate();
        all.filter(|(_, style)| style.kind == kind).map(|(i, _)| StyleId(i as u32)).collect()
    }

    /// Properties of which each is said one time in `rare`.
    fn chars(&mut self, rare: usize) -> CharProps {
        use Underline::*;
        let underlines = [None, Single, Words, Double, Thick, Dotted, Dashed, DashDot, DashDotDot, Wave];
        let color = self.color();
        let background = self.color();
        let raised = self.length(40).in_units(Unit::HALF_POINT);
        let raised = Length::new(if raised == 0 { -3 } else { raised }, Unit::HALF_POINT);
        let spacing = self.signed(100);
        let kerning =
            self.has.today.then_some(if self.has.kerning_from { [0, 1, 2, 28] } else { [0, 0, 1, 1] });
        let r = &mut *self.random;
        CharProps {
            font: r.maybe(rare, |r| r.of(&FONTS).into()),
            size: r.maybe(rare, |r| Length::new(1 + r.below(100) as i64, Unit::HALF_POINT)),
            bold: r.maybe(rare, |r| r.one_in(2)),
            italic: r.maybe(rare, |r| r.one_in(2)),
            underline: r.maybe(rare, |r| r.of(&underlines)),
            strike: r.maybe(rare, |r| r.of(&[Strike::None, Strike::Single, Strike::Double])),
            outline: r.maybe(rare, |r| r.one_in(2)),
            shadow: r.maybe(rare, |r| r.one_in(2)),
            capitals: r.maybe(rare, |r| r.of(&[Capitals::None, Capitals::All, Capitals::Small])),
            hidden: r.maybe(rare, |r| r.one_in(2)),
            color: r.maybe(rare, |_| color),
            background: r.maybe(rare, |_| background),
            position: r.maybe(rare, |r| {
                r.of(&[Position::Normal, Position::Super, Position::Sub, Position::Raised(raised)])
            }),
            spacing: r.maybe(rare, |_| spacing),
            kerning: kerning.and_then(|sizes| r.maybe(rare, |r| Length::new(r.of(&sizes), Unit::HALF_POINT))),
            language: r.maybe(rare, |r| r.of(&LANGUAGES).into()),
        }
    }

    fn paras(&mut self, rare: usize) -> ParaProps {
        use Alignment::*;
        let mut lengths = [(); 5].map(|()| self.length(3000));
        lengths[4] = self.signed(3000);
        let [left, right, above, below, first_line] = lengths;
        let least = Length::twips(1 + self.random.below(900) as i64);
        let lines = Lines::new(1 + self.random.below(900) as u32, 240);
        let mut tabs: Vec<TabStop> = (0..self.random.below(4)).map(|_| self.tab()).collect();
        tabs.sort_by_key(|tab| tab.position);
        tabs.dedup_by_key(|tab| tab.position);
        let around = self.has.today.then(|| (self.borders(), self.color()));
        let r = &mut *self.random;
        ParaProps {
            alignment: r.maybe(rare, |r| r.of(&[Left, Center, Right, Justify])),
            left: r.maybe(rare, |_| left),
            right: r.maybe(rare, |_| right),
            first_line: r.maybe(rare, |_| first_line),
            above: r.maybe(rare, |_| above),
            below: r.maybe(rare, |_| below),
            none_between_same: r.maybe(rare, |r| r.one_in(2)),
            line_spacing: r.maybe(rare, |r| {
                r.of(&[
                    LineSpacing::default(),
                    LineSpacing::Multiple(lines),
                    LineSpacing::AtLeast(least),
                    LineSpacing::Exactly(least),
                ])
            }),
            tabs: r.maybe(rare, |_| tabs),
            keep_together: r.maybe(rare, |r| r.one_in(2)),
            keep_with_next: r.maybe(rare, |r| r.one_in(2)),
            page_break_before: r.maybe(rare, |r| r.one_in(2)),
            widow_control: r.maybe(rare, |r| r.one_in(2)),
            outline_level: r.maybe(rare, |r| r.below(10) as u8),
            right_to_left: r.maybe(rare, |r| r.one_in(2)),
            borders: around.and_then(|(borders, _)| r.maybe(rare, |_| borders)),
            background: around.and_then(|(_, color)| r.maybe(rare, |_| color)),
            hyphenation: around.and_then(|_| r.maybe(rare, |r| r.one_in(2))),
        }
    }

    fn tab(&mut self) -> TabStop {
        use TabLeader::*;
        let kinds = [TabKind::Left, TabKind::Center, TabKind::Right, TabKind::Decimal, TabKind::Bar];
        TabStop {
            position: self.length(9000),
            kind: self.random.of(&kinds),
            leader: self.random.of(&[None, None, Dots, MiddleDots, Hyphens, Line, ThickLine, Equals]),
        }
    }

    fn section(&mut self, is_first: bool) -> Section {
        use SectionStart as Start;
        let starts = [Start::Page, Start::Continuous, Start::Column, Start::EvenPage, Start::OddPage];
        let mut page = Page::default();
        if self.random.one_in(2) {
            let sides = [(); 9].map(|()| self.length(2000));
            page = Page {
                width: Length::twips(8000) + sides[0],
                height: Length::twips(8000) + sides[1],
                margins: Sides { top: sides[2], right: sides[3], bottom: sides[4], left: sides[5] },
                gutter: sides[6],
                header: sides[7],
                footer: sides[8],
            };
        }
        let gap = self.length(1000);
        let blocks = self.blocks(6, 0);
        let mut columns = Columns {
            count: 1 + self.random.below(4) as u16,
            gap,
            line: self.random.one_in(3),
            uneven: Vec::new(),
        };
        let (mut page_numbers, mut align) = (NumberKind::Decimal, VerticalAlign::Top);
        if self.has.today && self.random.one_in(3) {
            page_numbers = self.number_kind();
            align = self.random.of(&[VerticalAlign::Top, VerticalAlign::Middle, VerticalAlign::Bottom]);
            if columns.count > 1 {
                for i in 1..=columns.count {
                    let width = Length::twips(500) + self.length(2000);
                    let gap = if i == columns.count { Length::ZERO } else { self.length(700) };
                    columns.uneven.push(Column { width, gap });
                }
            }
        }
        Section {
            start: if is_first { Start::Page } else { self.random.of(&starts) },
            page,
            columns,
            align,
            page_numbers,
            first_page: self.random.maybe(3, |r| r.below(1000) as u32),
            first_page_differs: self.random.one_in(3),
            headers: self.bands(),
            footers: self.bands(),
            blocks,
            own: Vec::new(),
        }
    }

    fn bands(&mut self) -> Bands {
        // A note in a header is a rare thing, and no two programs agree on it.
        let has = std::mem::replace(&mut self.has.notes, false);
        let counter = std::mem::take(&mut self.counter);
        let mut band = || {
            self.counter = Counter::new();
            self.random.one_in(5).then(|| self.blocks(2, 0))
        };
        let bands = Bands { other: band(), first: band(), even: band() };
        self.has.notes = has;
        self.counter = counter;
        bands
    }

    /// Some blocks, in so many tables. There is a paragraph between two tables, and one ends a cell.
    fn blocks(&mut self, most: usize, depth: usize) -> Vec<Block> {
        let open = self.open.len();
        let mut blocks: Vec<Block> = Vec::new();
        for _ in 0..=self.random.below(most) {
            let may_be_table = !matches!(blocks.last(), Some(Block::Table(_)));
            let is_deep = depth >= if self.has.nested_tables { 3 } else { 1 };
            if may_be_table && !is_deep && self.random.one_in(6) {
                blocks.push(Block::Table(self.table(depth + 1)));
            } else {
                blocks.push(Block::Paragraph(self.paragraph()));
            }
        }
        let is_open = self.open.len() > open;
        if (depth > 0 || is_open) && matches!(blocks.last(), Some(Block::Table(_))) {
            blocks.push(Block::Paragraph(self.paragraph()));
        }
        // What starts in a text ends in it.
        if let Some(Block::Paragraph(last)) = blocks.last_mut() {
            last.inlines.extend(self.ends(open));
        }
        blocks
    }

    /// The ends of the places that have started since there were so many.
    fn ends(&mut self, open: usize) -> Vec<Inline> {
        let ends = self.open.drain(open..).rev();
        ends.map(|name| Inline::new(InlineKind::Bookmark(Bookmark::End(name)))).collect()
    }

    fn paragraph(&mut self) -> Paragraph {
        let styles = self.styles(StyleKind::Paragraph);
        let open = self.open.len();
        let mut paragraph = Paragraph {
            style: if styles.is_empty() { None } else { self.random.maybe(2, |r| r.of(&styles)) },
            props: if self.random.one_in(2) { self.paras(5) } else { ParaProps::default() },
            label: None,
            inlines: self.inlines(4, 0),
            mark: if self.random.one_in(3) { self.chars(5) } else { CharProps::default() },
            own: Vec::new(),
        };
        paragraph.label = self.label(&paragraph.mark);
        if self.open.len() > open && self.random.one_in(2) {
            paragraph.inlines.extend(self.ends(open));
        }
        paragraph
    }

    fn inlines(&mut self, most: usize, depth: usize) -> Vec<Inline> {
        (0..self.random.below(most + 1)).map(|_| self.inline(depth)).collect()
    }

    fn inline(&mut self, depth: usize) -> Inline {
        let styles = self.styles(StyleKind::Character);
        let mut props = if self.random.one_in(2) { self.chars(5) } else { CharProps::default() };
        let kind = match self.random.below(24) {
            0 | 1 => InlineKind::Tab,
            2 => InlineKind::LineBreak,
            3 => InlineKind::Break(self.random.of(&[Break::Page, Break::Column])),
            4 | 5 if self.has.notes && depth == 0 => {
                let id = NoteId(self.document.notes.len() as u32);
                self.document.notes.push(Note::default());
                let has = std::mem::take(&mut self.has);
                let kind = self.random.of(&[NoteKind::Footnote, NoteKind::Endnote]);
                let mark = if has.today {
                    self.random.maybe(5, |r| r.of(&["*", "a)", "\u{2020}"]).into())
                } else {
                    None
                };
                self.has.today = has.today;
                let counter = std::mem::take(&mut self.counter);
                let open = std::mem::take(&mut self.open);
                let blocks = self.blocks(2, 0);
                (self.counter, self.open) = (counter, open);
                self.has = has;
                self.document.notes[id.0 as usize] = Note { kind, mark, blocks };
                InlineKind::Note(id)
            }
            6 => InlineKind::NoteNumber,
            7 => self.picture(),
            8 | 9 if depth < 3 => InlineKind::Field(self.field(depth)),
            10 => {
                // Codes that only the font can show.
                props.font = Some("Zapf Dingbats".into());
                InlineKind::Text(["\u{f0b7}", "a \u{f021}\u{f0ff}"][self.random.below(2)].to_owned())
            }
            11 if self.has.today => {
                self.places += 1;
                let name: Arc<str> = format!("{}{}", self.random.of(&["place", "a<&>'"]), self.places).into();
                self.open.push(name.clone());
                InlineKind::Bookmark(Bookmark::Start(name))
            }
            _ => InlineKind::Text(self.text()),
        };
        if let InlineKind::Bookmark(_) = kind {
            // It has no looks.
            return Inline::new(kind);
        }
        let style = if styles.is_empty() { None } else { self.random.maybe(3, |r| r.of(&styles)) };
        Inline { style, props, kind, own: Vec::new() }
    }

    fn picture(&mut self) -> InlineKind {
        use PictureKind::*;
        let data: Vec<u8> = (0..=self.random.below(200)).map(|_| self.random.number() as u8).collect();
        let picture = PictureId(self.document.pictures.len() as u32);
        let kind = self.random.of(&[Png, Jpeg, Pict, Wmf, Emf, Dib]);
        self.document.pictures.push(Picture { kind, data: Arc::from(data) });
        let mut crop = Sides::default();
        if self.random.one_in(3) {
            let [top, right, bottom, left] = [(); 4].map(|()| self.signed(300));
            crop = Sides { top, right, bottom, left };
        }
        let mut side = || self.random.maybe(2, |r| Length::twips(1000 + r.below(4000) as i64));
        let (width, height) = (side(), side());
        let description = if self.has.today { self.random.maybe(3, |r| r.of(&TEXTS).into()) } else { None };
        InlineKind::Picture(PlacedPicture { picture, width, height, crop, description })
    }

    fn field(&mut self, depth: usize) -> Field {
        let kind = match self.random.below(8) {
            0 => FieldKind::PageNumber,
            1 => FieldKind::PageCount,
            2 => FieldKind::SectionNumber,
            3 => FieldKind::Date,
            4 => FieldKind::Time,
            5 => FieldKind::Link("https://example.org/?q={a}&r=\\ü".to_owned()),
            6 => FieldKind::Link("#here".to_owned()),
            _ => FieldKind::Word("DATE \\@ \"d MMMM\"".to_owned()),
        };
        Field { kind, result: self.inlines(2, depth + 1) }
    }

    fn table(&mut self, depth: usize) -> Table {
        let count = 1 + self.random.below(3);
        Table { rows: (0..count).map(|_| self.row(depth)).collect() }
    }

    fn row(&mut self, depth: usize) -> Row {
        let count = 1 + self.random.below(3);
        let height = Length::twips(1 + self.random.below(900) as i64);
        Row {
            cells: (0..count).map(|_| self.cell(depth)).collect(),
            alignment: self.random.of(&[
                Alignment::Left,
                Alignment::Left,
                Alignment::Center,
                Alignment::Right,
            ]),
            left: self.signed(500),
            height: self.random.of(&[
                RowHeight::Auto,
                RowHeight::AtLeast(height),
                RowHeight::Exactly(height),
            ]),
            padding: self.room(),
            heading: self.random.one_in(4),
            keep_together: self.random.one_in(4),
        }
    }

    /// The room in cells: at the sides the same, or anything.
    fn room(&mut self) -> Sides<Length> {
        let beside = self.length(200);
        if self.random.one_in(2) {
            return Sides::beside(beside);
        }
        Sides { top: self.length(200), right: self.length(200), bottom: self.length(200), left: beside }
    }

    fn cell(&mut self, depth: usize) -> Cell {
        let [top, right, bottom, left] = [(); 4].map(|()| self.border());
        let joins = [CellJoin::None, CellJoin::None, CellJoin::First, CellJoin::WithAbove];
        Cell {
            width: Length::twips(1 + self.random.below(3000) as i64),
            join: self.random.of(&joins),
            borders: Sides { top, right, bottom, left },
            fill: self.color(),
            align: self.random.of(&[VerticalAlign::Top, VerticalAlign::Middle, VerticalAlign::Bottom]),
            blocks: self.blocks(2, depth),
        }
    }

    fn border(&mut self) -> Option<Border> {
        use BorderKind::*;
        let (width, color) = (self.length(60), self.color());
        self.random.maybe(3, |r| Border { kind: r.of(&[Single, Double, Dotted, Dashed]), width, color })
    }

    fn borders(&mut self) -> Borders {
        let [top, right, bottom, left, between] = [(); 5].map(|()| self.border());
        let [a, b, c, d] = [(); 4].map(|()| Length::points(self.random.below(20) as i64));
        let room = Sides { top: a, right: b, bottom: c, left: d };
        // A program that knows no line there says nothing of the room before it.
        let of = |border: Option<Border>, room| if border.is_some() { room } else { Length::ZERO };
        let room = Sides {
            top: of(top, room.top),
            right: of(right, room.right),
            bottom: of(bottom, room.bottom),
            left: of(left, room.left),
        };
        Borders { sides: Sides { top, right, bottom, left }, between, room }
    }

    fn number_kind(&mut self) -> NumberKind {
        use NumberKind::*;
        self.random.of(&[Decimal, TwoDigits, LowerLetter, UpperLetter, LowerRoman, UpperRoman, Words, Signs])
    }

    fn note_numbers(&mut self) -> NoteNumbers {
        use NumbersAgain::*;
        let (kind, start) = (self.number_kind(), 1 + self.random.below(9) as u32);
        NoteNumbers { kind, start, again: self.random.of(&[Never, Section, Page]) }
    }

    fn list(&mut self) -> List {
        let count = self.random.of(&[1, 3, 9]);
        let levels = (0..count).map(|at| self.level(at)).collect();
        List { levels, own: Vec::new() }
    }

    fn level(&mut self, at: u8) -> Level {
        let has_sign = self.random.one_in(3);
        let label = if has_sign {
            vec![LabelPart::Text(self.random.of(&["•", "–", "\u{f0b7}", "<&"]).to_owned())]
        } else {
            let from = if self.random.one_in(2) { 0 } else { at };
            let mut parts = vec![LabelPart::Text("(".to_owned())];
            for k in from..=at {
                parts.extend([LabelPart::Number(k), LabelPart::Text(".".to_owned())]);
            }
            parts
        };
        Level {
            start: self.random.below(4) as u32,
            kind: if has_sign { NumberKind::Decimal } else { self.number_kind() },
            label,
            has_plain_numbers: self.random.one_in(5),
            after: self.random.of(&[LabelEnd::Tab, LabelEnd::Tab, LabelEnd::Space, LabelEnd::Nothing]),
            alignment: self.random.of(&[
                Alignment::Left,
                Alignment::Left,
                Alignment::Center,
                Alignment::Right,
            ]),
            chars: self.chars(6),
            paras: ParaProps {
                left: Some(self.length(3000)),
                first_line: Some(self.signed(700)),
                ..ParaProps::default()
            },
        }
    }

    /// One time in `rare`, if there are lists.
    fn item(&mut self, rare: usize) -> Option<Item> {
        if self.document.lists.is_empty() || !self.random.one_in(rare) {
            return None;
        }
        let list = self.random.below(self.document.lists.len());
        let levels = self.document.lists[list].levels.len();
        let level = self.random.below(levels) as u8;
        let start = self.random.maybe(6, |r| r.below(30) as u32);
        Some(Item { list: ListId(list as u32), level, start })
    }

    /// What stands before an item, as a program shows it.
    fn label(&mut self, mark: &CharProps) -> Option<Label> {
        if !self.has.today {
            return None;
        }
        let mut item = self.item(3)?;
        let list = self.document.lists.get(item.list.0 as usize)?;
        // One that gets the number that it would get does not say it.
        item.start = item.start.filter(|&n| n != self.counter.next(list, item.list, item.level));
        self.counter.count(list, item)?;
        Some(Label { inlines: self.counter.show(list, item, mark, None), item: Some(item) })
    }
}
