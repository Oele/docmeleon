//! Sections: pages, columns, headers and footers.

use std::collections::HashMap;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::units::{length, number};
use docmeleon_packing::xml::{Element, Event, Xml};
use docmeleon_text::{
    Bands, Block, Columns, Counter, NoteNumbers, NumberKind, NumbersAgain, Page, Section, SectionStart,
};

use super::Reader;
use super::USUAL_ROOM;
use super::story::{Flow, Where};
use crate::names::{Names, Of};
use crate::props::{is_on, pairs};

/// No page is wider or higher than this: 22 inches is what other programs have, posters are larger.
const LARGEST: Length = Length::points(200 * 72);
/// Or smaller than this.
const SMALLEST: Length = Length::points(36);
const MOST_COLUMNS: u16 = 45;

/// The room between columns in a section that does not say it.
const GAP: Length = Length::points(18);

/// Which header or footer: on all pages without one of their own, on the first and on even ones.
const KINDS: usize = 3;

/// What is known of the pages of a file.
#[derive(Default)]
pub(super) struct Pages {
    size: Option<[Length; 2]>,
    /// The names of the headers and the footers of each section.
    named: Vec<[[Option<String>; KINDS]; 2]>,
    /// The texts of all of them by their names, and what memory they cost.
    bands: HashMap<String, (Vec<Block>, usize)>,
}

/// How notes are numbered: what comes behind `start` in the names of properties says it.
pub(super) fn note_numbers(props: &str, start: &str) -> NoteNumbers {
    let mut numbers = NoteNumbers::default();
    for (name, value) in pairs(props) {
        match name.strip_prefix(start) {
            Some("type") => {
                numbers.kind = match value {
                    value if value.starts_with("lower-roman") => NumberKind::LowerRoman,
                    value if value.starts_with("upper-roman") => NumberKind::UpperRoman,
                    value if value.starts_with("lower") => NumberKind::LowerLetter,
                    value if value.starts_with("upper") => NumberKind::UpperLetter,
                    _ => NumberKind::Decimal,
                }
            }
            Some("initial") => numbers.start = value.parse().unwrap_or(1),
            Some("restart-section") if is_on(value) => numbers.again = NumbersAgain::Section,
            Some("restart-page") if is_on(value) => numbers.again = NumbersAgain::Page,
            _ => {}
        }
    }
    numbers
}

impl Pages {
    /// Takes the size of the paper.
    pub(super) fn paper(&mut self, element: &Element<Of>) {
        let unit = element.attr("units").unwrap_or("in");
        let side = |name: &str| {
            let (_, _, own) = number(element.attr(name)?)?;
            let text = if own.is_empty() {
                format!("{}{unit}", element.attr(name)?)
            } else {
                element.attr(name)?.into()
            };
            length(&text).filter(|side| *side > SMALLEST && *side <= LARGEST)
        };
        if let (Some(width), Some(height)) = (side("width"), side("height")) {
            let is_wide = element.attr("orientation") == Some("landscape");
            self.size = Some(if is_wide && width < height { [height, width] } else { [width, height] });
        }
    }

    fn page(&self) -> Page {
        let usual = Page::default();
        let [width, height] = self.size.unwrap_or([usual.width, usual.height]);
        Page { width, height, header: Length::ZERO, footer: Length::ZERO, ..usual }
    }
}

