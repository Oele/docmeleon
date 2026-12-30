//! From the blocks of a file to a document.

use std::collections::BTreeMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, What};
use docmeleon_packing::{charset, language};
use docmeleon_text::{
    Alignment, Block, CharProps, Document, Inline, InlineKind, Item, Label, LabelPart, Level, List, ListId,
    NumberKind, Page, ParaProps, Paragraph, Section, Sides, TabKind, TabLeader, TabStop, Underline,
};

use crate::file::{self, Code, File, Paper, Part, codes};

/// Things that a document from Word had, by the numbers that Pocket Word gives them.
mod kept {
    /// A tab stop.
    pub(super) const TAB: u16 = 0x2cd;
    /// What the left indent is more than the program can show, and the same of the first line.
    pub(super) const LEFT: u16 = 0x372;
    pub(super) const FIRST_LINE: u16 = 0x374;
    /// The margins, and the room at the back.
    pub(super) const LEFT_MARGIN: u16 = 0xfd3;
    pub(super) const RIGHT_MARGIN: u16 = 0xfd4;
    pub(super) const TOP_MARGIN: u16 = 0xfd5;
    pub(super) const BOTTOM_MARGIN: u16 = 0xfd6;
    pub(super) const GUTTER: u16 = 0xfd7;
    /// How large the document was shown.
    pub(super) const ZOOM: u16 = 0xfd8;
    /// Where the header and the footer are.
    pub(super) const HEADER: u16 = 0xfda;
    pub(super) const FOOTER: u16 = 0xfdb;
    /// The paper of the document, and that of a part of it.
    pub(super) const HEIGHT: u16 = 0xfe0;
    pub(super) const WIDTH: u16 = 0xfe1;
    pub(super) const PART_HEIGHT: u16 = 0xfe3;
    pub(super) const PART_WIDTH: u16 = 0xfe4;
}

/// The one colour that is known, that of links.
const BLUE: u16 = 6;
const LINK: Rgb = Rgb::from_bytes([0, 0, 255]);
/// How heavy letters are.
const USUAL: u16 = 4;
const BOLD: u16 = 7;
/// How far the text of an item is from its bullet, if the file has no indent.
const BULLET: Length = Length::points(18);
/// Paper is no smaller than an inch, and no larger than three feet: in twentieths of a point.
const LEAST: u32 = 1440;
const MOST: u32 = 51_840;
/// The usual paper. A file has another width if the lines were as wide as the screen.
const WIDTH: Length = Length::points(612);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let len = file.to_bytes().len();
    budget.work(len)?;
    budget.memory(len)?;
    let document = Document {
        default_chars: CharProps { size: Some(Length::points(10)), ..CharProps::default() },
        ..Document::default()
    };
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        document,
        fonts: BTreeMap::new(),
        page: Page { width: WIDTH, ..Page::default() },
        chars: CharProps::default(),
        inlines: Vec::new(),
    };
    let mut blocks = Vec::new();
    for (place, part) in file.parts() {
        match part {
            None => reader.lose(What::Damage, How::Dropped, place),
            Some(Part::Fonts(fonts)) => reader.fonts(fonts)?,
            Some(Part::Paper(paper)) => reader.paper(paper, place),
            Some(Part::Language(number)) => {
                reader.document.default_chars.language = language::name(number).map(Arc::from);
            }
            Some(Part::Paragraph(paragraph)) => {
                reader.budget.memory(size_of::<Block>())?;
                blocks.push(Block::Paragraph(reader.paragraph(&paragraph, place)?));
            }
            // The text says where it stood, and that it is lost.
            Some(Part::Object | Part::Nothing) => {}
            Some(Part::Unknown) => reader.lose(What::Unknown, How::Dropped, place),
        }
    }
    if blocks.is_empty() {
        blocks.push(Block::Paragraph(Paragraph::default()));
    }
    let mut page = reader.page;
    let Sides { top, bottom, left, right } = page.margins;
    let least = twips(LEAST);
    if page.width < left + right + least || page.height < top + bottom + least {
        page = Page::default();
        reader.losses.add(What::Section, How::Replaced, Place::Document);
    }
    reader.document.sections = vec![Section { page, blocks, ..Section::default() }];
    Ok((reader.document, reader.losses))
}

