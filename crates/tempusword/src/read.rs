//! From the parts of a file to a document.

use std::collections::{BTreeMap, HashMap, HashSet};

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Bands, Block, CharProps, Document, Info, ParaProps, Paragraph, Section, Style, StyleId,
};

use crate::file::{Area, Code, File, Parts, codes};
use crate::fonts::Face;
use crate::indents;
use crate::looks::Look;
use crate::numbers::Numbers;
use crate::pages::Sheet;
use crate::story::{Part, Story, Variable};

/// Tab stops that a file does not say are half an inch apart.
const DEFAULT_TAB: Length = Length::points(36);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let len = file.to_bytes().len();
    budget.work(2 * len)?;
    // Styles, tab stops, layouts and the like come to less than this.
    budget.memory(len)?;
    let parts = file.parts();
    let mut losses = Losses::new();
    if !parts.is_whole {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    let survey = Survey::of(&parts);
    let is_line_by_line = survey.is_line_by_line();
    let faces: Vec<Face> = parts.fonts.iter().map(|name| Face::of(name)).collect();
    for (face, _) in faces.iter().zip(survey.letters).filter(|(_, letters)| *letters > 0) {
        if let Some(how) = face.how {
            losses.add(What::Font, how, Place::Document);
        }
    }
    let usual = (0..faces.len()).rev().max_by_key(|&n| survey.letters[n]).unwrap_or(0);
    let plain = Look::default().props(&faces[usual]);
    let mut document = Document {
        info: info(&parts, &mut losses),
        default_chars: CharProps { font: plain.font.clone(), size: plain.size, ..CharProps::default() },
        default_tab: Some(DEFAULT_TAB),
        ..Document::default()
    };
    let mut reader = Reader {
        budget,
        losses,
        parts: &parts,
        faces,
        plain,
        looks: HashMap::new(),
        styles: Vec::new(),
        unknown_styles: [false; 256],
        numbers: Numbers::default(),
        targets: survey.targets,
        places: HashSet::new(),
        variables: BTreeMap::new(),
        is_mirrored: false,
        is_line_by_line,
    };
    reader.styles(&mut document, &survey.styles)?;
    let body = Story::body(&mut reader)?;
    reader.sections(&mut document, body)?;
    if !reader.numbers.list.levels.is_empty() {
        document.lists.push(reader.numbers.list);
    }
    if reader.is_mirrored {
        reader.losses.add(What::ParagraphFormat, How::Approximated, Place::Document);
    }
    Ok((document, reader.losses))
}

/// What has to be known before the text is read.
struct Survey {
    /// How many letters there are of each font.
    letters: [usize; 256],
    /// Which styles the text has.
    styles: [bool; 256],
    /// The places that are referred to.
    targets: HashSet<u32>,
    /// How many lines end without the end of a paragraph, and how many of these are of blanks alone.
    lines: usize,
    blank_lines: usize,
}

impl Survey {
    fn of(parts: &Parts<'_>) -> Survey {
        let mut survey = Survey {
            letters: [0; 256],
            styles: [false; 256],
            targets: HashSet::new(),
            lines: 0,
            blank_lines: 0,
        };
        let mut is_blank = None;
        let mut font = 0;
        let mut target: Option<Vec<u8>> = None;
        for (_, code) in codes(parts.text, true) {
            match code {
                Code::Letters(letters) => {
                    survey.letters[font] += letters.len();
                    *is_blank.get_or_insert(true) &= letters.iter().all(|&letter| letter == b' ');
                    target = None;
                }
                Code::Short(code @ 0x20..=0x3f) => font = usize::from(code - 0x20),
                Code::Short(0x78) => target = Some(Vec::new()),
                Code::Short(0x79) => {
                    let digits = target.take().unwrap_or_default();
                    let number = digits
                        .iter()
                        .take(5)
                        .fold(0, |n, digit| n << 4 | u32::from(digit.wrapping_sub(0xe1)));
                    survey.targets.insert(number);
                }
                Code::Short(code) => {
                    if let Some(digits) = target.as_mut().filter(|digits| digits.len() < 9) {
                        digits.push(code);
                    }
                }
                Code::Control(end @ (0x0d | 0x0e)) => {
                    let is_blank = is_blank.take();
                    if end == 0x0d {
                        survey.lines += usize::from(is_blank.is_some());
                        survey.blank_lines += usize::from(is_blank == Some(true));
                    }
                    font = 0;
                }
                Code::Control(0x09..=0x0b | 0x11) => is_blank = Some(false),
                Code::Long(0xdd, [number, ..]) => survey.styles[usize::from(*number)] = true,
                _ => {}
            }
        }
        survey
    }

    /// Whether the text came in line by line from elsewhere. The program itself never leaves a line of blanks
    /// alone where it fills lines; in such a text each end of a line is meant.
    fn is_line_by_line(&self) -> bool {
        self.blank_lines > self.lines / 8
    }
}