impl<'a> Reader<'a> {
    /// Reads the text of all sections.
    pub(super) fn sections(&mut self, text: &'a str) -> Result<(), Error> {
        let mut xml = Xml::<Of>::new(text);
        let mut flow = Flow::new(Where::Body, USUAL_ROOM);
        while let Some(event) = xml.next() {
            self.place = xml.place();
            let Event::Start(element) = event else { continue };
            match element.known() {
                "abiword" | "awml" => {}
                "section" => {
                    let kind = element.attr("type").unwrap_or_default();
                    match kind.split('-').next() {
                        Some("header" | "footer") => self.band(&mut xml, &element)?,
                        _ => self.section(&mut xml, &element, &mut flow)?,
                    }
                }
                // Text that is in no section is in one that says nothing.
                "p" | "table" => {
                    if self.document.sections.is_empty() {
                        let nothing = Element { of: Of::Abi, name: "section", attributes: Vec::new() };
                        self.start_section(&nothing, &mut flow)?;
                    }
                    let mut blocks = Vec::new();
                    self.block(&mut xml, element, &mut flow, &mut blocks)?;
                    if let Some(section) = self.document.sections.last_mut() {
                        section.blocks.append(&mut blocks);
                    }
                }
                _ => Xml::skip(&mut xml),
            }
        }
        if self.document.sections.is_empty() {
            let page = self.pages.page();
            self.document.sections.push(Section { page, ..Section::default() });
            self.pages.named.push(Default::default());
        }
        Ok(())
    }

    fn section(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.start_section(element, flow)?;
        let blocks = self.blocks(xml, flow)?;
        if let Some(section) = self.document.sections.last_mut() {
            section.blocks = blocks;
        }
        Ok(())
    }

    fn start_section(&mut self, element: &Element<Of>, flow: &mut Flow) -> Result<(), Error> {
        let mut section = Section { page: self.pages.page(), ..Section::default() };
        let page = &mut section.page;
        let mut columns = Columns { gap: GAP, ..Columns::default() };
        let (mut starts_again, mut first) = (false, None);
        let mut has_unknown = false;
        for (name, value) in pairs(element.attr("props").unwrap_or_default()) {
            let side = || length(value).filter(|side| *side >= Length::ZERO);
            match name {
                "page-margin-left" => page.margins.left = side().unwrap_or(page.margins.left),
                "page-margin-right" => page.margins.right = side().unwrap_or(page.margins.right),
                "page-margin-top" => page.margins.top = side().unwrap_or(page.margins.top),
                "page-margin-bottom" => page.margins.bottom = side().unwrap_or(page.margins.bottom),
                "page-margin-header" => page.header = side().unwrap_or(page.header),
                "page-margin-footer" => page.footer = side().unwrap_or(page.footer),
                "columns" => columns.count = value.parse().unwrap_or(1).clamp(1, MOST_COLUMNS),
                "column-gap" => columns.gap = side().unwrap_or(columns.gap),
                "column-line" => columns.line = is_on(value),
                "page-width" => page.width = side().filter(|side| *side > SMALLEST).unwrap_or(page.width),
                "page-height" => page.height = side().filter(|side| *side > SMALLEST).unwrap_or(page.height),
                "section-restart" => starts_again = is_on(value),
                "section-restart-value" => first = value.parse().ok(),
                // How far the next section is below it.
                "section-space-after" => {}
                "section-max-column-height" => has_unknown |= length(value) != Some(Length::ZERO),
                "background-color" => has_unknown |= !matches!(value, "transparent" | "ffffff" | ""),
                "dom-dir" => has_unknown |= value == "rtl",
                "list-tag" | "page-orientation" | "text-align" => {}
                _ => has_unknown = true,
            }
        }
        if has_unknown {
            self.lose(What::Section, How::Dropped);
        }
        section.columns = columns;
        section.first_page = first.filter(|_| starts_again);
        flow.room = section.page.width - section.page.margins.left - section.page.margins.right;
        if columns_of(&section) > 1 {
            let gaps = section.columns.gap.scaled(columns_of(&section) - 1, 1);
            flow.room = (flow.room - gaps).scaled(1, columns_of(&section));
        }
        if flow.room <= Length::ZERO {
            flow.room = USUAL_ROOM;
        }
        let names = ["header", "footer"].map(|band| {
            ["", "-first", "-even"].map(|kind| {
                let name = element.attr(&format!("{band}{kind}")).filter(|name| !name.is_empty());
                name.map(str::to_owned)
            })
        });
        let size = names.iter().flatten().flatten().map(String::len).sum::<usize>();
        self.budget.memory(2 * (size + size_of::<Section>() + size_of_val(&names)))?;
        if let Some(before) = self.document.sections.last() {
            // A page can have one header and one size.
            let is_same = self.pages.named.last() == Some(&names) && before.page == section.page;
            section.start = if is_same { SectionStart::Continuous } else { SectionStart::Page };
        }
        section.first_page_differs = names.iter().any(|kinds| kinds[1].is_some());
        self.document.even_pages_differ |= names.iter().any(|kinds| kinds[2].is_some());
        self.pages.named.push(names);
        self.document.sections.push(section);
        Ok(())
    }

