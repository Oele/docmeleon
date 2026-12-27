//! From a document to a file of WriteNow 4 or 2.2.
//!
//! What WriteNow has no place for is left out, but not the words of the text. WriteNow keeps the main text in pieces: one ends
//! where a page or a column does, at a table, and where text is kept on one page.
//!
//! WriteNow 2.2 has less: no tables, styles, colours, lines through text and columns that end early, and no text or picture that
//! is longer than what two bytes count.

mod bands;
mod inlines;
mod old;
mod shapes;
mod table;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place as Where, Rgb, Unit, What};
use docmeleon_text::{
    Block, Break, CharProps, Document, Inline, InlineKind, ParaProps, Paragraph, Section, SectionStart,
};

use crate::file::{self, Color, File, Font, Pages, Parts, Setup, Start, Text, Version};
use crate::items::{Item, Look, Ruler, Space};
use crate::places;
use crate::read::starts_table;
use crate::records::EURO;
use crate::style::{BODY, FOOTER, HEADER, NOTE, TABLE};
use bands::Bands;
use inlines::Piece;

/// So high a piece of text can be, in points, before the next one starts: QuickDraw counts to 32,767.
const MOST_HIGH: i64 = 12_000;

/// Writes a document as a file of WriteNow 4, or of WriteNow 2.2 for [`Version::Old`], and says what of it is not in the file.
/// Places are in whole points, which is not counted as a loss.
pub fn write(
    document: &Document,
    version: Version,
    limits: &Limits,
) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let full = document.styles_in_full(&mut budget)?;
    let is_old = version == Version::Old;
    let colors = &CLASSIC[..if is_old { 1 } else { CLASSIC.len() }];
    let mut writer = Writer {
        document,
        is_old,
        budget,
        losses: Losses::new(),
        full,
        numbers: Vec::new(),
        fonts: Vec::new(),
        font_places: HashMap::new(),
        font_kinds: Vec::new(),
        colors: colors.iter().map(|&rgb| Color { rgb, name: String::new() }).collect(),
        pictures: Vec::new(),
        picture_sizes: Vec::new(),
        picture_places: HashMap::new(),
        body: (Look::default(), Ruler::default()),
        setup: Setup::default(),
        own_page: false,
        away: [0; 2],
        needs: [0; 2],
        frame: Frame::default(),
        column: Frame::default(),
        page: 0,
        paragraph: 0,
        depth: 0,
        out: Out::main(),
        notes: Vec::new(),
        written_notes: vec![false; document.notes.len()],
        after: Vec::new(),
        made_bands: HashMap::new(),
        bands: Vec::new(),
        band_pages: Vec::new(),
        marks: Vec::new(),
        later: Vec::new(),
        starts_section: true,
    };
    docmeleon_text::tell_absent(document, &[], &mut writer.losses, &mut writer.budget)?;
    let parts = writer.document()?;
    let file = File::from_parts(&parts, version)?;
    Ok((file, writer.losses))
}

/// The colours that every document has, in their order, of which white is the last.
const CLASSIC: [Rgb; 8] = {
    const fn rgb(red: u16, green: u16, blue: u16) -> Rgb {
        Rgb { red: red * 0xffff, green: green * 0xffff, blue: blue * 0xffff }
    }
    [
        rgb(0, 0, 0),
        rgb(1, 0, 0),
        rgb(0, 1, 0),
        rgb(0, 0, 1),
        rgb(0, 1, 1),
        rgb(1, 0, 1),
        rgb(1, 1, 0),
        rgb(1, 1, 1),
    ]
};
const WHITE: u8 = 7;

/// From where WriteNow counts, seen from where the model does, and how wide the column or the cell is, in points.
#[derive(Clone, Copy, Default)]
struct Frame {
    left: Length,
    right: Length,
    width: i64,
}

/// Which text is being written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Main,
    Band,
    Note,
}

