//! Pages: which sections share a kind of pages, and what is on these.
//!
//! A document has sections, and a file has kinds of pages, master pages. A section that starts on a new page has a kind of its own; one
//! that starts below another is a stretch of text with other columns on the same pages.

use docmeleon_core::{Error, How, Length, Place, What};
use docmeleon_text::{Block, Break, Columns, InlineKind, Page, Paragraph, Section, SectionStart, Sides};

use super::sheet::{Kind, is_letter};
use super::story::Flow;
use super::tags::Tags;
use super::{Writer, at_least_zero, has_text};
use crate::read::number_name;

/// The headers or the footers that a section has, also those that it has from the one before.
#[derive(Clone, Copy, Default)]
struct Bands<'a> {
    other: Option<&'a [Block]>,
    first: Option<&'a [Block]>,
    even: Option<&'a [Block]>,
}

impl Bands<'_> {
    fn is_none(&self) -> bool {
        self.other.is_none() && self.first.is_none() && self.even.is_none()
    }
}

/// Some sections on pages of one kind.
pub(super) struct Run<'a> {
    sections: &'a [Section],
    start: SectionStart,
    headers: Bands<'a>,
    footers: Bands<'a>,
    /// The name of the kind of its first page.
    master: String,
    /// What comes after it would go on where it ends, but has pages of another kind.
    is_cut: bool,
}

/// What a paragraph or a table says that starts a page of another kind.
#[derive(Clone, Debug)]
pub(super) struct Turn {
    pub(super) master: Option<String>,
    pub(super) number: Option<u32>,
}

/// Which pages a layout is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Usage {
    All,
    Left,
    Right,
}

/// Whether pages have a header, or a footer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Has {
    One,
    None,
    /// None, where other pages of the same section have one.
    OneElsewhere,
}

impl Has {
    fn of(bands: &Bands, all: &Bands) -> Has {
        match (bands.is_none(), all.is_none()) {
            (false, _) => Has::One,
            (true, true) => Has::None,
            (true, false) => Has::OneElsewhere,
        }
    }
}

/// Whether two parts of the text say the same. Mostly they are the same.
fn is_same(one: Option<&[Block]>, other: Option<&[Block]>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => std::ptr::eq(one, other) || one == other,
        (one, other) => one.is_none() && other.is_none(),
    }
}

/// Where a new page starts at the end of a paragraph, with nothing on it.
fn ends_with_page(p: &Paragraph) -> Option<usize> {
    let last = p.inlines.iter().rposition(|inline| !matches!(inline.kind, InlineKind::Bookmark(_)))?;
    (p.inlines[last].kind == InlineKind::Break(Break::Page)).then_some(last)
}

