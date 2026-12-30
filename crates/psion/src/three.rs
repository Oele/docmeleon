//! Word of the Series 3: records one after the other, each with its kind and its length.

mod styles;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Bands, Block, Document, Field, FieldKind, Inline, InlineKind, NumberKind, Page, ParaProps,
    Paragraph, Section, TabKind, TabStop,
};

use crate::bytes::Bytes;
use styles::{Styles, alignment, band_chars};

/// Where the version and the first record are.
const VERSION: usize = 16;
const RECORDS: usize = 40;
const FILLER: u8 = 0x1a;
/// The version of a file whose text is written with a password.
const LOCKED: u16 = 256;

/// The kinds of records.
const STATUS: u16 = 1;
const PAGES: u16 = 2;
const PRINTER: u16 = 3;
const HEADER: u16 = 4;
const FOOTER: u16 = 5;
const STYLE: u16 = 6;
const EMPHASIS: u16 = 7;
const TEXT: u16 = 8;
const RUNS: u16 = 9;

/// The letters are those of DOS in Western Europe.
const LETTERS: u16 = 850;

/// Tab stops after those that a style has. The program itself gives its styles stops that are as far apart.
const USUAL_TABS: Length = Length::twips(720);

/// Reads the document in the bytes of a file.
pub(crate) fn read(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let mut losses = Losses::new();
    let version = Bytes::at(data, VERSION).and_then(|mut from| from.word());
    match version {
        Some(1) | None => {}
        Some(LOCKED) => return Err(Error::Protected),
        Some(_) => return Err(Error::UnsupportedVersion),
    }
    budget.work(data.len())?;
    let mut parts = Parts::default();
    if !parts.take(data, &mut budget, &mut losses)? {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    parts.styles.settle();

    let document = Document {
        default_paras: ParaProps { widow_control: Some(!parts.has_widows()), ..ParaProps::default() },
        default_tab: Some(USUAL_TABS),
        fonts: parts.styles.known_fonts(),
        styles: std::mem::take(&mut parts.styles.made),
        ..Document::default()
    };
    let has_pages = parts.pages.is_some();
    let mut reader = Reader { document, budget, losses, styles: parts.styles, has_pages };
    let blocks = reader.text(parts.text, parts.runs)?;
    let mut section = Section { blocks, ..Section::default() };
    if let Some(pages) = parts.pages {
        reader.pages(pages, &mut section, parts.bands)?;
    }
    reader.document.sections.push(section);
    Ok((reader.document, reader.losses))
}

/// A piece of a file, and where in it that is.
type Piece<'a> = (&'a [u8], usize);

/// What the records of a file have.
#[derive(Default)]
struct Parts<'a> {
    pages: Option<&'a [u8]>,
    /// The header and the footer.
    bands: [Piece<'a>; 2],
    styles: Styles,
    text: Piece<'a>,
    runs: &'a [u8],
}

impl<'a> Parts<'a> {
    /// Takes the records of a file. `false` if the file ends in one of them, or has no text.
    fn take(&mut self, data: &'a [u8], budget: &mut Budget, losses: &mut Losses) -> Result<bool, Error> {
        let Some(mut from) = Bytes::at(data, RECORDS) else { return Ok(false) };
        let mut has_text = false;
        while !from.is_empty() {
            let start = from.place();
            // What sent files over a line filled their last block so.
            if from.rest().iter().all(|&byte| byte == FILLER) {
                break;
            }
            let (Some(kind), Some(len)) = (from.word(), from.word()) else { return Ok(false) };
            let place = from.place();
            let rest = from.rest();
            let piece = &rest[..rest.len().min(len.into())];
            match kind {
                STATUS | PRINTER => {}
                PAGES => self.pages = Some(piece),
                HEADER => self.bands[0] = (piece, place),
                FOOTER => self.bands[1] = (piece, place),
                STYLE | EMPHASIS => self.styles.add(piece, kind == EMPHASIS, budget)?,
                TEXT => (self.text, has_text) = ((piece, place), true),
                RUNS => self.runs = piece,
                // Nothing comes after the text and its runs but what was left on the disk.
                _ => {
                    losses.add(What::Unknown, How::Dropped, Place::Byte(start as u64));
                    return Ok(has_text);
                }
            }
            if from.take(len.into()).is_none() {
                return Ok(false);
            }
        }
        Ok(has_text)
    }

    /// Whether one line of a paragraph may be alone on a page.
    fn has_widows(&self) -> bool {
        self.pages.and_then(|pages| pages.get(53)).is_some_and(|&has| has != 0)
    }
}

