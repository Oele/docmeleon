//! From a file of Final Writer or Final Copy to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::iff::{Chunk, Chunks};
use docmeleon_text::{
    Alignment, Bands, Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Lines,
    ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Section, Sides, TabKind, TabStop,
};

use crate::file::{
    self, CENTERED, File, JUSTIFIED, Kind, Look, RIGHT, Rule, Run, byte, long, name, tenths, word,
};
use crate::looks::{Face, Looks};
use crate::pages::{Sheet, Zone};
use crate::styles::{Styles, paras};

/// Tab stops are so far apart where a paragraph has none of its own.
const DEFAULT_TAB: Length = Length::points(36);
/// How long each part is in a chunk `SEC1`, and which of them is the text itself.
const PART: usize = 32;
const MAIN: usize = 5;
/// Where in a chunk `SHD1` its zone is.
const IN_HEAD: usize = 16;
/// Where in a chunk `TXOB` its letters are, after how many they are.
const DRAWN: usize = 178;
/// The numbers of their colour and of their style.
const DRAWN_COLOR: usize = 155;
const DRAWN_STYLE: usize = 157;
/// How much of a master page is empty between its header and its footer at least, and how high a line of it mostly is.
const EMPTY: Length = Length::points(28);
const LINE: Length = Length::points(14);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(2 * file.len())?;
    let survey = Survey::of(file, &mut budget)?;
    let document = Document {
        default_chars: survey.looks.usual(),
        default_tab: Some(DEFAULT_TAB),
        fonts: survey.looks.known_fonts(),
        ..Document::default()
    };
    let mut reader = Reader {
        document,
        budget,
        losses: Losses::new(),
        looks: survey.looks,
        styles: Styles::default(),
        sheet: survey.sheet,
        zone: survey.zone,
        part: Part::Body,
        texts: Default::default(),
        paragraph: None,
        is_fixed: false,
        run: None,
        object: Object::default(),
        has_no_picture: None,
        has_even: Vec::new(),
        drawn: Vec::new(),
    };
    reader.chunks(file)?;
    reader.finish()?;
    Ok((reader.document, reader.losses))
}

/// Goes through the chunks of a file. The length of a text is also in the chunk before it, and in some files only that one is right.
struct Walk<'a> {
    chunks: Chunks<'a>,
    run: Option<Run>,
}

impl<'a> Walk<'a> {
    fn of(file: &'a File<'_>) -> Result<Walk<'a>, Error> {
        Ok(Walk { chunks: file.chunks().ok_or(Error::NotThisFormat)?, run: None })
    }
}

impl<'a> Iterator for Walk<'a> {
    type Item = Chunk<'a>;

    fn next(&mut self) -> Option<Chunk<'a>> {
        let mut chunk = self.chunks.next()?;
        let run = self.run.take();
        if chunk.name == *b"ATTR" {
            self.run = Some(Run::of(chunk.data));
        }
        if let Some(run) = run.filter(|run| chunk.name == *b"CHRS" && run.len <= chunk.data.len()) {
            self.chunks.go_on_behind(&chunk, run.len);
            chunk.data = &chunk.data[..run.len];
        }
        Some(chunk)
    }
}

/// What has to be known of the whole of a file before its first paragraph is made.
struct Survey {
    looks: Looks,
    sheet: Sheet,
    zone: Zone,
}

impl Survey {
    fn of(file: &File<'_>, budget: &mut Budget) -> Result<Survey, Error> {
        let mut survey = Survey { looks: Looks::default(), sheet: Sheet::default(), zone: Zone::default() };
        let mut look = Look::default();
        let mut counts: HashMap<Look, usize> = HashMap::new();
        for Chunk { name, data, .. } in Walk::of(file)? {
            let from = |at: usize| data.get(at..).unwrap_or_default();
            match &name {
                b"FDTA" => survey.looks.add_font(data, budget)?,
                b"SWCL" => survey.looks.set_colors(data),
                b"PAGE" => {
                    survey.sheet = Sheet::of(data);
                    survey.zone = Zone::of_page(data);
                }
                b"PAG3" => survey.sheet = Sheet::of(data),
                b"SEC1" if data.len() >= PART * (MAIN + 1) => survey.zone = Zone::of(from(PART * MAIN)),
                b"ATTR" => look = Run::of(data).look,
                b"CHRS" => {
                    budget.memory(size_of::<Look>())?;
                    *counts.entry(look).or_default() += data.len();
                }
                _ => {}
            }
        }
        survey.looks.settle(&counts);
        Ok(survey)
    }
}