impl<'a> Writer<'a> {
    /// Puts the sections together that can be on the same pages.
    pub(super) fn runs(&mut self) -> Result<Vec<Run<'a>>, Error> {
        let document = self.document;
        let sections = &document.sections[..];
        let mut runs: Vec<Run> = Vec::new();
        let (mut headers, mut footers) = (Bands::default(), Bands::default());
        let mut from = 0;
        for (i, section) in sections.iter().enumerate() {
            self.budget.memory(size_of::<Run>())?;
            for (now, said) in [(&mut headers, &section.headers), (&mut footers, &section.footers)] {
                // Text that is said to be nothing is none.
                let over = |now: &mut Option<&'a [Block]>, said: &'a Option<Vec<Block>>| {
                    if let Some(blocks) = said {
                        *now = Some(&blocks[..]).filter(|blocks| !blocks.is_empty());
                    }
                };
                over(&mut now.other, &said.other);
                over(&mut now.first, &said.first);
                over(&mut now.even, &said.even);
            }
            // What no page shows is not there.
            let shown = |bands: Bands<'a>| Bands {
                other: bands.other,
                first: bands.first.filter(|_| section.first_page_differs),
                even: bands.even.filter(|_| document.even_pages_differ),
            };
            let (tops, ends) = (shown(headers), shown(footers));
            for said in [&section.headers, &section.footers] {
                let is_hidden = |said: &Option<Vec<Block>>, is_shown: bool| {
                    !is_shown && said.as_deref().is_some_and(has_text)
                };
                if is_hidden(&said.first, section.first_page_differs)
                    || is_hidden(&said.even, document.even_pages_differ)
                {
                    self.losses.add(What::Header, How::Dropped, Place::Document);
                }
            }
            let mut start = section.start;
            if let Some(run) = runs.last_mut()
                && matches!(start, SectionStart::Continuous | SectionStart::Column)
            {
                let is_like = |one: &Bands, other: &Bands| {
                    is_same(one.other, other.other) && is_same(one.even, other.even)
                };
                let is_on_same_pages = section.page == run.sections[0].page
                    && is_like(&run.headers, &tops)
                    && is_like(&run.footers, &ends);
                let of_run = &run.sections[0];
                // There is no other number or first page in the midst of a page.
                let has_more = section.first_page.is_some()
                    || section.page_numbers != of_run.page_numbers
                    || (section.first_page_differs && !(tops.first.is_none() && ends.first.is_none()));
                if is_on_same_pages {
                    if has_more || start == SectionStart::Column {
                        self.losses.add(What::Section, How::Approximated, Place::Document);
                    }
                    run.sections = &sections[from..=i];
                    continue;
                }
                self.losses.add(What::Section, How::Approximated, Place::Document);
                start = SectionStart::Page;
                run.is_cut = true;
            }
            from = i;
            let start = if runs.is_empty() { SectionStart::Page } else { start };
            let master = if i == 0 { "Standard".to_owned() } else { format!("Page_{}", runs.len() + 1) };
            runs.push(Run {
                sections: &sections[i..=i],
                start,
                headers: tops,
                footers: ends,
                master,
                is_cut: false,
            });
        }
        Ok(runs)
    }

    /// The master pages.
    pub(super) fn masters(&mut self, runs: &[Run<'a>]) -> Result<String, Error> {
        let mut out = Tags::default();
        let has_even = self.document.even_pages_differ;
        for run in runs {
            let section = &run.sections[0];
            let first_differs = section.first_page_differs;
            let usage = match run.start {
                SectionStart::EvenPage => Usage::Left,
                SectionStart::OddPage => Usage::Right,
                _ => Usage::All,
            };
            // One kind of pages has a header on all of them or on none. If only the first has one, or all but that, it is of a kind of
            // its own, unless its text then began elsewhere.
            let page = &section.page;
            let sides = [
                (&run.headers, page.margins.top, page.header),
                (&run.footers, page.margins.bottom, page.footer),
            ];
            let is_apart = first_differs
                && sides.into_iter().any(|(bands, margin, edge)| {
                    let is_later = bands.other.is_some() || (has_even && bands.even.is_some());
                    margin >= edge && bands.first.is_some() != is_later
                });
            if usage == Usage::All && !is_apart {
                let has = [&run.headers, &run.footers].map(|bands| Has::of(bands, bands));
                let layout = self.layout(run, Usage::All, has)?;
                out.start("style:master-page")
                    .say("style:name", &run.master)
                    .say("style:page-layout-name", &layout)
                    .line();
                for (names, bands) in [(HEADERS, &run.headers), (FOOTERS, &run.footers)] {
                    self.bands(names, bands, [has_even, first_differs], &mut out)?;
                }
                out.end().line();
                continue;
            }
            // Its first page is of a kind of its own, that all later ones have not.
            let after = format!("{}_after", run.master);
            let of_first = |bands: &Bands<'a>| {
                let usual = if usage == Usage::Left && has_even { bands.even } else { bands.other };
                Bands { other: if first_differs { bands.first } else { usual }, ..Bands::default() }
            };
            let of_later = |bands: &Bands<'a>| Bands { first: None, ..*bands };
            let first = [of_first(&run.headers), of_first(&run.footers)];
            let later = [of_later(&run.headers), of_later(&run.footers)];
            for (is_first, usage, bands) in [(true, usage, first), (false, Usage::All, later)] {
                let has = [Has::of(&bands[0], &run.headers), Has::of(&bands[1], &run.footers)];
                for (has, (_, margin, edge)) in has.iter().zip(sides) {
                    if *has == Has::OneElsewhere && margin < edge {
                        self.losses.add(What::Section, How::Approximated, Place::Document);
                    }
                }
                let layout = self.layout(run, usage, has)?;
                out.start("style:master-page")
                    .say("style:name", if is_first { &run.master } else { &after })
                    .say("style:page-layout-name", &layout);
                if is_first {
                    out.say("style:next-style-name", &after);
                }
                out.line();
                for (names, bands) in [HEADERS, FOOTERS].into_iter().zip(&bands) {
                    self.bands(names, bands, [has_even && !is_first, false], &mut out)?;
                }
                out.end().line();
            }
        }
        if runs.is_empty() {
            let layout =
                self.page_layout(&Section::default(), Usage::All, [Has::None; 2], &Columns::default())?;
            out.start("style:master-page")
                .say("style:name", "Standard")
                .say("style:page-layout-name", &layout)
                .end()
                .line();
        }
        Ok(out.finish())
    }

    /// Those on all pages of a kind, and if it `has` them those on left pages and on the first one.
    fn bands(
        &mut self,
        names: [&'static str; 3],
        bands: &Bands,
        has: [bool; 2],
        out: &mut Tags,
    ) -> Result<(), Error> {
        if bands.is_none() {
            return Ok(());
        }
        for (name, blocks, is_there) in
            [(names[0], bands.other, true), (names[1], bands.even, has[0]), (names[2], bands.first, has[1])]
        {
            if is_there {
                out.start(name).line();
                self.paid = out.len();
                // Pages without one have an empty one, where others have one.
                self.blocks(blocks.unwrap_or_default(), out, &mut Flow::default())?;
                out.end().line();
            }
        }
        Ok(())
    }

    /// The layout of pages that have headers and footers or not.
    fn layout(&mut self, run: &Run, usage: Usage, has: [Has; 2]) -> Result<std::rc::Rc<str>, Error> {
        let columns =
            if run.sections.len() == 1 { run.sections[0].columns.clone() } else { Columns::default() };
        self.page_layout(&run.sections[0], usage, has, &columns)
    }

    fn page_layout(
        &mut self,
        section: &Section,
        usage: Usage,
        has: [Has; 2],
        columns: &Columns,
    ) -> Result<std::rc::Rc<str>, Error> {
        let is_mirrored = self.document.mirrored_margins;
        let Page { width, height, margins, gutter, header, footer } = section.page;
        let mut style = Tags::default();
        style.start("style:page-layout");
        match usage {
            Usage::All if is_mirrored => {
                style.say("style:page-usage", "mirrored");
            }
            Usage::All => {}
            Usage::Left => {
                style.say("style:page-usage", "left");
            }
            Usage::Right => {
                style.say("style:page-usage", "right");
            }
        }
        // Where pages are bound there is no other margin than the one at that side.
        let mut sides = Sides { left: margins.left + gutter, ..margins };
        if is_mirrored && usage == Usage::Left {
            (sides.left, sides.right) = (sides.right, sides.left);
        }
        let all = [sides.top, sides.right, sides.bottom, sides.left, header, footer];
        if all.iter().any(|side| *side < Length::ZERO) {
            self.losses.add(What::Section, How::Approximated, Place::Document);
        }
        // From the edge of the paper to the header, and from there to the text.
        let split = |has: Has, margin: Length, edge: Length| {
            let (margin, edge) = (at_least_zero(margin), at_least_zero(edge));
            match has {
                Has::One => (edge, at_least_zero(margin - edge)),
                Has::None => (margin, Length::ZERO),
                // The text begins where it does on the others.
                Has::OneElsewhere => (margin.max(edge), Length::ZERO),
            }
        };
        let (top, header) = split(has[0], sides.top, header);
        let (bottom, footer) = split(has[1], sides.bottom, footer);
        style.start("style:page-layout-properties");
        style.say_length("fo:page-width", width).say_length("fo:page-height", height);
        let numbers = number_name(section.page_numbers);
        if numbers.is_none() {
            self.losses.add(What::Section, How::Approximated, Place::Document);
        }
        style.say("style:num-format", numbers.unwrap_or("1"));
        if is_letter(numbers) {
            style.say("style:num-letter-sync", "true");
        }
        style.say("style:print-orientation", if width > height { "landscape" } else { "portrait" });
        style.say_length("fo:margin-top", top).say_length("fo:margin-bottom", bottom);
        style.say_length("fo:margin-left", at_least_zero(sides.left));
        style.say_length("fo:margin-right", at_least_zero(sides.right));
        if columns.count > 1 {
            self.columns(columns, width - at_least_zero(sides.left) - at_least_zero(sides.right), &mut style);
        }
        style.start("style:footnote-sep").say("style:width", "0.5pt").say("style:rel-width", "33%");
        style.say("style:color", "#000000").say("style:line-style", "solid").say("style:adjustment", "left");
        style.say("style:distance-before-sep", "3pt").say("style:distance-after-sep", "3pt").end();
        style.end();
        style.start("style:header-style");
        if has[0] == Has::One {
            style.start("style:header-footer-properties").say_length("fo:min-height", header);
            style.say_length("fo:margin-bottom", Length::ZERO).say("style:dynamic-spacing", "false").end();
        }
        style.end().start("style:footer-style");
        if has[1] == Has::One {
            // All of it is room above the text, which takes of it what it needs: so it ends where it should.
            style.start("style:header-footer-properties").say_length("fo:min-height", footer);
            style.say_length("fo:margin-top", footer).say("style:dynamic-spacing", "true").end();
        }
        style.end();
        self.auto(Kind::Layout, style)
    }

    /// Columns in text that is so wide.
    fn columns(&mut self, columns: &Columns, width: Length, out: &mut Tags) {
        let count = columns.count.max(1);
        out.start("style:columns").say("fo:column-count", &count.to_string());
        out.say_length("fo:column-gap", at_least_zero(columns.gap));
        if columns.line {
            out.start("style:column-sep").say("style:width", "0.5pt").say("style:color", "#000000");
            out.say("style:height", "100%").say("style:style", "solid").end();
        }
        if columns.uneven.len() == usize::from(count) {
            // Each has the half of the room beside it in its own part.
            let (mut before, mut all) = (Length::ZERO, Length::ZERO);
            let mut parts = Vec::new();
            for (i, column) in columns.uneven.iter().enumerate() {
                let gap =
                    if i + 1 == columns.uneven.len() { Length::ZERO } else { at_least_zero(column.gap) };
                let after = gap.scaled(1, 2);
                let part = before + at_least_zero(column.width) + after;
                parts.push((part, before, after));
                all = all + part;
                before = gap - after;
            }
            // The last one ends where the text does: what is left is room beside it, and what is too much is taken from all.
            if let Some((part, _, end)) = parts.last_mut().filter(|_| all < width) {
                *end = width - all;
                *part = *part + *end;
                all = width;
            }
            if all > width {
                if all - width > Length::points(1) {
                    self.losses.add(What::Section, How::Approximated, Place::Document);
                }
                for (_, start, end) in &mut parts {
                    for side in [start, end] {
                        *side = side.scaled(width.smallest().max(0), all.smallest());
                    }
                }
            }
            // LibreOffice counts them in 16 bits; as many as go in there, so that they come back as they were.
            let twips = all.in_units(docmeleon_core::Unit::TWIP).max(1);
            let most = Length::from_smallest(if twips > 65_535 { 65_535 } else { twips * (65_535 / twips) });
            let (mut reached, mut last) = (Length::ZERO, 0);
            for (part, start, end) in parts {
                reached = reached + part;
                let now = most.scaled(reached.smallest(), all.smallest().max(1)).smallest();
                let part = now - std::mem::replace(&mut last, now);
                out.start("style:column").say("style:rel-width", &format!("{part}*"));
                out.say_length("fo:start-indent", start).say_length("fo:end-indent", end).end();
            }
        }
        out.end();
    }

    // The text.

    /// Writes the text of sections on pages of one kind.
    pub(super) fn run(&mut self, run: &Run, out: &mut Tags, flow: &mut Flow) -> Result<(), Error> {
        let (page, number) = (&run.sections[0].page, run.sections[0].first_page);
        let is_first = run.master == "Standard";
        if !is_first || number.is_some() {
            flow.turn = Some(Turn { master: Some(run.master.clone()), number });
        }
        if self.document.footnotes.again == docmeleon_text::NumbersAgain::Section {
            self.note_counts[0] = 0;
        }
        if self.document.endnotes.again == docmeleon_text::NumbersAgain::Section {
            self.note_counts[1] = 0;
        }
        let width =
            page.width - at_least_zero(page.margins.left + page.gutter) - at_least_zero(page.margins.right);
        for section in run.sections {
            let has_own_columns = run.sections.len() > 1 && section.columns.count > 1;
            if has_own_columns {
                let mut style = super::sheet::style_for("section");
                style.start("style:section-properties").say("text:dont-balance-text-columns", "false");
                self.columns(&section.columns, width, &mut style);
                let style = self.auto(Kind::Section, style)?;
                let name = format!("Section{}", self.id());
                out.start("text:section").say("text:style-name", &style).say("text:name", &name).line();
            }
            let is_last = run.sections.last().is_some_and(|last| std::ptr::eq(last, section));
            match section.blocks.split_last() {
                Some((Block::Paragraph(p), above))
                    if is_last && run.is_cut && ends_with_page(p).is_some() =>
                {
                    // The next page starts by itself now, and there would be an empty one between.
                    let mut p = p.clone();
                    if let Some(at) = ends_with_page(&p) {
                        p.inlines.remove(at);
                    }
                    if !above.is_empty() {
                        self.blocks(above, out, flow)?;
                    }
                    self.blocks(&[Block::Paragraph(p)], out, flow)?;
                }
                _ => self.blocks(&section.blocks, out, flow)?,
            }
            if has_own_columns {
                out.end().line();
            }
        }
        Ok(())
    }
}

const HEADERS: [&str; 3] = ["style:header", "style:header-left", "style:header-first"];
const FOOTERS: [&str; 3] = ["style:footer", "style:footer-left", "style:footer-first"];
