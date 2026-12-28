//! Sections with their pages, headers and footers ([MS-DOC] 2.6.4 and 2.3.3), and what is said of the whole document (2.7).

use docmeleon_core::{Error, How, Length, Place, What};
use docmeleon_text::{
    Block, Columns, NoteNumbers, NumberKind, NumbersAgain, Section, SectionStart, VerticalAlign,
};
use docmeleon_word::layout::Layout;
use docmeleon_word::write::columns_of;
use docmeleon_word::write::paras::{room, twips};

use super::said::Said;
use super::story::{End, Within};
use super::{Story, Writer};
use crate::layout::put_layout;
use crate::names::number_of_kind;

/// The largest paper that Word has: 22 inches.
const LARGEST: Length = Length::points(22 * 72);
/// The room between columns where nothing is said.
const USUAL_GAP: i64 = 720;
/// How long what is said of the whole document is in a file of Word 2000.
const SETTINGS: usize = 544;

impl<'a> Writer<'a> {
    /// What is said of a section. Its headers and footers go to their own part of the text.
    pub(super) fn section(&mut self, section: &'a Section) -> Result<Said, Error> {
        // Six for each: on even pages and on others, and then those of the first page.
        let Section { headers, footers, page, .. } = section;
        for blocks in
            [&headers.even, &headers.other, &footers.even, &footers.other, &headers.first, &footers.first]
        {
            self.band(blocks.as_deref())?;
        }
        let mut said = Said::default();
        said.byte(
            0x3009,
            match section.start {
                SectionStart::Continuous => 0,
                SectionStart::Column => 1,
                SectionStart::Page => 2,
                SectionStart::EvenPage => 3,
                SectionStart::OddPage => 4,
            },
        );
        if section.first_page_differs {
            said.byte(0x300a, 1);
        }
        if page.width > LARGEST || page.height > LARGEST {
            self.lose(What::Section, How::Approximated);
        }
        let [width, height] = [page.width, page.height].map(|side| twips(side).max(1));
        // Without this it is upright; for LibreOffice whatever stands here means that it is not.
        if width > height {
            said.byte(0x301d, 2);
        }
        for (code, n) in [
            (0xb01f, width),
            (0xb020, height),
            (0xb021, room(page.margins.left)),
            (0xb022, room(page.margins.right)),
            (0x9023, room(page.margins.top)),
            (0x9024, room(page.margins.bottom)),
            (0xb025, room(page.gutter)),
            (0xb017, room(page.header)),
            (0xb018, room(page.footer)),
        ] {
            said.twips(code, n);
        }
        columns(&mut said, &section.columns);
        if !columns_of(&section.columns).1 {
            self.lose(What::Section, How::Approximated);
        }
        if section.page_numbers != NumberKind::Decimal {
            let number = number_of_kind(section.page_numbers).unwrap_or_else(|| {
                self.lose(What::Section, How::Approximated);
                0
            });
            said.byte(0x300e, number as u8);
        }
        if let Some(n) = section.first_page {
            said.byte(0x3011, 1);
            // Word 97 has the first of these only.
            said.word(0x501c, n.min(0xffff) as u16);
            said.long(0x7044, n.min(i32::MAX as u32));
        }
        match section.align {
            VerticalAlign::Top => {}
            VerticalAlign::Middle => said.byte(0x301a, 1),
            VerticalAlign::Bottom => said.byte(0x301a, 3),
        }
        Ok(said)
    }

    /// Writes a header or a footer, or keeps the place of one that is as in the section before.
    fn band(&mut self, blocks: Option<&'a [Block]>) -> Result<(), Error> {
        self.bands.starts.push(self.bands.part.text.len() as u32);
        let Some(blocks) = blocks else { return Ok(()) };
        let around = std::mem::replace(&mut self.part, std::mem::take(&mut self.bands.part));
        let story = std::mem::replace(&mut self.story, Story { within: Within::Band, ..Story::default() });
        let blocks: Vec<_> = blocks.iter().collect();
        self.blocks(&blocks, End::Paragraph)?;
        self.end_story();
        // One more mark parts it from the next.
        self.put_guard()?;
        self.story = story;
        self.bands.part = std::mem::replace(&mut self.part, around);
        Ok(())
    }

    /// How notes of a kind are counted, in two pairs of bytes: when again and from which number, and by which kind of numbers.
    fn note_numbers(&mut self, own: NoteNumbers, has_pages: bool) -> (u16, u16) {
        let lose = |writer: &mut Self| writer.losses.add(What::Note, How::Approximated, Place::Document);
        let again = match own.again {
            NumbersAgain::Never => 0,
            NumbersAgain::Section => 1,
            NumbersAgain::Page if has_pages => 2,
            NumbersAgain::Page => {
                // They do not stand on the pages that they belong to.
                lose(self);
                0
            }
        };
        let kind = number_of_kind(own.kind);
        if kind.is_none() || own.start > 0x3fff {
            lose(self);
        }
        (again | (own.start.min(0x3fff) as u16) << 2, kind.unwrap_or(0))
    }

    /// What is said of the whole document.
    pub(super) fn settings(&mut self) -> Vec<u8> {
        let document = self.document;
        let mut out = vec![0; SETTINGS];
        let mut put = |at: usize, bytes: &[u8]| out[at..at + bytes.len()].copy_from_slice(bytes);
        let is_hyphenated =
            self.styles.standing.is_hyphenated || document.default_paras.hyphenation == Some(true);
        let (foot, foot_kind) = self.note_numbers(document.footnotes, true);
        let (end, end_kind) = self.note_numbers(document.endnotes, false);
        // Footnotes stand at the bottom of the page.
        put(0, &[u8::from(document.even_pages_differ) | 1 << 5]);
        put(2, &foot.to_le_bytes());
        let bits = u32::from(is_hyphenated) << 12 | u32::from(document.mirrored_margins) << 21 | 1 << 22;
        put(4, &bits.to_le_bytes());
        // Word itself takes half an inch.
        let tab = document.default_tab.map_or(720, room);
        put(10, &(tab.max(1) as u16).to_le_bytes());
        put(14, &360_u16.to_le_bytes());
        put(52, &end.to_le_bytes());
        // Endnotes stand at the end of the document.
        put(54, &[3]);
        put(492, &foot_kind.to_le_bytes());
        put(494, &end_kind.to_le_bytes());
        if !put_layout(Layout::kept(document).as_ref(), !document.shared_room, &mut out) {
            self.losses.add(What::Own, How::Approximated, Place::Document);
        }
        out
    }
}

fn columns(said: &mut Said, columns: &Columns) {
    let is_uneven = columns.uneven.len() > 1;
    let (count, _) = columns_of(columns);
    if count > 1 {
        said.word(0x500b, count as u16 - 1);
    }
    if columns.line {
        said.byte(0x3019, 1);
    }
    if room(columns.gap) != USUAL_GAP {
        said.twips(0x900c, room(columns.gap));
    }
    if !is_uneven {
        return;
    }
    said.byte(0x3005, 0);
    for (i, column) in columns.uneven.iter().take(count).enumerate() {
        for (code, n) in [(0xf203_u16, room(column.width)), (0xf204, room(column.gap))] {
            said.0.extend(code.to_le_bytes());
            said.0.push(i as u8);
            said.0.extend((n as u16).to_le_bytes());
        }
    }
}