    /// Reads a header or a footer. Which pages of which section have it the section says.
    fn band(&mut self, xml: &mut Xml<'a, Of>, element: &Element<'a, Of>) -> Result<(), Error> {
        let before = self.budget.memory_left();
        let mut flow = Flow::new(Where::Band, USUAL_ROOM);
        let mut blocks = self.blocks(xml, &mut flow)?;
        self.show_labels(&mut blocks, &mut Counter::new())?;
        let cost = before - self.budget.memory_left();
        let Some(name) = element.attr("id") else {
            self.lose(What::Header, How::Dropped);
            return Ok(());
        };
        self.budget.memory(2 * name.len() + 100)?;
        self.pages.bands.insert(name.to_owned(), (blocks, cost));
        Ok(())
    }

    /// Gives the sections their headers and footers, which stand behind the text.
    pub(super) fn finish_pages(&mut self) -> Result<(), Error> {
        let mut sections = std::mem::take(&mut self.document.sections);
        let mut counter = Counter::new();
        for section in &mut sections {
            if section.blocks.is_empty() {
                self.budget.memory(2 * size_of::<Block>())?;
                section.blocks.push(Block::Paragraph(Default::default()));
            }
            self.show_labels(&mut section.blocks, &mut counter)?;
        }
        self.document.sections = sections;
        let named = std::mem::take(&mut self.pages.named);
        // How often each is used.
        let mut uses: HashMap<&str, usize> = HashMap::new();
        for name in named.iter().flatten().flatten().flatten() {
            *uses.entry(name).or_default() += 1;
        }
        let unused = self.pages.bands.iter().filter(|(name, (blocks, _))| {
            !uses.contains_key(&name[..]) && blocks.iter().any(|block| !is_empty(block))
        });
        for _ in 0..unused.count() {
            self.lose(What::Header, How::Dropped);
        }
        let has_even = self.document.even_pages_differ;
        // What the pages of the section before have.
        let mut now: [[Option<&str>; KINDS]; 2] = Default::default();
        for (at, names) in named.iter().enumerate() {
            let has_first = self.document.sections[at].first_page_differs;
            for (band, names) in names.iter().enumerate() {
                let mut bands = Bands::default();
                let own = names
                    .each_ref()
                    .map(|name| name.as_deref().filter(|name| self.pages.bands.contains_key(*name)));
                for kind in 0..KINDS {
                    if (kind == 1 && !has_first) || (kind == 2 && !has_even) {
                        continue;
                    }
                    let name = own[kind].or(own[0]);
                    if name == now[band][kind] {
                        continue;
                    }
                    now[band][kind] = name;
                    let blocks = match name.and_then(|name| self.pages.bands.get(name)) {
                        Some((blocks, cost)) => {
                            self.budget.memory(*cost)?;
                            blocks.clone()
                        }
                        None => {
                            self.budget.memory(2 * size_of::<Block>())?;
                            vec![Block::Paragraph(Default::default())]
                        }
                    };
                    let place = [&mut bands.other, &mut bands.first, &mut bands.even];
                    *place.into_iter().nth(kind).expect("there are three kinds") = Some(blocks);
                }
                let section = &mut self.document.sections[at];
                *(if band == 0 { &mut section.headers } else { &mut section.footers }) = bands;
            }
        }
        Ok(())
    }
}

fn columns_of(section: &Section) -> i64 {
    section.columns.count.into()
}

fn is_empty(block: &Block) -> bool {
    matches!(block, Block::Paragraph(paragraph) if paragraph.is_empty())
}