/// A style as the text needs it: all that it says.
pub(crate) struct Known {
    pub id: Option<StyleId>,
    pub chars: CharProps,
    pub paras: ParaProps,
}

/// What headers and footers there are of a number, on a place of the page, and how much memory they take.
type Read = HashMap<(bool, u8, [i32; 2]), (Bands, usize)>;

pub(crate) struct Reader<'a> {
    pub budget: Budget,
    pub losses: Losses,
    pub parts: &'a Parts<'a>,
    /// The fonts by their numbers.
    pub faces: Vec<Face>,
    /// What is meant where nothing is said of letters.
    plain: CharProps,
    looks: HashMap<(Look, Option<usize>), CharProps>,
    pub styles: Vec<Known>,
    /// Those that are in a file of their own, and that it was told of.
    pub unknown_styles: [bool; 256],
    pub numbers: Numbers,
    /// The places that there are, and those that were read.
    pub targets: HashSet<u32>,
    pub places: HashSet<u32>,
    pub variables: BTreeMap<u16, Variable>,
    /// Whether left and right changed places on some pages.
    pub is_mirrored: bool,
    /// Whether the end of a line is always the end of a paragraph.
    pub is_line_by_line: bool,
}

impl<'a> Reader<'a> {
    /// What letters say beyond a style.
    pub(crate) fn chars(&mut self, look: Look, style: Option<usize>, is_text: bool) -> CharProps {
        if is_text && look.is_near() {
            self.losses.add(What::CharacterFormat, How::Approximated, Place::Document);
        }
        let known = self.looks.entry((look, style)).or_insert_with(|| {
            let props = look.props(&self.faces[usize::from(look.font) % self.faces.len()]);
            let base = style.and_then(|n| self.styles.get(n)).map(|style| &style.chars);
            props.beyond(base.unwrap_or(&CharProps::default()), &self.plain)
        });
        known.clone()
    }

    fn styles(&mut self, document: &mut Document, used: &[bool; 256]) -> Result<(), Error> {
        for (n, style) in self.parts.styles.iter().enumerate() {
            let mut look = Look::default();
            for code in style.looks() {
                look.take(code);
            }
            let chars = match style.font() {
                [] => look.props(&self.faces[0]),
                name => look.props(&Face::of(name)),
            };
            let stops = style.tabs().and_then(|n| self.parts.tabs.get(n)).map_or(&[][..], |set| set);
            self.budget.memory(size_of::<Style>() + 200 * stops.len())?;
            let paras = indents::of_style(style, stops);
            let name = letters(style.name());
            let is_wanted = !name.is_empty() || used[0x20 + n];
            let id = is_wanted.then_some(StyleId(document.styles.len() as u32));
            if is_wanted {
                document.styles.push(Style {
                    name: if name.is_empty() { format!("Style {}", n + 1) } else { name },
                    chars: chars.beyond(&CharProps::default(), &self.plain),
                    paras: paras.beyond(&ParaProps::default(), &indents::plain()),
                    ..Style::default()
                });
            }
            self.styles.push(Known { id, chars, paras });
        }
        Ok(())
    }