/// Where the text goes that is being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Body,
    /// The master pages: what is on all pages with an odd number, and on those with an even one.
    Right,
    Left,
}

/// Where an object is on the pages, in tenths of a point. The top is counted from that of the first page.
#[derive(Clone, Copy, Debug, Default)]
struct Object {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

struct Reader {
    document: Document,
    budget: Budget,
    losses: Losses,
    looks: Looks,
    styles: Styles,
    sheet: Sheet,
    zone: Zone,
    part: Part,
    /// What was read for each part.
    texts: [Vec<Paragraph>; 3],
    /// The paragraph that is being read.
    paragraph: Option<Paragraph>,
    /// Its lines are as high as its letters say.
    is_fixed: bool,
    run: Option<Run>,
    /// Where the last object is.
    object: Object,
    /// Where in the file it stands, if it is a picture and that has not come yet.
    has_no_picture: Option<usize>,
    /// For each part of the document whether its pages with an even number have something else on them.
    has_even: Vec<bool>,
    /// Letters that were drawn and pictures, with where they are.
    drawn: Vec<(Object, Paragraph)>,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn chunks(&mut self, file: &File<'_>) -> Result<(), Error> {
        let mut walk = Walk::of(file)?;
        for Chunk { name, place, data } in walk.by_ref() {
            match &name {
                b"PASD" => self.styles.add(data, &self.looks, &mut self.budget)?,
                b"SHD1" => {
                    self.end_section()?;
                    self.zone = Zone::of(data.get(IN_HEAD..).unwrap_or_default());
                }
                b"TBDY" => self.start_part(Part::Body),
                b"RMST" => self.start_part(Part::Right),
                b"LMST" => self.start_part(Part::Left),
                b"RULE" => {
                    self.end_paragraph();
                    self.budget.memory(size_of::<Paragraph>())?;
                    let rule = Rule::of(data);
                    self.is_fixed = rule.lines == file::Lines::Fixed;
                    if rule.lines == file::Lines::Unknown {
                        self.lose(What::ParagraphFormat, How::Approximated, place);
                    }
                    self.paragraph = Some(self.start_paragraph(&rule));
                }
                b"TABS" => self.add_stop(data)?,
                b"ATTR" => self.run = Some(Run::of(data)),
                b"CHRS" => {
                    let run = self.run.take().unwrap_or_default();
                    self.letters(data, run, place)?;
                }
                b"GINF" => self.object(data, place),
                b"TXOB" => self.drawn(data, place)?,
                b"FORM" if data.starts_with(b"ILBM") && self.has_no_picture.take().is_some() => {
                    self.picture(data, place)?;
                }
                // What was taken before, and how lists, buttons, the program and the printer were set.
                b"FDTA" | b"SWCL" | b"PAGE" | b"PAG3" | b"SEC1" | b"FORM" | b"ASCI" | b"BIBD" | b"BIBH"
                | b"BIBP" | b"BOXP" | b"BPAD" | b"BPAH" | b"BUTD" | b"DINF" | b"DISP" | b"DOC " | b"DSP2"
                | b"ENDP" | b"FNTD" | b"FNTH" | b"GRMR" | b"GRTX" | b"HFDA" | b"HYPH" | b"IDXD" | b"IDXH"
                | b"IDXL" | b"IDXP" | b"LINP" | b"MACD" | b"MACH" | b"OUTD" | b"OUTH" | b"OUTP" | b"OVLP"
                | b"PASH" | b"PICP" | b"PNDA" | b"PRGH" | b"PRN3" | b"PRNT" | b"SAVP" | b"SGHH" | b"SGVH"
                | b"SHPP" | b"SPEL" | b"STGP" | b"STYL" | b"SYDA" | b"TBLK" | b"TOCD" | b"TOCH" | b"TOCP"
                | b"TOID" | b"TOIH" | b"TOIP" | b"TSSD" | b"TSSH" => {}
                _ => self.lose(What::Unknown, How::Dropped, place),
            }
        }
        if let Some(place) = walk.chunks.damage() {
            self.lose(What::Damage, How::Dropped, place);
        }
        Ok(())
    }