struct Reader {
    budget: Budget,
    losses: Losses,
    document: Document,
    fonts: BTreeMap<u16, Arc<str>>,
    page: Page,
    /// How the letters look from here on.
    chars: CharProps,
    /// What there is of the paragraph.
    inlines: Vec<Inline>,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn fonts(&mut self, fonts: Vec<file::Font>) -> Result<(), Error> {
        self.budget.memory(fonts.len() * 200)?;
        let named = fonts.into_iter().filter(|font| !font.name.is_empty());
        self.fonts.extend(named.map(|font| (font.number, font.name.into())));
        self.document.default_chars.font = self.fonts.values().next().cloned();
        Ok(())
    }

    fn paper(&mut self, paper: Paper, place: usize) {
        if paper.height > MOST || paper.margins.iter().any(|&margin| margin > MOST) {
            return self.lose(What::Section, How::Replaced, place);
        }
        self.page.height = twips(paper.height);
        let [left, right, top, bottom] = paper.margins.map(twips);
        self.page.margins = Sides { top, bottom, left, right };
    }

    fn paragraph(&mut self, paragraph: &file::Paragraph<'_>, place: usize) -> Result<Paragraph, Error> {
        self.chars = CharProps::default();
        let from = place + file::TEXT;
        let mut indents = [paragraph.left, paragraph.first_line].map(|n| twips(10).scaled(n.into(), 3));
        let mut tabs = Vec::new();
        let mut has_end = false;
        for (at, code) in codes(paragraph.text) {
            let place = from + at;
            match code {
                Code::Letters(letters) => self.text(letters.iter().copied().map(char::from).collect())?,
                Code::Letter(number) => self.letter(char::from_u32(number.into()), place)?,
                Code::Byte(byte) => self.letter(charset::decode(1252, &[byte]).chars().next(), place)?,
                Code::Tab => self.put(InlineKind::Tab)?,
                Code::End => has_end = true,
                Code::Object(_) => self.lose(What::Object, How::Dropped, place),
                Code::Kept(what, value) => match (what, value) {
                    (kept::LEFT, Some(more)) => indents[0] = indents[0] + twips(more),
                    (kept::FIRST_LINE, Some(more)) => indents[1] = indents[1] + twips(more),
                    (kept::TAB, Some(position)) => tabs.push(position),
                    _ => self.kept(what, value, place),
                },
                Code::Unknown => self.lose(What::Unknown, How::Dropped, place),
                code => self.look(code, place),
            }
        }
        if !has_end {
            self.lose(What::Damage, How::Dropped, place);
        }
        if paragraph.others != [0; 2] {
            self.lose(What::ParagraphFormat, How::Dropped, place);
        }
        let alignment = match paragraph.alignment {
            0 => None,
            1 => Some(Alignment::Right),
            2 => Some(Alignment::Center),
            3 => Some(Alignment::Justify),
            _ => {
                self.lose(What::ParagraphFormat, How::Dropped, place);
                None
            }
        };
        let label = paragraph.has_bullet.then(|| self.bullet());
        if paragraph.has_bullet && indents == [Length::ZERO; 2] {
            indents = [BULLET, Length::ZERO - BULLET];
        }
        tabs.sort_unstable();
        tabs.dedup();
        let stop =
            |position| TabStop { position: twips(position), kind: TabKind::Left, leader: TabLeader::None };
        let [left, first_line] = indents.map(|indent| (indent != Length::ZERO).then_some(indent));
        let props = ParaProps {
            alignment,
            left,
            first_line,
            tabs: (!tabs.is_empty()).then(|| tabs.into_iter().map(stop).collect()),
            ..ParaProps::default()
        };
        let inlines = std::mem::take(&mut self.inlines);
        Ok(Paragraph { props, label, inlines, mark: self.chars.clone(), ..Paragraph::default() })
    }