    fn sections(&mut self, document: &mut Document, body: Vec<Part>) -> Result<(), Error> {
        let mut read = Read::new();
        let mut told = HashSet::new();
        for part in body {
            if part.blocks.is_empty() {
                continue;
            }
            self.budget.memory(size_of::<Section>())?;
            let layout = usize::from(part.page.layout).checked_sub(1).and_then(|n| self.parts.layouts.get(n));
            let sheet = Sheet::of(layout);
            if !sheet.is_exact && told.insert(part.page.layout) {
                self.losses.add(What::Section, How::Approximated, Place::Document);
            }
            document.mirrored_margins |= sheet.is_mirrored;
            let mut blocks = part.blocks;
            let mut bands =
                [part.page.header, part.page.footer].into_iter().enumerate().map(|(n, number)| {
                    let is_new = !read.contains_key(&(n == 1, number, sheet.shifts[n]));
                    let bands = self.bands(&mut read, n == 1, number, sheet.shifts[n])?;
                    let is_new = is_new && bands.other.is_some();
                    if !sheet.is_beside[n] {
                        if is_new && sheet.is_over[n] {
                            self.losses.add(What::Header, How::Approximated, Place::Document);
                        }
                        return Ok(bands);
                    }
                    // No document has a header there. Its text is put behind that beside which it stands.
                    if is_new {
                        self.losses.add(What::Header, How::Replaced, Place::Document);
                        blocks.extend([bands.other, bands.even].into_iter().flatten().flatten());
                    }
                    Ok(Bands::default())
                });
            let (headers, footers) = (bands.next().transpose()?, bands.next().transpose()?);
            drop(bands);
            document.sections.push(Section {
                start: part.start,
                page: sheet.page,
                columns: sheet.columns,
                first_page: part.is_counted_anew.then_some(part.page.number.into()),
                headers: headers.unwrap_or_default(),
                footers: footers.unwrap_or_default(),
                blocks,
                ..Section::default()
            });
        }
        if document.sections.is_empty() {
            document.sections.push(Section { blocks: empty(), ..Section::default() });
        }
        let used: HashSet<(bool, usize)> = read.keys().map(|key| (key.0, key.1.into())).collect();
        for (is_footer, bands) in [(false, &self.parts.headers), (true, &self.parts.footers)] {
            for (n, band) in bands.iter().enumerate() {
                if !used.contains(&(is_footer, n + 1))
                    && [Some(band.odd), band.even].into_iter().flatten().any(has_letters)
                {
                    self.losses.add(What::Header, How::Dropped, Place::Byte(band.odd.place as u64));
                }
            }
        }
        let has_even = |bands: &Bands| bands.even.is_some();
        document.even_pages_differ =
            document.sections.iter().any(|section| has_even(&section.headers) || has_even(&section.footers));
        for is_footer in [false, true] {
            let mut was_there = false;
            for section in &mut document.sections {
                let bands = if is_footer { &mut section.footers } else { &mut section.headers };
                // Without one there is that of the section before.
                if bands.other.is_none() && was_there {
                    self.budget.memory(size_of::<Block>())?;
                    bands.other = Some(empty());
                }
                was_there |= bands.other.is_some();
                if document.even_pages_differ && bands.even.is_none() && bands.other.is_some() {
                    let weight = bands.other.iter().flatten().map(weight).sum();
                    self.budget.memory(weight)?;
                    bands.even = bands.other.clone();
                }
            }
        }
        Ok(())
    }

    /// The headers or the footers of a number, counted from 1.
    fn bands(
        &mut self,
        read: &mut Read,
        is_footer: bool,
        number: u8,
        shift: [i32; 2],
    ) -> Result<Bands, Error> {
        let Some(at) = usize::from(number).checked_sub(1) else { return Ok(Bands::default()) };
        if let Some((bands, weight)) = read.get(&(is_footer, number, shift)) {
            self.budget.memory(*weight)?;
            return Ok(bands.clone());
        }
        let left = self.budget.memory_left();
        let bands = if is_footer { &self.parts.footers } else { &self.parts.headers };
        let Some(band) = bands.get(at) else { return Ok(Bands::default()) };
        let mut one = |area: Area<'a>| -> Result<Option<Vec<Block>>, Error> {
            if has_letters(area) { Ok(Some(Story::band(self, area, shift)?)) } else { Ok(None) }
        };
        let other = one(band.odd)?;
        let even = band.even.map(&mut one).transpose()?;
        let bands = match even {
            Some(even) if even != other => {
                let some = |blocks: Option<Vec<Block>>| blocks.or_else(|| Some(empty()));
                Bands { other: some(other), even: some(even), ..Bands::default() }
            }
            _ => Bands { other, ..Bands::default() },
        };
        let weight = left.saturating_sub(self.budget.memory_left());
        read.insert((is_footer, number, shift), (bands.clone(), weight));
        Ok(bands)
    }
}

/// About how much memory a block takes.
fn weight(block: &Block) -> usize {
    match block {
        Block::Paragraph(paragraph) => {
            size_of::<Block>()
                + (paragraph.inlines.len() + paragraph.typed_label().len()) * 2 * size_of_val(&paragraph.mark)
        }
        Block::Table(_) => size_of::<Block>(),
    }
}

fn empty() -> Vec<Block> {
    vec![Block::Paragraph(Paragraph::default())]
}

/// Whether a header shows something.
fn has_letters(area: Area<'_>) -> bool {
    codes(area, false)
        .any(|(_, code)| matches!(code, Code::Letters(letters) if letters.iter().any(|&byte| byte != b' ')))
}

/// Text that is not in a font of the document.
fn letters(bytes: &[u8]) -> String {
    let face = Face::of(b"");
    let text: String = bytes.iter().map(|&byte| if byte < b' ' { ' ' } else { face.letter(byte) }).collect();
    text.trim().replace(charset::UNKNOWN, "?")
}

fn info(parts: &Parts<'_>, losses: &mut Losses) -> Info {
    let some = |text: String| Some(text).filter(|text| !text.is_empty());
    let author = letters(parts.author);
    let editor = letters(parts.editor);
    if !author.is_empty() && !editor.is_empty() && author != editor {
        losses.add(What::Info, How::Dropped, Place::Document);
    }
    let words = parts.key_words.map(letters);
    Info {
        title: some(letters(parts.title)),
        author: some(author).or(some(editor)),
        keywords: some(words.join(" ").trim().to_owned()),
        ..Info::default()
    }
}