    /// An object on the pages: its kind and where it is. Of text the letters follow.
    fn object(&mut self, data: &[u8], place: usize) {
        self.end_picture();
        let [left, top, width, height] = [300, 304, 308, 312].map(|at| long(data, at) as i32);
        self.object = Object { left, top, width, height };
        match long(data, 4) {
            // The area of the text, and text.
            9 | 5 => {}
            0x80 => self.has_no_picture = Some(place),
            _ => self.lose(What::Object, How::Dropped, place),
        }
    }

    /// Tells of a picture that did not come.
    fn end_picture(&mut self) {
        if let Some(place) = self.has_no_picture.take() {
            self.lose(What::Picture, How::Dropped, place);
        }
    }

    /// The picture of an object, which is a form in the file. We know where it is on the pages, but not where these begin in the text.
    fn picture(&mut self, data: &[u8], place: usize) -> Result<(), Error> {
        self.lose(What::Picture, How::Approximated, place);
        self.budget.memory(size_of::<Paragraph>() + size_of::<Picture>() + data.len())?;
        let picture = PictureId(self.document.pictures.len() as u32);
        let file = [&b"FORM"[..], &(data.len() as u32).to_be_bytes(), data].concat();
        self.document.pictures.push(Picture { kind: PictureKind::Ilbm, data: file.into() });
        let size = |size: i32| (1..0x4000).contains(&size).then_some(tenths(size));
        let placed = PlacedPicture {
            picture,
            width: size(self.object.width),
            height: size(self.object.height),
            crop: Sides::default(),
            description: None,
        };
        let props = ParaProps { left: self.left_of_object(), ..ParaProps::default() };
        let inlines = vec![Inline::new(InlineKind::Picture(placed))];
        self.drawn.push((self.object, Paragraph { props, inlines, ..Paragraph::default() }));
        Ok(())
    }

    /// How far the last object is from the left edge of the text, if it is.
    fn left_of_object(&self) -> Option<Length> {
        let left = Some(self.object.left).filter(|left| (0..0x4000).contains(left)).unwrap_or(0);
        let left = tenths((left - i32::from(self.zone.left)).max(0));
        Some(left).filter(|left| *left != Length::ZERO)
    }

    /// Letters that were drawn as an object.
    fn drawn(&mut self, data: &[u8], place: usize) -> Result<(), Error> {
        self.lose(What::Object, How::Approximated, place);
        let letters = data.get(DRAWN..).unwrap_or_default();
        let letters = &letters[..letters.len().min(word(data, DRAWN - 2).into())];
        self.budget.memory(size_of::<Paragraph>() + data.len())?;
        // A line is as high as its letters.
        let size = u16::try_from(self.object.height / 10).unwrap_or(0).min(400);
        let look = Look { color: byte(data, DRAWN_COLOR), style: byte(data, DRAWN_STYLE), ..Look::default() };
        let font = name(data.get(..DRAWN - 2).unwrap_or(data), 4);
        let props = self.looks.of(&Face::of(&font), size, look);
        let mut inlines = Vec::new();
        self.inlines(letters, &props, place + DRAWN, &mut inlines)?;
        let props = ParaProps { left: self.left_of_object(), ..ParaProps::default() };
        self.drawn.push((self.object, Paragraph { props, inlines, ..Paragraph::default() }));
        Ok(())
    }

    fn start_part(&mut self, part: Part) {
        self.end_paragraph();
        self.part = part;
    }