    /// A code for how letters look.
    fn look(&mut self, code: Code<'_>, place: usize) {
        let chars = &mut self.chars;
        match code {
            Code::Font(number) => {
                chars.font = self.fonts.get(&number).cloned();
                if chars.font.is_none() {
                    self.lose(What::Font, How::Dropped, place);
                }
            }
            Code::Size(points) => chars.size = (points > 0).then(|| Length::points(points.into())),
            Code::Color(number) => {
                chars.color = (number == BLUE).then_some(Color::Rgb(LINK));
                if number != BLUE && number != 0 {
                    self.lose(What::CharacterFormat, How::Dropped, place);
                }
            }
            Code::Weight(weight) => {
                chars.bold = (weight > USUAL).then_some(true);
                if weight != USUAL && weight != BOLD {
                    self.lose(What::CharacterFormat, How::Approximated, place);
                }
            }
            Code::Italic(is) => chars.italic = is.then_some(true),
            Code::Underlined(is) => chars.underline = is.then_some(Underline::Single),
            _ => {}
        }
    }

    /// Something that Pocket Word keeps from a document of Word.
    fn kept(&mut self, what: u16, value: Option<u32>, place: usize) {
        let page = &mut self.page;
        let length = match what {
            // How large the document was shown is no part of it.
            kept::ZOOM => return,
            kept::LEFT_MARGIN => Some(&mut page.margins.left),
            kept::RIGHT_MARGIN => Some(&mut page.margins.right),
            kept::TOP_MARGIN => Some(&mut page.margins.top),
            kept::BOTTOM_MARGIN => Some(&mut page.margins.bottom),
            kept::GUTTER => Some(&mut page.gutter),
            kept::HEADER => Some(&mut page.header),
            kept::FOOTER => Some(&mut page.footer),
            kept::HEIGHT | kept::PART_HEIGHT => Some(&mut page.height),
            kept::WIDTH | kept::PART_WIDTH => Some(&mut page.width),
            _ => None,
        };
        match (length, value) {
            (Some(length), Some(value)) if value <= MOST => *length = twips(value),
            // What is 0 is not there.
            (None, Some(0)) => {}
            _ => self.lose(What::Own, How::Dropped, place),
        }
    }

    fn letter(&mut self, letter: Option<char>, place: usize) -> Result<(), Error> {
        let letter = letter.filter(|letter| !letter.is_control() && *letter != charset::UNKNOWN);
        if letter.is_none() {
            self.lose(What::Character, How::Replaced, place);
        }
        self.text(letter.unwrap_or(charset::UNKNOWN).into())
    }

    fn text(&mut self, text: String) -> Result<(), Error> {
        self.budget.memory(text.len())?;
        if let Some(Inline { props, kind: InlineKind::Text(before), .. }) = self.inlines.last_mut()
            && *props == self.chars
        {
            before.push_str(&text);
            return Ok(());
        }
        self.put(InlineKind::Text(text))
    }

    fn put(&mut self, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        self.inlines.push(Inline { props: self.chars.clone(), ..Inline::new(kind) });
        Ok(())
    }

    /// What stands before an item. All bullets are those of one list.
    fn bullet(&mut self) -> Label {
        const SIGN: &str = "•";
        if self.document.lists.is_empty() {
            let paras = ParaProps {
                left: Some(BULLET),
                first_line: Some(Length::ZERO - BULLET),
                ..ParaProps::default()
            };
            let level = Level {
                kind: NumberKind::None,
                label: vec![LabelPart::Text(SIGN.into())],
                paras,
                ..Level::default()
            };
            self.document.lists.push(List { levels: vec![level], ..List::default() });
        }
        let sign = Inline::new(InlineKind::Text(SIGN.into()));
        Label {
            inlines: vec![sign, Inline::new(InlineKind::Tab)],
            item: Some(Item { list: ListId(0), level: 0, start: None }),
        }
    }
}

fn twips(count: u32) -> Length {
    Length::twips(count.into())
}
