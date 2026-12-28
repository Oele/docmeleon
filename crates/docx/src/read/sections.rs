//! Sections, their pages and what stands above and below these (ECMA-376 part 1, 17.6), and the settings of a file (17.15).

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Block, Column, Columns, NoteKind, NoteNumbers, NumberKind, NumbersAgain, Page, Section, SectionStart,
    VerticalAlign,
};

use super::Reader;
use super::events::Events;
use super::lists::number_kind;
use super::properties::measure;
use crate::layout::layout_of;
use crate::names::{Event, Node, Of, Xml, has, is_on, val, val_of};

/// What the numbers of notes look like where nothing is said.
pub(crate) fn usual_numbers(kind: NoteKind) -> NoteNumbers {
    let numbers = match kind {
        NoteKind::Footnote => NumberKind::Decimal,
        NoteKind::Endnote => NumberKind::LowerRoman,
    };
    NoteNumbers { kind: numbers, ..NoteNumbers::default() }
}

/// What a `w:footnotePr` or `w:endnotePr` says over what is said for all of the text.
fn numbers(node: Option<&Node>, all: NoteNumbers) -> NoteNumbers {
    let Some(node) = node else { return all };
    let start = val_of(node, "numStart").and_then(|n| n.trim().parse().ok());
    NoteNumbers {
        kind: val_of(node, "numFmt").map_or(all.kind, |name| number_kind(name).unwrap_or_default()),
        start: start.unwrap_or(all.start),
        again: match val_of(node, "numRestart") {
            Some("eachSect") => NumbersAgain::Section,
            Some("eachPage") => NumbersAgain::Page,
            Some(_) => NumbersAgain::Never,
            None => all.again,
        },
    }
}

/// The paper, and the columns on it.
fn page_of(node: &Node) -> (Page, Columns) {
    let mut page = Page { header: Length::ZERO, footer: Length::ZERO, ..Page::default() };
    let measure_of = |node: Option<&Node>, name: &str| node.and_then(|n| n.get(name)).and_then(measure);
    let paper = node.child("pgSz");
    let side = |name, usual| measure_of(paper, name).filter(|n| *n > Length::ZERO).unwrap_or(usual);
    (page.width, page.height) = (side("w", page.width), side("h", page.height));
    let around = node.child("pgMar");
    // A negative one says that the text does not make way for a high header.
    let margin = |name, usual| {
        measure_of(around, name).map_or(usual, |n: Length| if n < Length::ZERO { -n } else { n })
    };
    let margins = &mut page.margins;
    (margins.top, margins.bottom) = (margin("top", margins.top), margin("bottom", margins.bottom));
    (margins.left, margins.right) = (margin("left", margins.left), margin("right", margins.right));
    page.gutter = margin("gutter", Length::ZERO);
    let band = Length::points(36);
    (page.header, page.footer) = (margin("header", band), margin("footer", band));

    let mut columns = Columns::default();
    if let Some(node) = node.child("cols") {
        columns.gap = measure_of(Some(node), "space").unwrap_or(columns.gap).max(Length::ZERO);
        columns.line = has(node, "sep");
        columns.count = node.get("num").and_then(|n| n.trim().parse().ok()).unwrap_or(1).clamp(1, 100);
        if matches!(node.get("equalWidth"), Some("0" | "false" | "off")) {
            let all = node.children.iter().filter(|n| n.is(Of::Word, "col")).take(100);
            let of = |node: &Node, name| measure_of(Some(node), name).unwrap_or_default().max(Length::ZERO);
            let uneven: Vec<Column> =
                all.map(|node| Column { width: of(node, "w"), gap: of(node, "space") }).collect();
            if uneven.len() > 1 {
                columns.count = uneven.len() as u16;
                columns.uneven = uneven;
                if let Some(last) = columns.uneven.last_mut() {
                    last.gap = Length::ZERO;
                }
            }
        }
    }
    (page, columns)
}

/// How wide the text is in a column of a section.
fn width_of(page: &Page, columns: &Columns) -> Length {
    let all = page.width - page.margins.left - page.margins.right - page.gutter;
    let count = i64::from(columns.count);
    let one = columns
        .uneven
        .first()
        .map_or_else(|| (all - columns.gap.scaled(count - 1, 1)).scaled(1, count), |column| column.width);
    one.max(Length::points(36))
}

impl<'p> Reader<'p> {
    /// How wide the text of each section is, which is said behind it.
    pub(super) fn survey(&mut self) -> Result<(), Error> {
        let text = &self.package.document.text;
        let mut xml = Xml::new(text);
        self.budget.work(text.len())?;
        while let Some(event) = xml.next() {
            if let Event::Start(e) = event
                && e.is(Of::Word, "sectPr")
            {
                let (page, columns) = page_of(&xml.node(e));
                self.budget.memory(size_of::<Length>())?;
                self.widths.push(width_of(&page, &columns));
            }
        }
        Ok(())
    }