    fn start_paragraph(&self, rule: &Rule) -> Paragraph {
        let style = self.styles.id(rule.style);
        let below = self.styles.get(style).map(|style| &style.paras);
        let plain = ParaProps {
            alignment: Some(Alignment::Left),
            left: Some(Length::ZERO),
            right: Some(Length::ZERO),
            first_line: Some(Length::ZERO),
            line_spacing: Some(LineSpacing::Multiple(Lines::ONE)),
            page_break_before: Some(false),
            keep_with_next: Some(false),
            ..ParaProps::default()
        };
        let props = paras(rule).beyond(below.unwrap_or(&ParaProps::default()), &plain);
        Paragraph { style, props, ..Paragraph::default() }
    }

    fn end_paragraph(&mut self) {
        if let Some(paragraph) = self.paragraph.take() {
            self.texts[self.part as usize].push(paragraph);
        }
    }

    /// Takes a chunk `TABS`, which is one tab stop.
    fn add_stop(&mut self, data: &[u8]) -> Result<(), Error> {
        self.budget.memory(size_of::<TabStop>())?;
        let Some(paragraph) = &mut self.paragraph else { return Ok(()) };
        let stop = TabStop {
            position: tenths(long(data, 4).min(0x4000)),
            kind: match word(data, 0) {
                RIGHT => TabKind::Right,
                CENTERED => TabKind::Center,
                JUSTIFIED => TabKind::Decimal,
                _ => TabKind::Left,
            },
            ..TabStop::default()
        };
        let stops = paragraph.props.tabs.get_or_insert_default();
        stops.push(stop);
        stops.sort_by_key(|stop| stop.position);
        Ok(())
    }

    /// Letters that look alike, or what a field showed.
    fn letters(&mut self, text: &[u8], run: Run, place: usize) -> Result<(), Error> {
        let Some(mut paragraph) = self.paragraph.take() else {
            if !text.is_empty() {
                self.lose(What::Unknown, How::Dropped, place);
            }
            return Ok(());
        };
        if self.is_fixed && run.line > 0 {
            let line = Length::points(run.line.min(1000).into());
            paragraph.props.line_spacing = Some(LineSpacing::Exactly(line));
        }
        let plain = self.looks.plain();
        let (props, has_more) = self.looks.props(run.look);
        let below = self.styles.get(paragraph.style).map(|style| &style.chars);
        let props = match below {
            Some(below) => props.beyond(below, &plain),
            None => props.clone(),
        };
        if has_more && !text.is_empty() {
            self.lose(What::CharacterFormat, How::Dropped, place);
        }
        // What is before a number belongs to it as well, such as "Page 1".
        let digits = text.iter().rev().take_while(|byte| byte.is_ascii_digit() || **byte == b'#').count();
        let (before, shown) = match run.kind {
            Kind::Letters => (text, None),
            Kind::Date => (&text[..0], Some((FieldKind::Date, text))),
            Kind::PageNumber => {
                let (before, number) = text.split_at(text.len() - digits);
                let number = if number == b"#" { &number[..0] } else { number };
                (before, Some((FieldKind::PageNumber, number)))
            }
        };
        self.inlines(before, &props, place, &mut paragraph.inlines)?;
        if let Some((kind, shown)) = shown {
            let mut result = Vec::new();
            self.inlines(shown, &props, place + before.len(), &mut result)?;
            self.budget.memory(size_of::<Inline>())?;
            let field = InlineKind::Field(Field { kind, result });
            paragraph.inlines.push(Inline { props: props.clone(), ..Inline::new(field) });
        }
        paragraph.mark = props;
        self.paragraph = Some(paragraph);
        Ok(())
    }

    fn inlines(
        &mut self,
        text: &[u8],
        props: &CharProps,
        place: usize,
        inlines: &mut Vec<Inline>,
    ) -> Result<(), Error> {
        let mut letters = String::new();
        let mut put = |kind: InlineKind, budget: &mut Budget| -> Result<(), Error> {
            budget.memory(size_of::<Inline>())?;
            inlines.push(Inline { props: props.clone(), ..Inline::new(kind) });
            Ok(())
        };
        self.budget.memory(2 * text.len())?;
        for (at, &byte) in text.iter().enumerate() {
            let kind = match byte {
                b'\t' => InlineKind::Tab,
                b'\n' | b'\r' => InlineKind::LineBreak,
                0..b' ' | 0x7f..=0x9f => {
                    self.losses.add(What::Character, How::Dropped, Place::Byte((place + at) as u64));
                    continue;
                }
                _ => {
                    letters.push(byte.into());
                    continue;
                }
            };
            if !letters.is_empty() {
                put(InlineKind::Text(std::mem::take(&mut letters)), &mut self.budget)?;
            }
            put(kind, &mut self.budget)?;
        }
        if !letters.is_empty() {
            put(InlineKind::Text(letters), &mut self.budget)?;
        }
        Ok(())
    }

