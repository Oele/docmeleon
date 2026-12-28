//! Sections with their pages, headers and footers, and the settings of the file.

use docmeleon_core::{Error, How, Length, Place, What};
use docmeleon_text::{
    Block, Columns, Document, NoteKind, NoteNumbers, NumberKind, NumbersAgain, Section, SectionStart,
    VerticalAlign,
};
use docmeleon_word::write::columns_of;
use docmeleon_word::write::paras::{room, twips};

use super::properties::{number_kind, put, switch};
use super::story::Within;
use super::{HEAD, MAIN, Part, RELATIONS, Story, Writer};
use crate::layout::write_layout;
use crate::read::sections::usual_numbers;

/// The largest paper that Word has: 22 inches.
const LARGEST: Length = Length::points(22 * 72);

impl<'a> Writer<'a> {
    /// What is said of a section at its end. Its headers and footers become parts of their own.
    pub(super) fn section(&mut self, section: &'a Section) -> Result<String, Error> {
        let mut out = String::from("<w:sectPr>");
        for (kind, bands) in [("header", &section.headers), ("footer", &section.footers)] {
            for (pages, blocks) in [("default", &bands.other), ("first", &bands.first), ("even", &bands.even)]
            {
                if let Some(blocks) = blocks {
                    let name = self.band(kind, blocks)?;
                    let id = self.part.relations.add(&format!("{RELATIONS}{kind}"), &name, false);
                    put!(out, "<w:{kind}Reference w:type=\"{pages}\" r:id=\"{id}\"/>");
                }
            }
        }
        // For who does not look at the settings.
        for (kind, name, own) in self.note_numbers() {
            note_numbers(&mut out, name, kind, own, "");
        }
        let start = match section.start {
            SectionStart::Page => "nextPage",
            SectionStart::Continuous => "continuous",
            SectionStart::Column => "nextColumn",
            SectionStart::EvenPage => "evenPage",
            SectionStart::OddPage => "oddPage",
        };
        put!(out, "<w:type w:val=\"{start}\"/>");
        let page = &section.page;
        if page.width > LARGEST || page.height > LARGEST {
            self.lose(What::Section, How::Approximated);
        }
        let [width, height] = [page.width, page.height].map(|side| twips(side).max(1));
        put!(out, "<w:pgSz w:w=\"{width}\" w:h=\"{height}\"");
        out.push_str(if width > height { " w:orient=\"landscape\"/>" } else { "/>" });
        out.push_str("<w:pgMar");
        for (name, length) in [
            ("top", page.margins.top),
            ("right", page.margins.right),
            ("bottom", page.margins.bottom),
            ("left", page.margins.left),
            ("header", page.header),
            ("footer", page.footer),
            ("gutter", page.gutter),
        ] {
            put!(out, " w:{name}=\"{}\"", room(length));
        }
        out.push_str("/>");
        if section.page_numbers != NumberKind::Decimal || section.first_page.is_some() {
            out.push_str("<w:pgNumType");
            if section.page_numbers != NumberKind::Decimal {
                put!(out, " w:fmt=\"{}\"", number_kind(section.page_numbers));
            }
            if let Some(n) = section.first_page {
                put!(out, " w:start=\"{}\"", n.min(i32::MAX as u32));
            }
            out.push_str("/>");
        }
        columns(&mut out, &section.columns);
        if !columns_of(&section.columns).1 {
            self.lose(What::Section, How::Approximated);
        }
        match section.align {
            VerticalAlign::Top => {}
            VerticalAlign::Middle => out.push_str("<w:vAlign w:val=\"center\"/>"),
            VerticalAlign::Bottom => out.push_str("<w:vAlign w:val=\"bottom\"/>"),
        }
        if section.first_page_differs {
            out.push_str("<w:titlePg/>");
        }
        out.push_str("</w:sectPr>");
        Ok(out)
    }

    /// Writes a header or a footer as a part. Its name.
    fn band(&mut self, kind: &'static str, blocks: &'a [Block]) -> Result<String, Error> {
        let part = Part::new(if kind == "header" { "hdr" } else { "ftr" });
        let around = std::mem::replace(&mut self.part, part);
        let story = std::mem::replace(&mut self.story, Story { within: Within::Band, ..Story::default() });
        let blocks: Vec<_> = blocks.iter().collect();
        self.blocks(&blocks, None)?;
        self.end_story();
        self.story = story;
        let mut part = std::mem::replace(&mut self.part, around);
        part.text.push_str(if kind == "header" { "</w:hdr>" } else { "</w:ftr>" });
        let name = format!("{kind}{}.xml", self.parts.len() + 1);
        self.budget.memory(size_of::<Part>() + 256)?;
        self.parts.push((name.clone(), kind, part));
        Ok(name)
    }

