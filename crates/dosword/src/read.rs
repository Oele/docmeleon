//! From a file of Word for DOS, or one of its two relatives, to a document.

mod divisions;
mod letters;

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place as Where, Rgb, Unit, What};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::{
    Alignment as Along, Border, BorderKind, Borders, CharProps, Document, Info, Inline, InlineKind,
    LineSpacing, Note, NoteId, NoteKind, NumbersAgain, Page, ParaProps, Paragraph, Picture, PictureId,
    PictureKind, PlacedPicture, Sides, Style, StyleId, StyleKind, TabKind, TabLeader, TabStop,
};

use crate::file::{
    Alignment, Band, Count, Division, File, FrameSides, Look, PICTURE_HEAD, Parts, Reference, Ruler, Stop,
    System,
};
use crate::{byte, names};

/// How high a line is that a paragraph says nothing of, in twips.
pub(crate) const LINE: i16 = 240;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let parts = file.parts(limits)?;
    let mut losses = Losses::new();
    for _ in 0..parts.damaged {
        losses.add(What::Damage, How::Dropped, Where::Document);
    }
    // One that is not said is that of America.
    let code_page =
        if parts.code_page != 0 && charset::is_dos(parts.code_page) { parts.code_page } else { 437 };
    let mut reader = Reader {
        parts: &parts,
        letters: letters::Letters::new(parts.system, code_page),
        page: Page::default(),
        last: None,
        look: 0,
        ruler: 0,
        styles: HashMap::new(),
        fonts_told: BTreeSet::new(),
        notes: parts.notes.iter().map(|note| note.at).zip((0..).map(NoteId)).collect(),
        counts: parts.counts.iter().map(|count| (count.at, count)).collect(),
        references: parts.references.iter().map(|reference| (reference.at, reference)).collect(),
        counted: HashMap::new(),
        ends: Vec::new(),
        document: Document::default(),
        losses,
        budget: Budget::new(limits),
        paragraph: 0,
        top: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

struct Reader<'a> {
    parts: &'a Parts<'a>,
    letters: letters::Letters,
    /// The page of the division that is being read.
    page: Page,
    /// The look of the last letter, and what it says beyond the usual.
    last: Option<(Look, CharProps, Option<StyleId>)>,
    /// Which of the looks and of the rulers holds where the reader is.
    look: usize,
    ruler: usize,
    styles: HashMap<u8, StyleId>,
    /// The fonts of which it is told that another stands for them.
    fonts_told: BTreeSet<u16>,
    notes: HashMap<usize, NoteId>,
    counts: HashMap<usize, &'a Count<'a>>,
    references: HashMap<usize, &'a Reference<'a>>,
    /// What Word's own numbers have come to.
    counted: HashMap<&'a [u8], u32>,
    /// The ends of places with names that are still to come, the last one first.
    ends: Vec<letters::End>,
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
    /// Where the part of the text starts that is being read, after its headers.
    top: usize,
}

/// A paragraph, and where it belongs.
struct Placed {
    band: Option<Band>,
    paragraph: Paragraph,
}

fn twips(n: i16) -> Length {
    Length::twips(n.into())
}

fn some(length: Length) -> Option<Length> {
    (length != Length::ZERO).then_some(length)
}