    fn end_section(&mut self) -> Result<(), Error> {
        self.end_paragraph();
        self.part = Part::Body;
        let [body, right, left] = std::mem::take(&mut self.texts);
        if body.is_empty() && right.is_empty() && left.is_empty() {
            return Ok(());
        }
        // Some of it may be there twice.
        self.budget.memory(size_of::<Section>() + (right.len() + left.len()) * size_of::<Paragraph>())?;
        let ([right_top, right_foot], [left_top, left_foot]) = (master(right), master(left));
        // If there is nothing on the left one, both are the same.
        self.has_even.push(left_top.is_some() || left_foot.is_some());
        let is_first = self.document.sections.is_empty();
        let bands = |odd, even: Option<Vec<Block>>| Bands { other: odd, even, first: None };
        self.document.sections.push(Section {
            page: self.sheet.page(&self.zone),
            columns: Sheet::columns(&self.zone),
            first_page: Some(self.zone.first.into()).filter(|&first| first > 0 && !(is_first && first == 1)),
            headers: bands(right_top, left_top),
            footers: bands(right_foot, left_foot),
            blocks: body.into_iter().map(Block::Paragraph).collect(),
            ..Section::default()
        });
        Ok(())
    }

    fn finish(&mut self) -> Result<(), Error> {
        self.end_picture();
        self.end_section()?;
        if self.document.sections.is_empty() {
            self.document.sections.push(Section::default());
        }
        // That holds for the whole of a document: a part that has the same on all pages has it twice then.
        if self.has_even.contains(&true) {
            self.document.even_pages_differ = true;
            for (section, _) in
                self.document.sections.iter_mut().zip(&self.has_even).filter(|(_, has)| !**has)
            {
                for bands in [&mut section.headers, &mut section.footers] {
                    bands.even = bands.other.clone();
                }
            }
        }
        self.drawn.sort_by_key(|(object, _)| (object.top, object.left));
        let drawn =
            std::mem::take(&mut self.drawn).into_iter().map(|(_, paragraph)| Block::Paragraph(paragraph));
        if let Some(section) = self.document.sections.last_mut() {
            section.blocks.extend(drawn);
            if section.blocks.is_empty() {
                section.blocks.push(Block::Paragraph(Paragraph::default()));
            }
        }
        self.document.styles = std::mem::take(&mut self.styles).finish();
        Ok(())
    }
}

/// The header and the footer that are on a master page. That is a page of text as any other: its middle is empty where the text goes.
fn master(paragraphs: Vec<Paragraph>) -> [Option<Vec<Block>>; 2] {
    let has_text = |paragraph: &Paragraph| !paragraph.inlines.is_empty();
    let Some(last) = paragraphs.iter().rposition(has_text) else { return [None, None] };
    // The highest row of empty paragraphs before that.
    let (mut highest, mut most) = (0..0, Length::ZERO);
    let (mut start, mut height) = (0, Length::ZERO);
    for (at, paragraph) in paragraphs[..=last].iter().enumerate() {
        if has_text(paragraph) {
            if height > most {
                (highest, most) = (start..at, height);
            }
            (start, height) = (at + 1, Length::ZERO);
        } else {
            // The program itself fills a page with one to three of them, with lines of up to 255 points.
            let line = match paragraph.props.line_spacing {
                Some(LineSpacing::Exactly(line)) => line,
                _ => LINE,
            };
            height = height + line;
        }
    }
    let mut header: Vec<Block> = paragraphs.into_iter().map(Block::Paragraph).collect();
    if most < EMPTY {
        return [Some(header), None];
    }
    let footer = header.split_off(highest.end);
    header.truncate(highest.start);
    [Some(header).filter(|header| !header.is_empty()), Some(footer)]
}