    /// The numbers of notes that are not as usual, each with its name.
    fn note_numbers(&self) -> Vec<(NoteKind, &'static str, NoteNumbers)> {
        let Document { footnotes, endnotes, .. } = self.document;
        let mut endnotes = *endnotes;
        if endnotes.again == NumbersAgain::Page {
            // They do not stand on the pages that they belong to.
            endnotes.again = NumbersAgain::Never;
        }
        let all =
            [(NoteKind::Footnote, "footnotePr", *footnotes), (NoteKind::Endnote, "endnotePr", endnotes)];
        all.into_iter().filter(|(kind, _, own)| *own != usual_numbers(*kind)).collect()
    }

    /// The part with what holds for the whole file.
    pub(super) fn settings(&mut self) -> String {
        let document = self.document;
        let mut out = format!("{HEAD}<w:settings {MAIN}>");
        switch(&mut out, "mirrorMargins", document.mirrored_margins.then_some(true));
        if let Some(tab) = document.default_tab {
            put!(out, "<w:defaultTabStop w:val=\"{}\"/>", room(tab));
        }
        let is_hyphenated = match document.default_paras.hyphenation {
            _ if self.styles.standing.is_hyphenated => Some(true),
            own => own,
        };
        switch(&mut out, "autoHyphenation", is_hyphenated);
        switch(&mut out, "evenAndOddHeaders", document.even_pages_differ.then_some(true));
        if document.endnotes.again == NumbersAgain::Page {
            self.losses.add(What::Note, How::Approximated, Place::Document);
        }
        let own = self.note_numbers();
        for (i, (kind, name)) in
            [(NoteKind::Footnote, "footnote"), (NoteKind::Endnote, "endnote")].into_iter().enumerate()
        {
            // The lines between the text and the notes.
            let lines = if self.notes[i].1 > 0 {
                [-1, 0].map(|id| format!("<w:{name} w:id=\"{id}\"/>")).concat()
            } else {
                String::new()
            };
            let own = own.iter().find(|(of, ..)| *of == kind).map(|(.., own)| *own);
            if own.is_some() || !lines.is_empty() {
                let own = own.unwrap_or_else(|| usual_numbers(kind));
                note_numbers(&mut out, &format!("{name}Pr"), kind, own, &lines);
            }
        }
        write_layout(&self.layout, &mut out);
        out.push_str("</w:settings>");
        out
    }
}

/// How notes of a kind are counted, where that is not as usual, with what else is said of them.
fn note_numbers(out: &mut String, name: &str, kind: NoteKind, own: NoteNumbers, more: &str) {
    let usual = usual_numbers(kind);
    put!(out, "<w:{name}>");
    if own.kind != usual.kind {
        put!(out, "<w:numFmt w:val=\"{}\"/>", number_kind(own.kind));
    }
    if own.start != usual.start {
        put!(out, "<w:numStart w:val=\"{}\"/>", own.start.min(i32::MAX as u32));
    }
    match own.again {
        NumbersAgain::Never => {}
        NumbersAgain::Section => out.push_str("<w:numRestart w:val=\"eachSect\"/>"),
        NumbersAgain::Page => out.push_str("<w:numRestart w:val=\"eachPage\"/>"),
    }
    put!(out, "{more}</w:{name}>");
}

fn columns(out: &mut String, columns: &Columns) {
    let is_uneven = columns.uneven.len() > 1;
    let (count, _) = columns_of(columns);
    out.push_str("<w:cols");
    if count > 1 {
        put!(out, " w:num=\"{count}\"");
    }
    if columns.line {
        out.push_str(" w:sep=\"1\"");
    }
    put!(out, " w:space=\"{}\"", room(columns.gap));
    if !is_uneven {
        out.push_str("/>");
        return;
    }
    out.push_str(" w:equalWidth=\"0\">");
    for column in &columns.uneven[..count] {
        put!(out, "<w:col w:w=\"{}\" w:space=\"{}\"/>", room(column.width), room(column.gap));
    }
    out.push_str("</w:cols>");
}