impl<'a> Reader<'a> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let usual = parts.system.look();
        self.document.default_chars = CharProps {
            font: Some(names::font(parts.system, usual.font).0.into()),
            size: Some(Length::new(usual.size.into(), Unit::HALF_POINT)),
            ..CharProps::default()
        };
        self.document.default_paras = ParaProps {
            line_spacing: (parts.system == System::Dos).then_some(LineSpacing::Exactly(twips(LINE))),
            widow_control: (parts.system == System::Dos).then_some(parts.widow_control),
            ..ParaProps::default()
        };
        let default_tab = if parts.default_tab == 0 { 720 } else { parts.default_tab };
        self.document.default_tab = Some(Length::twips(default_tab.into()));
        self.document.info = self.info();
        self.place_ends();
        self.name_styles();

        // The notes come after the text.
        let body = parts.notes.first().map_or(parts.text.len(), |first| first.text);
        self.budget.memory(parts.notes.len() * size_of::<Note>())?;
        self.document.notes = vec![Note::default(); parts.notes.len()];
        self.divisions(body)?;
        // One that is named in a note, or nowhere.
        for _ in parts.notes.iter().filter(|note| note.at >= body) {
            self.losses.add(What::Damage, How::Dropped, Where::Document);
        }
        self.notes()
    }

    /// Has all styles that the file uses, in the order of their numbers.
    fn name_styles(&mut self) {
        let rulers = self.parts.rulers.iter().map(|(_, ruler)| {
            let style = if ruler.is_styled { ruler.style } else { ruler.char_style };
            if style > names::PLAIN_PARAS { style } else { names::PLAIN_PARAS }
        });
        let looks = self.parts.looks.iter().filter(|(_, look)| look.is_styled).map(|(_, look)| look.style);
        let used: BTreeSet<u8> = looks.filter(|&style| style < names::PLAIN_PARAS).chain(rulers).collect();
        for number in used.into_iter().filter(|n| ![names::PLAIN_CHARS, names::PLAIN_PARAS].contains(n)) {
            self.style(number);
        }
    }

    fn info(&mut self) -> Info {
        let summary = &self.parts.summary;
        let said = |text: &[u8]| {
            let text = self.letters.plain(text);
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        let info = Info {
            title: said(&summary.title),
            subject: None,
            author: said(&summary.author),
            keywords: said(&summary.keywords),
            comment: said(&summary.comment),
        };
        for text in [&summary.operator, &summary.version] {
            if said(text).is_some() {
                self.losses.add(What::Info, How::Dropped, Where::Document);
            }
        }
        info
    }

    fn notes(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let ends = parts.notes.iter().skip(1).map(|next| next.text).chain([parts.text.len()]);
        for (id, (note, end)) in parts.notes.iter().zip(ends).enumerate() {
            let blocks = self.paragraphs(note.text..end)?;
            let blocks = blocks.into_iter().map(|placed| docmeleon_text::Block::Paragraph(placed.paragraph));
            self.document.notes[id].blocks = blocks.collect();
        }
        // Word counts the notes of each division anew.
        let auto = parts.notes.iter().zip(&self.document.notes).filter(|(_, note)| note.mark.is_none());
        let mut kinds = [None; 2];
        let mut again = [false; 2];
        for (place, note) in auto {
            let kind = usize::from(note.kind == NoteKind::Endnote);
            let division = parts.divisions.partition_point(|division| division.0 <= place.at);
            again[kind] |= *kinds[kind].get_or_insert(division) != division;
        }
        let numbers = [&mut self.document.footnotes, &mut self.document.endnotes];
        for (numbers, again) in numbers.into_iter().zip(again) {
            if again {
                numbers.again = NumbersAgain::Section;
            }
        }
        Ok(())
    }

    /// The paragraphs in a part of the text.
    fn paragraphs(&mut self, range: std::ops::Range<usize>) -> Result<Vec<Placed>, Error> {
        let parts = self.parts;
        let text = &parts.text[..];
        let usual = parts.system.ruler();
        let return_ends = parts.system == System::Macintosh;
        let mut out = Vec::<Placed>::new();
        let mut at = range.start;
        self.top = at;
        let mut new_page = false;
        let mut division = parts.divisions.partition_point(|division| division.0 <= at);
        while at < range.end {
            self.budget.work(1)?;
            while parts.rulers.get(self.ruler).is_some_and(|ruler| ruler.0 <= at) {
                self.ruler += 1;
            }
            while parts.divisions.get(division).is_some_and(|division| division.0 <= at) {
                division += 1;
            }
            let (stands_to, ruler) =
                parts.rulers.get(self.ruler).map_or((usize::MAX, &usual), |ruler| (ruler.0, &ruler.1));
            let division_to = parts.divisions.get(division).map_or(usize::MAX, |division| division.0);
            // A line feed ends a paragraph, and the carriage return before it goes with it; on the Macintosh a carriage return does.
            // So does the mark at the end of a division, and a page break that has nothing after it in its paragraph.
            let rest = &text[at..range.end];
            if ruler.is_picture {
                let next = rest.len().min(stands_to - at);
                let paragraph = self.picture(&rest[..next], ruler, std::mem::take(&mut new_page))?;
                self.push(ruler, paragraph, &mut out)?;
                at += next;
                continue;
            }
            let end = (0..rest.len()).find(|&n| match rest[n] {
                b'\n' => !return_ends,
                b'\r' => return_ends,
                byte::PAGE_BREAK => [division_to, stands_to].contains(&(at + n + 1)),
                _ => at + n + 1 == division_to,
            });
            self.budget.work(end.unwrap_or(rest.len()))?;
            let next = end.map_or(rest.len(), |end| end + 1);
            let is_division = at + next == division_to;
            let is_page = end.is_some_and(|end| rest[end] == byte::PAGE_BREAK);
            let len = match rest[..next] {
                [.., b'\r', b'\n'] => next - 2,
                [.., b'\n' | b'\r' | byte::PAGE_BREAK] if end.is_some() => next - 1,
                _ => next,
            };
            // A mark by itself is no paragraph, but for a new page before all text, which leaves an empty one.
            if len > 0 || !is_page || !is_division && at == self.top {
                let mut paragraph = self.start(ruler, std::mem::take(&mut new_page));
                let biggest = self.inlines(at..at + len, &mut paragraph)?;
                paragraph.mark = self.chars_at((at + len).min(at + next - 1)).0;
                self.spacing(ruler, biggest, &mut paragraph);
                self.push(ruler, paragraph, &mut out)?;
                // Headers come before all text.
                if ruler.band.is_some() && at == self.top {
                    self.top = at + next;
                }
            }
            new_page |= is_page && !is_division;
            at += next;
        }
        // The last paragraph is empty if there is one that starts where the text ends.
        let is_all = range.end == text.len();
        let start = parts.rulers.len().checked_sub(2).map_or(0, |before| parts.rulers[before].0);
        let is_marked = parts.divisions.last().is_some_and(|last| last.0 == range.end);
        let last = parts.rulers.last().filter(|_| is_all && !is_marked && start >= text.len());
        if last.is_some() || new_page || out.is_empty() {
            let ruler = last.map(|last| Ruler { band: None, ..last.1.clone() }).unwrap_or(usual);
            let mut paragraph = self.start(&ruler, new_page);
            paragraph.mark = self.chars_at(range.end.saturating_sub(1)).0;
            self.spacing(&ruler, 0, &mut paragraph);
            self.inlines(range.end..range.end, &mut paragraph)?;
            self.push(&ruler, paragraph, &mut out)?;
        }
        Ok(out)
    }

    fn push(&mut self, ruler: &Ruler, paragraph: Paragraph, out: &mut Vec<Placed>) -> Result<(), Error> {
        self.budget.memory(size_of::<Placed>() + paragraph.inlines.len() * size_of::<Inline>())?;
        out.push(Placed { band: ruler.band, paragraph });
        self.paragraph += 1;
        Ok(())
    }

    /// The style with this number. What it looks like is in another file, but for some things that all style sheets start with.
    fn style(&mut self, number: u8) -> StyleId {
        if let Some(&id) = self.styles.get(&number) {
            return id;
        }
        let id = StyleId(self.document.styles.len() as u32);
        let (chars, paras) = names::looks(number);
        self.document.styles.push(Style {
            name: names::style(number),
            kind: if number < names::PLAIN_PARAS { StyleKind::Character } else { StyleKind::Paragraph },
            chars,
            paras,
            ..Style::default()
        });
        self.styles.insert(number, id);
        self.lose(What::Style, How::Approximated);
        id
    }

    /// A paragraph with nothing in it.
    fn start(&mut self, ruler: &Ruler, new_page: bool) -> Paragraph {
        let number = if ruler.is_styled { ruler.style } else { ruler.char_style };
        let style = (number > names::PLAIN_PARAS).then(|| self.style(number));
        let mut props = ParaProps {
            page_break_before: new_page.then_some(true),
            outline_level: (ruler.level > 0 && names::heading(number) != Some(ruler.level))
                .then_some(ruler.level.min(9)),
            ..ParaProps::default()
        };
        if !ruler.is_styled {
            self.said(ruler, &mut props);
        } else if ruler.band.is_some() && !ruler.from_margin {
            props.left = some(Length::ZERO - self.page.margins.left);
            props.right = some(Length::ZERO - self.page.margins.right);
        }
        Paragraph { style, props, ..Paragraph::default() }
    }

    /// What a paragraph says itself.
    fn said(&mut self, ruler: &Ruler, props: &mut ParaProps) {
        // The edges of a header are those of the paper, but for the room where pages are bound. In DOS its tab stops are where those of
        // the text are.
        let [before, after] = if ruler.band.is_some() && !ruler.from_margin {
            [self.page.margins.left, self.page.margins.right]
        } else {
            [Length::ZERO; 2]
        };
        props.alignment = match ruler.alignment {
            Alignment::Left => None,
            Alignment::Center => Some(Along::Center),
            Alignment::Right => Some(Along::Right),
            Alignment::Justify => Some(Along::Justify),
        };
        (props.left, props.right) = (some(twips(ruler.left) - before), some(twips(ruler.right) - after));
        props.first_line = some(twips(ruler.first));
        (props.above, props.below) = (some(twips(ruler.above.max(0))), some(twips(ruler.below.max(0))));
        props.keep_together = ruler.keep_together.then_some(true);
        props.keep_with_next = ruler.keep_with_next.then_some(true);
        let before = if self.parts.system == System::Dos { Length::ZERO } else { before };
        let stops = ruler.stops.iter().map(stop);
        let stops = stops.map(|stop| TabStop { position: stop.position - before, ..stop });
        let stops: Vec<TabStop> = stops.filter(|stop| stop.position > Length::ZERO).collect();
        props.tabs = (!stops.is_empty()).then_some(stops);
        props.borders = self.borders(ruler);
        props.background = (ruler.shade > 0).then(|| Color::Rgb(shade(ruler.shade, ruler.shade_color)));
        // Where nothing else is said, the room around it and the edges that it counts from are as in many others.
        let place = &ruler.place;
        let is_placed = [place.along, place.down, place.width] != [0; 3];
        for is_there in [ruler.side_by_side, is_placed] {
            if is_there {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
        }
    }

    fn borders(&mut self, ruler: &Ruler) -> Option<Borders> {
        let color = ruler.frame.color;
        let color = if color == 0 { Color::Auto } else { Color::Rgb(names::color(color)) };
        let line = Border { color, ..line(ruler.frame.line) };
        let [left, right, top, bottom] = match ruler.frame.sides {
            FrameSides::None => [false; 4],
            FrameSides::Box => [true; 4],
            FrameSides::Lines(sides) => sides,
        }
        .map(|is_there| is_there.then_some(line));
        let sides = Sides { top, right, bottom, left };
        (sides != Sides::default()).then(|| Borders { sides, ..Borders::default() })
    }

    fn spacing(&mut self, ruler: &Ruler, biggest: u8, paragraph: &mut Paragraph) {
        paragraph.props.line_spacing = match (self.parts.system, ruler.spacing) {
            (System::Dos, line) => spacing(if ruler.is_styled { LINE } else { line }, biggest),
            (_, 1..) => Some(LineSpacing::Exactly(twips(ruler.spacing))),
            _ => None,
        };
    }

    /// A paragraph that is a picture.
    fn picture(&mut self, bytes: &[u8], ruler: &Ruler, new_page: bool) -> Result<Paragraph, Error> {
        let mut paragraph = self.start(ruler, new_page);
        let (head, data) = bytes.split_at(bytes.len().min(PICTURE_HEAD));
        let picture = Picture { kind: PictureKind::Pict, data: Arc::from(data) };
        self.budget.memory(data.len() + size_of::<Picture>() + size_of::<Inline>())?;
        let Some([width, height]) = picture.natural_size() else {
            self.lose(What::Picture, How::Dropped);
            return Ok(paragraph);
        };
        let shift = head.first_chunk().map_or(0, |&two| i16::from_be_bytes(two));
        if ruler.alignment == Alignment::Left {
            let left = paragraph.props.left.unwrap_or_default() + Length::points(shift.into());
            paragraph.props.left = some(left);
        }
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(picture);
        paragraph.inlines.push(Inline::new(InlineKind::Picture(PlacedPicture {
            picture: id,
            width: Some(width),
            height: Some(height),
            crop: Sides::default(),
            description: None,
        })));
        Ok(paragraph)
    }

    /// The paper and the margins of a division.
    fn paper(&mut self, division: &Division) -> Page {
        let twips = |n: u16| Length::twips(n.into());
        let columns = i64::from(division.columns.max(1));
        let text = twips(division.text_width).scaled(columns, 1) + twips(division.gap).scaled(columns - 1, 1);
        let positive = |length: Length| length.max(Length::ZERO);
        Page {
            width: twips(division.width),
            height: twips(division.height),
            margins: Sides {
                top: twips(division.top),
                right: positive(twips(division.width) - twips(division.left) - twips(division.gutter) - text),
                bottom: positive(twips(division.height) - twips(division.top) - twips(division.text_height)),
                left: twips(division.left),
            },
            gutter: twips(division.gutter),
            header: twips(division.header),
            footer: positive(twips(division.height) - twips(division.footer)),
        }
    }
}

/// What the lines around paragraphs look like.
pub(crate) fn line(number: u8) -> Border {
    let (kind, quarters) = match number {
        0 => (BorderKind::Single, 3),
        1 => (BorderKind::Single, 6),
        2 => (BorderKind::Double, 3),
        _ => (BorderKind::Single, 12),
    };
    Border { kind, width: Length::new(quarters, Unit::QUARTER_POINT), color: Color::Auto }
}

/// How far lines are apart if a file says this, and the biggest of their letters is of this size in half points. Word leaves lines as
/// they are said, but no program of today does what printers did with letters that are higher than their lines.
pub(crate) fn spacing(line: i16, biggest: u8) -> Option<LineSpacing> {
    if line <= 0 || i16::from(biggest) * 10 > line {
        return Some(LineSpacing::default());
    }
    (line != LINE).then(|| LineSpacing::Exactly(twips(line)))
}

fn stop(stop: &Stop) -> TabStop {
    TabStop {
        position: Length::twips(stop.at.into()),
        kind: match stop.kind {
            1 => TabKind::Center,
            2 => TabKind::Right,
            3 => TabKind::Decimal,
            4 => TabKind::Bar,
            _ => TabKind::Left,
        },
        leader: match stop.leader {
            1 => TabLeader::Dots,
            2 => TabLeader::Hyphens,
            3 => TabLeader::Line,
            _ => TabLeader::None,
        },
    }
}

/// So many percents of a colour on white.
pub(crate) fn shade(percents: u8, color: u8) -> Rgb {
    let color = names::color(color);
    let mix = |part: u16| {
        let missing = u32::from(u16::MAX - part) * u32::from(percents.min(100)) / 100;
        u16::MAX - missing as u16
    };
    Rgb::from_bytes(Rgb { red: mix(color.red), green: mix(color.green), blue: mix(color.blue) }.to_bytes())
}