struct Reader {
    document: Document,
    budget: Budget,
    losses: Losses,
    styles: Styles,
    /// The file says how its pages are, as those of the program itself do.
    has_pages: bool,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    /// The paragraphs of the text. Each run is six bytes: how long it is, a style and an emphasis by their two letters.
    fn text(&mut self, (text, place): Piece<'_>, runs: &[u8]) -> Result<Vec<Block>, Error> {
        self.budget.work(2 * text.len() + runs.len())?;
        let runs_len = runs.len();
        let mut runs = runs.as_chunks::<6>().0.iter().map(|run| {
            (usize::from(u16::from_le_bytes([run[0], run[1]])), [run[2], run[3]], [run[4], run[5]])
        });
        let mut blocks = Vec::new();
        let mut run = runs.next();
        // Where that run ends.
        let mut until = run.map_or(0, |(len, ..)| len);
        let mut start = 0;
        for line in text.split(|&byte| byte == 0) {
            self.budget.memory(size_of::<Block>())?;
            let end = start + line.len();
            let mut paragraph = Paragraph::default();
            let mut at = start;
            loop {
                while until <= at && run.is_some() {
                    run = runs.next();
                    until += run.map_or(0, |(len, ..)| len);
                }
                if at == start {
                    let style = run.map(|(_, style, _)| style);
                    let known = style.and_then(|style| self.styles.paragraph(style));
                    // Some runs have no letters for one.
                    if known.is_none() && style.is_some_and(|style| style != [0; 2]) {
                        self.lose(What::Style, How::Dropped, place + at);
                    }
                    paragraph.style = known.or(self.styles.usual);
                }
                let emphasis = run.and_then(|(.., emphasis)| self.styles.emphasis(emphasis));
                if at == end {
                    // The sign at the end of a paragraph has a look too.
                    if let Some(style) = emphasis {
                        paragraph.mark = self.document.styles[style.0 as usize].chars.clone();
                    }
                    break;
                }
                let stop = if run.is_some() { until.min(end) } else { end };
                let from = paragraph.inlines.len();
                self.letters(&text[at..stop], place + at, &mut paragraph.inlines)?;
                paragraph.inlines[from..].iter_mut().for_each(|inline| inline.style = emphasis);
                at = stop;
            }
            blocks.push(Block::Paragraph(paragraph));
            start = end + 1;
        }
        // The runs count one more, after the last letter; some programs do not. Files of a text alone have none.
        let is_bare = runs_len == 0 && !self.has_pages;
        if !is_bare && (!(text.len()..=text.len() + 1).contains(&until) || runs.next().is_some()) {
            self.lose(What::Damage, How::Approximated, place);
        }
        Ok(blocks)
    }

    fn letters(&mut self, text: &[u8], place: usize, out: &mut Vec<Inline>) -> Result<(), Error> {
        self.budget.memory(3 * text.len())?;
        let mut now = String::new();
        let mut next = place;
        // Letters that follow each other are one part, and each sign is one.
        for part in text.chunk_by(|a, b| *a >= b' ' && *b >= b' ') {
            let place = next;
            next += part.len();
            let kind = match part[0] {
                b' '.. => {
                    now.push_str(&charset::decode(LETTERS, part));
                    continue;
                }
                7 => {
                    now.push('\u{2011}');
                    continue;
                }
                14 => {
                    now.push('\u{ad}');
                    continue;
                }
                15 => {
                    now.push('\u{a0}');
                    continue;
                }
                9 => InlineKind::Tab,
                10 => InlineKind::LineBreak,
                _ => {
                    self.lose(What::Character, How::Dropped, place);
                    continue;
                }
            };
            self.budget.memory(2 * size_of::<Inline>())?;
            if !now.is_empty() {
                out.push(Inline::text(std::mem::take(&mut now)));
            }
            out.push(Inline::new(kind));
        }
        if !now.is_empty() {
            self.budget.memory(size_of::<Inline>())?;
            out.push(Inline::text(now));
        }
        Ok(())
    }