    pub(super) fn width_of_section(&self, at: usize) -> Length {
        self.widths.get(at).copied().unwrap_or_else(|| width_of(&Page::default(), &Columns::default()))
    }

    pub(super) fn settings(&mut self) {
        let document = &mut self.document;
        document.default_tab = Some(Length::points(36));
        document.footnotes = usual_numbers(NoteKind::Footnote);
        document.endnotes = usual_numbers(NoteKind::Endnote);
        let mut parts_words = None;
        let mut layout = layout_of(None);
        let mut xml = Xml::new(&self.package.settings);
        while let Some(event) = xml.next() {
            let Event::Start(e) = event else { continue };
            if e.of != Of::Word || e.name == "settings" {
                continue;
            }
            let node = xml.node(e);
            match node.name {
                "evenAndOddHeaders" => document.even_pages_differ = is_on(&node),
                "mirrorMargins" => document.mirrored_margins = is_on(&node),
                "autoHyphenation" => parts_words = Some(is_on(&node)),
                "defaultTabStop" => {
                    document.default_tab = val(&node).and_then(measure).or(document.default_tab);
                }
                "footnotePr" => document.footnotes = numbers(Some(&node), document.footnotes),
                "endnotePr" => document.endnotes = numbers(Some(&node), document.endnotes),
                "compat" => layout = layout_of(Some(&node)),
                _ => {}
            }
        }
        layout.keep(document);
        self.has_tables_out = layout.has_tables_out();
        let own = &mut document.default_paras.hyphenation;
        *own = match parts_words {
            Some(true) => Some(own.unwrap_or(true)),
            other => other,
        };
    }

    /// The section that ends here, with its headers and footers, and without its text.
    pub(super) fn section(&mut self, node: Option<&Node<'p>>) -> Result<Section, Error> {
        let all = [self.document.footnotes, self.document.endnotes];
        let is_first = self.document.sections.is_empty();
        let Some(node) = node else { return Ok(Section::default()) };
        let (page, columns) = page_of(node);
        let numbered = node.child("pgNumType");
        let page_numbers = numbered.and_then(|n| n.get("fmt")).map(number_kind);
        if page_numbers == Some(None) {
            self.lose(What::Section, How::Approximated);
        }
        let mut section = Section {
            start: match val_of(node, "type") {
                Some("continuous") => SectionStart::Continuous,
                Some("nextColumn") => SectionStart::Column,
                Some("evenPage") => SectionStart::EvenPage,
                Some("oddPage") => SectionStart::OddPage,
                _ => SectionStart::Page,
            },
            page,
            columns,
            align: match val_of(node, "vAlign") {
                Some("center") => VerticalAlign::Middle,
                Some("bottom") => VerticalAlign::Bottom,
                _ => VerticalAlign::Top,
            },
            first_page: numbered.and_then(|n| n.get("start")?.trim().parse().ok()),
            page_numbers: page_numbers.flatten().unwrap_or_default(),
            first_page_differs: node.child("titlePg").is_some_and(|n| is_on(n)),
            ..Section::default()
        };
        let own =
            [("footnotePr", all[0]), ("endnotePr", all[1])].map(|(name, all)| numbers(node.child(name), all));
        if is_first {
            [self.document.footnotes, self.document.endnotes] = own;
        } else if own != all {
            self.lose(What::Note, How::Approximated);
        }
        if ["lnNumType", "pgBorders", "textDirection", "bidi"]
            .iter()
            .any(|name| node.child(name).is_some_and(|n| is_on(n) && val(n) != Some("lrTb")))
            || val_of(node, "vAlign") == Some("both")
            || node.child("docGrid").and_then(|n| n.get("type")).is_some_and(|kind| kind != "default")
        {
            self.lose(What::Section, How::Approximated);
        }
        if node.child("sectPrChange").is_some() {
            self.lose(What::Revision, How::Dropped);
        }
        let width = page.width - page.margins.left - page.margins.right - page.gutter;
        for band in &node.children {
            let bands = match band.name {
                "headerReference" => &mut section.headers,
                "footerReference" => &mut section.footers,
                _ => continue,
            };
            let place = match band.get("type") {
                Some("first") => &mut bands.first,
                Some("even") => &mut bands.even,
                _ => &mut bands.other,
            };
            let part = band.get_in(Of::Relation, "id").and_then(|id| self.package.bands.get(id));
            match part {
                Some(part) => *place = Some(self.band(part, width)?),
                None => self.lose(What::Header, How::Dropped),
            }
        }
        Ok(section)
    }

    fn band(&mut self, part: &'p super::package::Text, width: Length) -> Result<Vec<Block>, Error> {
        self.walk(&mut Events::new(&part.text), part, width, false)
    }
}