/// The text that is being written.
#[derive(Default)]
struct Out {
    kind: Kind,
    /// The number of its own style.
    style: u8,
    in_cell: bool,
    /// It is known how high it is, so how wide the letters are is not taken too large.
    is_tight: bool,
    texts: Vec<Text>,
    /// What holds at its end; none if it has to be said again.
    look: Option<Look>,
    ruler: Option<Ruler>,
    /// Where what comes next starts.
    start: Start,
    /// What comes next starts a new piece, and whether that is kept on one page.
    is_fresh: bool,
    keep: bool,
    /// The document says so of the last one: a table is kept with the next line without that.
    is_asked: bool,
    /// What is kept goes on in the next section, and whether that can be: it goes on below this one.
    goes_on: bool,
    can_go_on: bool,
    /// The last thing in it is a table. A paragraph has to follow.
    after_table: bool,
    /// How much of the page is used, about, in points.
    used: i64,
    /// How many bytes the pictures in it are in WriteNow 2.2.
    picture_bytes: usize,
}

impl Out {
    fn new(kind: Kind, style: u8) -> Out {
        Out { kind, style, ..Out::default() }
    }

    fn item(&mut self, item: Item) {
        if self.texts.is_empty() {
            self.texts.push(Text::default());
        }
        if let Some(text) = self.texts.last_mut() {
            text.items.push(item);
        }
    }

    fn letter(&mut self, letter: u8) {
        if let Some(Item::Letters(letters)) = self.texts.last_mut().and_then(|text| text.items.last_mut()) {
            letters.push(letter);
        } else {
            self.item(Item::Letters(vec![letter]));
        }
    }

    fn look(&mut self, look: Look) {
        if self.look != Some(look) {
            self.look = Some(look);
            self.item(Item::Look(look));
        }
    }

    fn ruler(&mut self, ruler: &Ruler) {
        if self.ruler.as_ref() != Some(ruler) {
            self.ruler = Some(ruler.clone());
            self.item(Item::Ruler(ruler.clone()));
        }
    }

    fn higher(&mut self, by: i64) {
        self.used += by;
        if let Some(text) = self.texts.last_mut() {
            text.height = text.height.saturating_add(by.clamp(0, 1 << 24) as u32);
        }
    }

    /// All of it as one text.
    fn joined(self) -> Text {
        let mut texts = self.texts.into_iter();
        let mut text = texts.next().unwrap_or_default();
        for more in texts {
            text.height = text.height.saturating_add(more.height);
            text.items.extend(more.items);
        }
        text
    }
}

struct Writer<'a> {
    document: &'a Document,
    /// The file is one of WriteNow 2.2.
    is_old: bool,
    budget: Budget,
    losses: Losses,
    /// What each style comes to, without the document's defaults.
    full: Vec<(CharProps, ParaProps)>,
    /// The number of each style in the file, or 0.
    numbers: Vec<u8>,
    fonts: Vec<Font>,
    font_places: HashMap<Arc<str>, u16>,
    /// Apple's number for each of them, or for one that is like it.
    font_kinds: Vec<u16>,
    colors: Vec<Color>,
    pictures: Vec<Arc<[u8]>>,
    /// How many bytes each of them is in a text of WriteNow 2.2.
    picture_sizes: Vec<usize>,
    picture_places: HashMap<u32, u16>,
    /// How text without a style looks and stands.
    body: (Look, Ruler),
    setup: Setup,
    /// Whether that is still what WriteNow said itself.
    own_page: bool,
    /// How far the headers and footers are from the paper's edges, and how much room they need, in points.
    away: [i64; 2],
    needs: [i64; 2],
    /// That of the text being written, and that of a column.
    frame: Frame,
    column: Frame,
    /// How high the text of a page can be, in points.
    page: i64,
    paragraph: u64,
    depth: usize,
    out: Out,
    notes: Vec<Text>,
    written_notes: Vec<bool>,
    /// The notes of the paragraph being written that come after it: only the main text has real ones.
    after: Vec<&'a [Block]>,
    /// What headers and footers there are, each once, and those that are in the file.
    made_bands: HashMap<BandKey, Text>,
    bands: Vec<Text>,
    band_pages: Vec<Pages>,
    /// The headers and footers that the next paragraph brings in, and those that the second page of the section does.
    marks: Vec<Mark<'a>>,
    later: Vec<Mark<'a>>,
    /// Nothing of the section is written yet.
    starts_section: bool,
}

/// Whether it is a footer, and where its blocks are, if it has any.
type BandKey = (bool, Option<(usize, usize)>);

/// A header, or a footer (true), for these pages from some place on; none for an empty one.
type Mark<'a> = (bool, Pages, Option<&'a [Block]>);