    /// The paper, its margins, and what stands on every page.
    fn pages(&mut self, pages: &[u8], section: &mut Section, bands: [Piece<'_>; 2]) -> Result<(), Error> {
        let word = |at: usize| pages.get(at..at + 2).map_or(0, |two| u16::from_le_bytes([two[0], two[1]]));
        let long = |at: usize| Length::twips(word(at).into());
        let mut page = Page::default();
        let is_landscape = word(16) == 1;
        let [mut width, mut height] = [long(0), long(2)];
        if is_landscape {
            (width, height) = (height, width);
        }
        if PAPER.contains(&width) && PAPER.contains(&height) {
            [page.width, page.height] = [width, height];
        }
        let [left, top, wide, high] = [4, 6, 8, 10].map(long);
        let (right, bottom) = (page.width - left - wide, page.height - top - high);
        if wide >= Length::points(18) && right >= Length::ZERO {
            [page.margins.left, page.margins.right] = [left, right];
        }
        if high >= Length::points(18) && bottom >= Length::ZERO {
            [page.margins.top, page.margins.bottom] = [top, bottom];
        }
        let text = page.width - page.margins.left - page.margins.right;
        let mut made = [Bands::default(), Bands::default()];
        let mut is_on_first = [true; 2];
        for (at, (band, out)) in bands.into_iter().zip(&mut made).enumerate() {
            let looks = pages.get(24 + 8 * at..32 + 8 * at).unwrap_or(&[0; 8]);
            out.other = self.band(band, looks, text)?;
            is_on_first[at] = looks[7] != 0;
        }
        section.first_page_differs =
            made.iter().zip(is_on_first).any(|(band, on)| band.other.is_some() && !on);
        for (band, _) in made.iter_mut().zip(is_on_first).filter(|(_, on)| section.first_page_differs && *on)
        {
            band.first.clone_from(&band.other);
        }
        // How far their lower edges are from the text; a header has one line.
        let line = Length::twips(word(28).into()).min(Length::points(72));
        page.header = (page.margins.top - long(12) - line).max(Length::ZERO);
        page.footer = (page.margins.bottom - long(14)).max(Length::ZERO);
        section.page = page;
        [section.headers, section.footers] = made;
        section.first_page = Some(u32::from(word(40)) + 1).filter(|&number| number != 1);
        section.page_numbers = match word(44) {
            1 => NumberKind::UpperRoman,
            2 => NumberKind::LowerRoman,
            _ => NumberKind::Decimal,
        };
        Ok(())
    }

    /// A header or a footer, on a text that is so wide; none if nothing is in it.
    fn band(
        &mut self,
        (text, place): Piece<'_>,
        looks: &[u8],
        width: Length,
    ) -> Result<Option<Vec<Block>>, Error> {
        let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
        if text.iter().all(|&byte| byte == b' ') {
            return Ok(None);
        }
        let mut inlines = Vec::new();
        let mut from = 0;
        while from < text.len() {
            let sign = text[from..].windows(2).position(|two| two[0] == b'%' && field(two[1]).is_some());
            let end = sign.map_or(text.len(), |sign| from + sign);
            self.letters(&text[from..end], place + from, &mut inlines)?;
            if let Some(kind) = sign.and_then(|_| field(text[end + 1])) {
                self.budget.memory(2 * size_of::<Inline>() + 16)?;
                inlines.push(Inline::new(InlineKind::Field(Field { kind, result: Vec::new() })));
            }
            from = end + 2;
        }
        let chars = band_chars(looks);
        inlines.iter_mut().for_each(|inline| inline.props = chars.clone());
        let stop = |position, kind| TabStop { position, kind, ..TabStop::default() };
        let props = ParaProps {
            alignment: Some(alignment(looks[6].into()).unwrap_or(Alignment::Left)),
            // In two or three columns: what comes after a tab is at the right, or in the middle and at the right.
            tabs: match looks[6] {
                4 => Some(vec![stop(width, TabKind::Right)]),
                5 => Some(vec![stop(width.scaled(1, 2), TabKind::Center), stop(width, TabKind::Right)]),
                _ => None,
            },
            ..ParaProps::default()
        };
        Ok(Some(vec![Block::Paragraph(Paragraph { props, inlines, mark: chars, ..Paragraph::default() })]))
    }
}

/// No paper is smaller or larger.
const PAPER: std::ops::RangeInclusive<Length> = Length::twips(1440)..=Length::twips(22 * 1440);

/// What stands for a letter after a sign `%` in a header.
fn field(letter: u8) -> Option<FieldKind> {
    Some(match letter.to_ascii_uppercase() {
        b'P' => FieldKind::PageNumber,
        b'M' => FieldKind::PageCount,
        b'D' => FieldKind::Date,
        b'T' => FieldKind::Time,
        b'F' => FieldKind::Word("FILENAME".to_owned()),
        _ => return None,
    })
}