impl<'a> Writer<'a> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn lose_all(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Document);
    }

    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)
    }

    fn document(&mut self) -> Result<Parts<'static>, Error> {
        let document = self.document;
        self.left_out();
        let nothing = Section::default();
        let first = document.sections.first().unwrap_or(&nothing);
        self.set_up(first);
        let styles = if self.is_old { self.no_styles() } else { self.styles()? };

        // How much room the headers and footers need says how much a page has.
        let mut below = Bands::default();
        self.make_bands(&below)?;
        for section in &document.sections {
            let (first_page, others) = self.bands_of(section, &below);
            self.away = [section.page.header, section.page.footer].map(|n| points(n).max(0));
            self.make_bands(&first_page)?;
            self.make_bands(&others)?;
            below = others;
        }
        self.rooms();
        self.paragraph = 0;

        let mut current = Bands::default();
        below = Bands::default();
        for (number, section) in document.sections.iter().enumerate() {
            let (first_page, others) = self.bands_of(section, &below);
            if number == 0 {
                current = self.first_bands(&first_page)?;
            }
            self.bring(current.marks_to(&first_page));
            if !self.later.is_empty() {
                // The section before this one has no second page.
                self.lose_all(What::Header, How::Dropped);
            }
            self.later = first_page.marks_to(&others);
            self.starts_section = true;
            current = if self.later.is_empty() { first_page } else { others.clone() };
            below = others;
            if number > 0 {
                self.start_section(section);
            }
            self.out.used = 0;
            let next = document.sections.get(number + 1);
            self.out.can_go_on = next.is_some_and(|next| next.start == SectionStart::Continuous);
            self.blocks(&section.blocks)?;
        }
        if document.sections.is_empty() {
            self.first_bands(&Bands::default())?;
        }
        if !self.later.is_empty() || !self.marks.is_empty() {
            self.lose_all(What::Header, How::Dropped);
        }
        self.end_table()?;
        if self.out.texts.is_empty() || self.out.start != Start::Below {
            self.empty()?;
        }
        if self.written_notes.contains(&false) {
            self.lose_all(What::Note, How::Dropped);
        }
        if !self.notes.is_empty() && !self.own_page {
            self.setup.numbered = true;
        }
        let record = self.record(first);
        self.budget.memory(self.pictures.iter().map(|data| data.len()).sum())?;
        let main = std::mem::take(&mut self.out).texts;
        Ok(Parts {
            main: if self.is_old { self.in_blocks(main)? } else { main },
            bands: std::mem::take(&mut self.bands),
            band_pages: std::mem::take(&mut self.band_pages),
            notes: std::mem::take(&mut self.notes),
            fonts: std::mem::take(&mut self.fonts),
            colors: std::mem::take(&mut self.colors),
            styles,
            pictures: self.pictures.iter().map(|data| Cow::Owned(data.to_vec())).collect(),
            setup: self.setup.clone(),
            record: Cow::Owned(record),
            damaged: 0,
        })
    }

    /// Counts what is of the document as a whole and has no place in the file.
    fn left_out(&mut self) {
        let document = self.document;
        let info = &document.info;
        for _ in
            [&info.title, &info.subject, &info.author, &info.keywords, &info.comment].into_iter().flatten()
        {
            self.lose_all(What::Info, How::Dropped);
        }
        let of_sections = document.sections.iter().flat_map(|section| &section.own);
        let of_styles = document.styles.iter().flat_map(|style| &style.own);
        for own in document.own.iter().chain(of_sections).chain(of_styles) {
            if own.format != crate::NAME {
                self.lose_all(What::Own, How::Dropped);
            }
        }
        // A document has one page.
        for section in document.sections.iter().skip(1) {
            let first = &document.sections[0];
            let paper = |section: &Section| {
                let page = section.page;
                (
                    page.width,
                    page.height,
                    page.margins,
                    page.gutter,
                    section.columns.count,
                    section.columns.gap,
                )
            };
            if paper(section) != paper(first) || section.first_page.is_some() {
                self.lose_all(What::Section, How::Dropped);
            }
        }
    }

    /// Has the next paragraph bring in these headers and footers.
    fn bring(&mut self, marks: Vec<Mark<'a>>) {
        for mark in marks {
            // Of two at one place the last counts.
            self.marks.retain(|old| old.0 != mark.0 || mark.1 != Pages::All && mark.1 != old.1);
            self.marks.push(mark);
        }
    }

    /// How high text has to be here for what comes next to be on the second page. The heights here are up to half as much
    /// again as WriteNow's, and headers may come anywhere on their page, but not on the one before it.
    fn surely(&self, is_last: bool) -> i64 {
        if is_last { self.page * 3 / 2 } else { self.page * 5 / 3 }
    }

    /// The second page of a section begins, wherever that is.
    fn next_page(&mut self) {
        self.out.used = 0;
        let later = std::mem::take(&mut self.later);
        self.bring(later);
    }

    fn start_section(&mut self, section: &Section) {
        self.out.start = match section.start {
            SectionStart::Continuous => self.out.start,
            SectionStart::Column => self.start_of(Break::Column),
            SectionStart::Page => Start::Page,
            SectionStart::EvenPage | SectionStart::OddPage => {
                self.lose(What::Section, How::Approximated);
                Start::Page
            }
        };
    }

    // The text.

    fn blocks(&mut self, blocks: &'a [Block]) -> Result<(), Error> {
        self.enter()?;
        let is_main = self.out.kind == Kind::Main && !self.out.in_cell;
        // Where the blocks end that are kept with this one.
        let mut end = 0;
        for (i, block) in blocks.iter().enumerate() {
            self.budget.work(1)?;
            if is_main && !self.later.is_empty() && self.out.used > self.surely(i + 1 == blocks.len()) {
                self.next_page();
            }
            match block {
                Block::Paragraph(p) if is_main => {
                    if starts_table(&blocks[i..]) {
                        self.out.start = self.start_of(Break::Column);
                        continue;
                    }
                    if i >= end {
                        end = self.start_group(blocks, i)?;
                    }
                    let after_table = self.out.after_table;
                    self.paragraph(p)?;
                    if i + 1 == end && !self.out.goes_on && (self.out.keep || after_table) {
                        self.end_kept();
                    }
                }
                Block::Table(table) if is_main => {
                    if i >= end {
                        end = self.start_group(blocks, i)?;
                    }
                    self.table(table)?;
                    if self.is_old && i + 1 == end && !self.out.goes_on && self.out.keep {
                        self.end_kept();
                    }
                }
                Block::Paragraph(p) => self.paragraph(p)?,
                Block::Table(table) if self.out.in_cell => self.nested(table)?,
                Block::Table(table) => self.table(table)?,
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// Whether a paragraph is kept on one page, and with what comes after it.
    fn keeps(&self, p: &Paragraph) -> (bool, bool) {
        let of_style = p.style.and_then(|id| self.full.get(id.0 as usize)).map(|full| &full.1);
        let all = [Some(&p.props), of_style, Some(&self.document.default_paras)];
        let said = |get: fn(&ParaProps) -> Option<bool>| {
            all.iter().flatten().find_map(|props| get(props)) == Some(true)
        };
        (said(|props| props.keep_together), said(|props| props.keep_with_next))
    }

    /// Starts the blocks that are kept on one page from this one on, or this one alone, and says where they end.
    fn start_group(&mut self, blocks: &[Block], from: usize) -> Result<usize, Error> {
        let mut keep = false;
        let mut goes_over = false;
        let mut end = from;
        for (i, block) in blocks.iter().enumerate().skip(from) {
            self.budget.work(1)?;
            end = i + 1;
            let next_is_paragraph = matches!(blocks.get(i + 1), Some(Block::Paragraph(_)));
            let (p, is_table) = match block {
                Block::Paragraph(p) => (Some(p), false),
                Block::Table(table) => {
                    let first = table.rows.iter().find_map(|row| row.cells.first()?.blocks.first());
                    let first =
                        first.and_then(|block| if let Block::Paragraph(p) = block { Some(p) } else { None });
                    (first, true)
                }
            };
            if i > from && p.is_some_and(|p| p.props.page_break_before == Some(true)) {
                end = i;
                break;
            }
            let (together, with_next) = p.map_or((false, false), |p| self.keeps(p));
            let is_last = i + 1 == blocks.len();
            let goes_on = with_next && (!is_last || self.out.can_go_on);
            keep |= goes_on || together && !is_table;
            // The paragraph after a table is always kept with it, unless the table is lines of text.
            if !goes_on && !(is_table && next_is_paragraph && !self.is_old) {
                break;
            }
            goes_over = goes_on && is_last;
        }
        // What the section before it has kept with this is in the same text.
        let is_going_on = std::mem::replace(&mut self.out.goes_on, goes_over);
        if !self.out.after_table && !is_going_on {
            (self.out.is_fresh, self.out.keep) = (self.out.is_fresh || keep, keep);
        }
        Ok(end)
    }

    /// The end of paragraphs that are kept on one page, or of the one after a table.
    fn end_kept(&mut self) {
        self.end_text();
        (self.out.is_fresh, self.out.keep) = (true, false);
    }

    /// The end of a piece of the main text. WriteNow loses lines of what is kept on one page and does not fit, or fails when it
    /// prints it.
    fn end_text(&mut self) {
        let page = self.page;
        if let Some(text) =
            self.out.texts.last_mut().filter(|text| text.keep && i64::from(text.height) > page)
        {
            text.keep = false;
            if self.out.is_asked {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
        }
    }

    fn start_of(&mut self, kind: Break) -> Start {
        match kind {
            Break::Page => Start::Page,
            // WriteNow 2.2 has pages only.
            Break::Column if self.is_old => {
                if self.setup.columns > 1 {
                    self.lose(What::ParagraphFormat, How::Approximated);
                }
                Start::Page
            }
            Break::Column => Start::Column,
        }
    }

    /// Whether what comes next is on a new page: without columns, that is so after a break for one too.
    fn starts_page(&self) -> bool {
        self.out.start == Start::Page || self.out.start == Start::Column && self.setup.columns == 1
    }

    /// Starts a new piece of the main text, if what comes next is not to go on in the last one.
    fn begin(&mut self) -> Result<(), Error> {
        if self.out.kind != Kind::Main || self.out.in_cell {
            return Ok(());
        }
        if self.out.start != Start::Below {
            self.end_table()?;
        }
        let Out { texts, start, is_fresh, keep, after_table, .. } = &self.out;
        let is_high = texts.last().is_none_or(|text| i64::from(text.height) > MOST_HIGH);
        if (*is_fresh || is_high) && !after_table || *start != Start::Below {
            let text = Text { start: *start, keep: *keep, ..Text::default() };
            self.budget.memory(size_of::<Text>())?;
            self.end_text();
            self.out.is_asked = text.keep;
            if self.starts_page() && !self.starts_section {
                self.next_page();
            }
            self.out.texts.push(text);
            (self.out.start, self.out.is_fresh) = (Start::Below, false);
        }
        Ok(())
    }

    /// Puts the empty paragraph after a table that has to be there.
    fn end_table(&mut self) -> Result<(), Error> {
        if self.out.after_table {
            let start = std::mem::take(&mut self.out.start);
            self.empty()?;
            let keep = self.out.keep;
            self.end_kept();
            (self.out.start, self.out.keep) = (start, keep);
        }
        Ok(())
    }

    fn empty(&mut self) -> Result<(), Error> {
        let (look, ruler) = self.body.clone();
        self.line(Vec::new(), &ruler, &[], look, Space::default())
    }

    fn paragraph(&mut self, p: &'a Paragraph) -> Result<(), Error> {
        if p.own.iter().any(|own| own.format != crate::NAME) {
            self.lose(What::Own, How::Dropped);
        }
        let own_style = if self.out.in_cell { TABLE } else { self.out.style };
        let style = self.number_of(p.style, docmeleon_text::StyleKind::Paragraph).unwrap_or(own_style);
        let of_style = p.style.and_then(|id| Some(&self.full.get(id.0 as usize)?.1));
        let props = match of_style {
            Some(of_style) => p.props.over(of_style),
            None => p.props.clone(),
        };
        let props = props.over(&self.document.default_paras);
        self.budget.memory(props.tabs.as_ref().map_or(0, |tabs| size_of_val(&tabs[..])))?;
        self.count_paras(&props);
        if props.page_break_before == Some(true)
            && self.out.kind == Kind::Main
            && !self.out.in_cell
            && (self.own_page || !self.out.texts.is_empty())
        {
            self.out.start = Start::Page;
        }
        let mut pieces = Vec::new();
        self.inlines(p.typed_label(), p.style, style, &mut pieces)?;
        self.inlines(&p.inlines, p.style, style, &mut pieces)?;
        let mark = self.look(&p.mark, None, p.style, style, false);
        let tabs = pieces.iter().filter(|piece| matches!(piece, Piece::Tab(_))).count();
        let size = pieces.iter().filter_map(Piece::size).chain([mark.size]).max().unwrap_or(12);
        let (mut ruler, leaders) = self.ruler_of(&props, tabs, size, self.frame);
        ruler.style = style;
        self.pieces(pieces, ruler, &leaders, mark, shapes::space_of(&props))?;
        self.paragraph += 1;
        for blocks in std::mem::take(&mut self.after) {
            self.blocks(blocks)?;
        }
        Ok(())
    }

    /// Writes the pieces of a paragraph, parted where a line, a page or a column ends in it.
    fn pieces(
        &mut self,
        pieces: Vec<Piece>,
        mut ruler: Ruler,
        leaders: &[Option<u8>],
        mark: Look,
        space: Space,
    ) -> Result<(), Error> {
        // What is parted has its space around all of it.
        let mut left = space;
        let is_part = |piece: &Piece| matches!(piece, Piece::Line | Piece::Break(_));
        let mut line = Vec::new();
        let count = pieces.len();
        for (i, piece) in pieces.into_iter().enumerate() {
            if !is_part(&piece) {
                line.push(piece);
                continue;
            }
            // A break at the start is one before the paragraph, unless a page or a column is empty before it.
            let is_break = matches!(piece, Piece::Break(_));
            let is_after_break = self.out.texts.is_empty() || self.out.start != Start::Below;
            if i > 0 || !is_break || is_after_break {
                let after = line.iter().rev().find_map(Piece::look).unwrap_or(mark);
                if !line.is_empty() || !is_break || is_after_break {
                    let space = Space { below: 0, ..left };
                    left.above = 0;
                    self.line(std::mem::take(&mut line), &ruler, leaders, after, space)?;
                }
                if i + 1 < count || !is_break {
                    self.lose(What::ParagraphFormat, How::Approximated);
                }
                ruler.first = ruler.left;
            }
            if let Piece::Break(kind) = piece {
                self.out.start = self.start_of(kind);
            }
        }
        self.line(line, &ruler, leaders, mark, left)
    }

    /// Writes a paragraph of WriteNow, whose end looks like this.
    fn line(
        &mut self,
        line: Vec<Piece>,
        ruler: &Ruler,
        leaders: &[Option<u8>],
        mark: Look,
        space: Space,
    ) -> Result<(), Error> {
        self.begin()?;
        let mut size = mark.size;
        // Where its tabs go, and how high it is.
        let mut parts: Vec<places::Piece> = Vec::new();
        for piece in &line {
            size = size.max(piece.size().unwrap_or(0));
            match piece {
                Piece::Letters(letters, look) => {
                    self.budget.work(letters.len())?;
                    let font = self.font_number(look.font);
                    let widths =
                        letters.iter().map(|&byte| places::wide(byte, font, look.size, look.style & 1 != 0));
                    places::add(&mut parts, widths.sum());
                }
                Piece::Item(Item::Other { shown, .. }, look) => {
                    let font = self.font_number(look.font);
                    let wide = places::wide(*shown, font, look.size, look.style & 1 != 0);
                    places::add(&mut parts, wide);
                }
                Piece::Tab(_) => places::add_tab(&mut parts, None),
                Piece::Picture { placed, .. } => {
                    places::add(&mut parts, 1000 * i64::from(placed.shown[3]));
                }
                _ => {}
            }
        }
        self.budget.memory((size_of::<Item>() + size_of::<places::Piece>()) * (2 * line.len() + 4))?;
        self.budget.memory(2 * (size_of::<Ruler>() + size_of_val(&ruler.tabs[..])))?;
        let has_leaders = leaders.iter().any(Option::is_some);
        let stops = if has_leaders { places::stops(&parts, ruler, self.frame.width) } else { Vec::new() };
        let mut stops = stops.into_iter();

        // WriteNow has the look first after a cell starts, or a table ends.
        let is_after = self.out.look.is_none() && self.out.in_cell || self.out.after_table;
        if is_after {
            self.out.look(line.iter().find_map(Piece::look).unwrap_or(mark));
        }
        self.out.ruler(ruler);
        if self.out.kind == Kind::Main && !self.out.in_cell {
            self.starts_section = false;
            self.put_marks(line.iter().find_map(Piece::look).unwrap_or(mark))?;
        }
        let mut wide = places::line(ruler, self.frame.width) * 1000;
        let mut high = high(ruler, size);
        if self.out.is_tight {
            wide = wide * 5 / 4;
            high = i64::from(ruler.spacing).max(if ruler.fixed { 1 } else { i64::from(size) * 23 / 20 });
        }
        // Text of which more would be too high for WriteNow goes on in a new paragraph.
        let most = wide.saturating_mul((MOST_HIGH / high).max(1));
        let mut at = 0;
        // The same for one of too many bytes, of which WriteNow 2.2 can not have as many as WriteNow 4.
        let most_bytes = if self.is_old { old::MOST_PARAGRAPH } else { usize::MAX };
        let mut bytes = 0;
        for piece in line {
            let size = match &piece {
                Piece::Picture { placed, .. } => {
                    self.picture_sizes.get(usize::from(placed.picture)).copied().unwrap_or(0)
                }
                _ => old::RECORD,
            };
            if bytes > 0 && bytes + size > most_bytes {
                self.go_on(high * (at / wide + 1))?;
                (at, bytes) = (0, 0);
            }
            bytes += size;
            match piece {
                Piece::Letters(letters, look) => {
                    self.budget.memory(letters.len())?;
                    self.out.look(look);
                    let font = self.font_number(look.font);
                    for byte in letters {
                        at += places::wide(byte, font, look.size, look.style & 1 != 0);
                        bytes += old::size(byte);
                        if at > most || bytes > most_bytes {
                            self.go_on(high * (at / wide))?;
                            (at, bytes) = (0, 0);
                        }
                        self.out.letter(byte);
                    }
                }
                Piece::Tab(look) => {
                    self.out.look(look);
                    at += 36_000;
                    match stops.next().flatten().and_then(|stop| leaders.get(stop).copied().flatten()) {
                        Some(leader) => self.out.item(Item::Leader(leader)),
                        None => self.out.letter(b'\t'),
                    }
                }
                Piece::Item(item, look) => {
                    self.out.look(look);
                    if let Item::Other { shown, .. } = item {
                        let font = self.font_number(look.font);
                        at += places::wide(shown, font, look.size, look.style & 1 != 0);
                    }
                    self.out.item(item);
                }
                Piece::Picture { placed, look } => {
                    self.out.look(look);
                    self.out.higher(-i64::from(placed.shown[0]));
                    at += 1000 * i64::from(placed.shown[3]);
                    self.out.item(Item::Picture(placed));
                }
                Piece::Line | Piece::Break(_) => {}
            }
        }
        self.out.look(mark);
        if (space.above, space.below) != (0, 0) {
            self.out.item(Item::Space(space));
        }
        self.out.letter(b'\r');
        self.out.higher(high * (at / wide + i64::from(at % wide > 0 || at == 0)));
        self.out.after_table = false;
        Ok(())
    }
}

impl Writer<'_> {
    /// Ends a paragraph that is too long for WriteNow, and goes on in a new one.
    fn go_on(&mut self, height: i64) -> Result<(), Error> {
        self.out.letter(b'\r');
        self.out.higher(height);
        self.lose(What::ParagraphFormat, How::Approximated);
        if self.out.kind == Kind::Main && !self.out.in_cell {
            self.out.is_fresh = true;
            self.begin()?;
        }
        Ok(())
    }
}

/// How high a line is, in points.
fn high(ruler: &Ruler, size: u16) -> i64 {
    let spacing = i64::from(ruler.spacing).max(1);
    if ruler.fixed { spacing } else { spacing.max((4 * i64::from(size) + 1) / 3) }
}

fn points(length: Length) -> i64 {
    length.in_units(Unit::POINT)
}

/// The number of a style that text has of itself.
fn own_style(is_footer: bool) -> u8 {
    if is_footer { FOOTER } else { HEADER }
}

impl Out {
    /// That of a footnote, and of the main text.
    fn note() -> Out {
        Out::new(Kind::Note, NOTE)
    }

    fn main() -> Out {
        Out::new(Kind::Main, BODY)
    }
}

/// The style that a file has with this number.
type Styles = Vec<Option<file::Style>>;
