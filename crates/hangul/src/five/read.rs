//! Makes a document of version 5.

use std::collections::{HashMap, HashSet};

use docmeleon_core::{Error, How, Length, Limits, Losses, Rgb, What};
use docmeleon_packing::ole::{Ole, Stream};
use docmeleon_packing::zip::inflate;
use docmeleon_text::{
    Alignment, Block, Bookmark, Break, Columns, Document, Field, FieldKind, InlineKind, NoteKind,
    NumbersAgain, Page, Sides,
};

use super::boxes::Taken;
use super::list::{Before, Lists};
use super::looks::{Info, units};
use super::{Node, Records, name, tag, text};
use crate::bytes::{byte, int, long, short, word, words};
use crate::file::{File, HEAD, PACKED};
use crate::flow::Flow;
use crate::grid::nothing;
use crate::kit::{Head, Kit};
use crate::looks::{CLASSES, KOREAN, LookId, class};
use crate::numbers::{Shape, circled};
use crate::pages::{Edge, Hidden, Kept, On, PageNumbers};

/// How far tab stops are apart if nothing is said.
const TAB: Length = Length::points(40);
/// The marks of a stretch of the text: what is behind it, and that it was put in, taken out or made to look otherwise while
/// changes were tracked.
const BEHIND: u8 = 2;
const PUT_IN: u8 = 0x10;
const TAKEN_OUT: u8 = 0x11;
const LOOKS_OTHERWISE: u8 = 0x12;

/// Where a paragraph is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Where {
    Text,
    Inside,
    Note,
}

/// Reads the document in a file of version 5.
pub(crate) fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut kit = Kit::new(Page::default(), TAB, limits);
    let ole = Ole::open(file.data(), &mut kit.budget)?;
    let head = ole.stream(HEAD, &mut kit.budget)?.ok_or(Error::NotThisFormat)?;
    let is_packed = long(&head.data, 36) & PACKED != 0;
    kit.lose_unless(ole.is_whole(), What::Damage, How::Dropped);
    let names: HashSet<String> = ole.names().map(str::to_owned).collect();
    let shared = stream(&ole, "DocInfo", is_packed, &mut kit)?.unwrap_or_default();
    let records = Records::new(&shared, &mut kit.budget)?;
    kit.lose_unless(records.is_whole && !shared.is_empty(), What::Damage, How::Dropped);
    let info = Info::new(&records, &mut kit)?;
    if let Some(summary) = ole.stream("\u{5}HwpSummaryInformation", &mut kit.budget)? {
        summary_of(&summary.data, &mut kit.document);
    }
    let mut reading = Reading {
        kit,
        info,
        lists: Lists::default(),
        ole: &ole,
        is_packed,
        taken: HashMap::new(),
        outline: 0,
        depth: 0,
    };
    for number in 0.. {
        let name = format!("BodyText/Section{number}");
        if !names.contains(&name) {
            break;
        }
        let Some(data) = stream(&ole, &name, is_packed, &mut reading.kit)? else { break };
        let records = Records::new(&data, &mut reading.kit.budget)?;
        reading.kit.lose_unless(records.is_whole && !data.is_empty(), What::Damage, How::Dropped);
        let mut blocks = Vec::new();
        for node in records.outer() {
            match node.kind() {
                tag::PARAGRAPH => {
                    let starts_page = reading.paragraph(node, Where::Text, &mut blocks)?;
                    reading.kit.pages.add(&mut blocks, starts_page);
                }
                // Remarks stand behind the text.
                tag::MEMO => reading.kit.lose(What::Comment, How::Dropped),
                _ => {}
            }
        }
    }
    reading.kit.finish()
}

/// What is in a stream, unpacked.
fn stream(ole: &Ole<'_>, name: &str, is_packed: bool, kit: &mut Kit) -> Result<Option<Vec<u8>>, Error> {
    let Some(Stream { data, is_whole }) = ole.stream(name, &mut kit.budget)? else { return Ok(None) };
    let (data, is_unpacked) = match is_packed {
        true => inflate(&data, &mut kit.budget)?,
        false => (data.into_owned(), true),
    };
    kit.lose_unless(is_whole && is_unpacked, What::Damage, How::Dropped);
    Ok(Some(data))
}

/// The title and the like, that are kept as Windows has it: a list of numbers and places, and the texts.
fn summary_of(data: &[u8], document: &mut Document) {
    const TEXT: u32 = 31;
    let set = data.get(long(data, 44) as usize..).unwrap_or_default();
    for at in 0..long(set, 4).min(64) as usize {
        let (number, place) = (long(set, 8 + 8 * at), long(set, 12 + 8 * at) as usize);
        let Some(value) = set.get(place..).filter(|value| long(value, 0) == TEXT) else { continue };
        let count = long(value, 4).min(4096) as usize;
        let units = words(value.get(8..).unwrap_or_default()).take(count).take_while(|&unit| unit != 0);
        let text: String =
            char::decode_utf16(units).map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
        let text = Some(text).filter(|text| !text.trim().is_empty());
        let info = &mut document.info;
        match number {
            2 => info.title = text,
            3 => info.subject = text,
            4 => info.author = text,
            5 => info.keywords = text,
            6 => info.comment = text,
            _ => {}
        }
    }
}

/// What reading has at hand.
pub(super) struct Reading<'d> {
    pub(super) kit: Kit,
    pub(super) info: Info<'d>,
    lists: Lists,
    pub(super) ole: &'d Ole<'d>,
    pub(super) is_packed: bool,
    /// The pictures that the document has already.
    pub(super) taken: HashMap<u16, Option<Taken>>,
    /// The way of numbering that the headings have here.
    outline: u16,
    pub(super) depth: usize,
}

/// A field whose end is still to come.
enum Opened {
    Link,
    Bookmark(String),
    Other,
}

/// Which looks hold at a place in a paragraph, and what marks say of it.
struct Runs<'a> {
    /// Pairs of a place and the number of a look.
    chars: &'a [u8],
    next: usize,
    number: u32,
    /// Stretches: the start, the end, the kind and more.
    marks: Vec<[u32; 3]>,
    /// Up to this place nothing changes in the marks.
    until: u32,
    is_taken_out: bool,
    behind: Option<Rgb>,
    looks: [LookId; CLASSES],
    is_new: bool,
    /// How the paragraph is aligned, for what stands in it as a letter.
    alignment: Alignment,
    /// The kind of the last letter: a space goes with it.
    class: usize,
}

impl<'a> Runs<'a> {
    fn new(paragraph: Node<'_, 'a>, kit: &mut Kit) -> Result<Runs<'a>, Error> {
        let chars = paragraph.first(tag::RUNS).map(Node::data).unwrap_or_default();
        let marks = paragraph.first(tag::MARKS).map(Node::data).unwrap_or_default();
        kit.budget.memory(marks.len())?;
        let marks: Vec<[u32; 3]> = marks
            .as_chunks::<12>()
            .0
            .iter()
            .map(|mark| [long(mark, 0), long(mark, 4), long(mark, 8)])
            .collect();
        for mark in &marks {
            match (mark[2] >> 24) as u8 {
                BEHIND => {}
                PUT_IN | TAKEN_OUT | LOOKS_OTHERWISE => kit.lose(What::Revision, How::Dropped),
                _ => kit.lose(What::Unknown, How::Dropped),
            }
        }
        Ok(Runs {
            chars,
            next: 0,
            number: 0,
            marks,
            until: 0,
            is_taken_out: false,
            behind: None,
            looks: [0; CLASSES],
            is_new: true,
            alignment: Alignment::Justify,
            class: KOREAN,
        })
    }

    /// Goes on to a place.
    fn go_to(&mut self, at: u32, info: &mut Info<'_>, kit: &mut Kit) -> Result<(), Error> {
        while let Some(run) =
            self.chars.get(8 * self.next..8 * self.next + 8).filter(|run| long(run, 0) <= at)
        {
            self.is_new |= self.number != long(run, 4);
            self.number = long(run, 4);
            self.next += 1;
        }
        if at >= self.until {
            kit.budget.work(self.marks.len())?;
            self.until = u32::MAX;
            let behind = self.behind.take();
            self.is_taken_out = false;
            for &[start, end, what] in &self.marks {
                for edge in [start, end] {
                    if edge > at {
                        self.until = self.until.min(edge);
                    }
                }
                if (start..end).contains(&at) {
                    let [red, green, blue, kind] = what.to_le_bytes();
                    match kind {
                        BEHIND => self.behind = Some(Rgb::from_bytes([red, green, blue])),
                        TAKEN_OUT => self.is_taken_out = true,
                        _ => {}
                    }
                }
            }
            self.is_new |= behind != self.behind;
        }
        if std::mem::take(&mut self.is_new) {
            self.looks = info.looks(self.number, self.behind, kit)?;
        }
        Ok(())
    }

    fn look(&mut self, letter: char) -> LookId {
        self.class = class(letter).unwrap_or(self.class);
        self.looks[self.class]
    }

    fn any(&self) -> LookId {
        self.looks[self.class]
    }
}

/// Whether a code stands for something that has a record of its own. All codes that are more than a letter take the room of eight.
fn has_record(code: u16) -> bool {
    matches!(code, 1..=3 | 11 | 12 | 14..=18 | 21..=23)
}

impl<'d> Reading<'d> {
    /// Makes blocks of the paragraphs among these.
    pub(super) fn list<'r, 'a: 'r>(
        &mut self,
        nodes: impl IntoIterator<Item = Node<'r, 'a>>,
        place: Where,
    ) -> Result<Vec<Block>, Error> {
        self.depth += 1;
        self.kit.budget.depth(self.depth)?;
        let mut blocks = Vec::new();
        for node in nodes {
            if node.kind() == tag::PARAGRAPH {
                self.paragraph(node, place, &mut blocks)?;
            }
        }
        self.depth -= 1;
        Ok(if blocks.is_empty() { nothing() } else { blocks })
    }

    /// Makes blocks of a paragraph. Returns whether it starts a page.
    fn paragraph(&mut self, node: Node<'_, '_>, place: Where, out: &mut Vec<Block>) -> Result<bool, Error> {
        let head = node.data();
        let (paras, style, breaks) = (word(head, 8), byte(head, 10), byte(head, 11));
        let (flags, list) = self.info.flags(paras);
        if place == Where::Text {
            self.kit.pages.starts_page = breaks & 4 != 0 || flags & 1 << 19 != 0;
        }
        let mut runs = Runs::new(node, &mut self.kit)?;
        runs.alignment = self.info.paras(paras, Length::ZERO).alignment.unwrap_or_default();
        runs.go_to(0, &mut self.info, &mut self.kit)?;
        let mut flow = Flow::default();
        if place == Where::Text && breaks & 8 != 0 {
            flow.add(InlineKind::Break(Break::Column), runs.any(), &mut self.kit.budget)?;
        }
        let size = self.contents(node, &mut runs, place, &mut flow)?;
        let pieces = flow.finish(&mut self.kit.budget)?;
        let level = (flags >> 25 & 7) as usize;
        let before = match flags >> 23 & 3 {
            1 => Some(Before::Number(self.outline)),
            2 => Some(Before::Number(list)),
            3 => Some(Before::Bullet(list)),
            _ => None,
        };
        let label = match before {
            Some(before) => self.lists.label(before, level, &self.info, &mut self.kit)?,
            None => None,
        };
        self.kit.budget.memory(self.info.cost(paras))?;
        let mut props = self.info.paras(paras, size);
        let starts_page = place == Where::Text && self.kit.pages.takes_page_break();
        props.page_break_before = starts_page.then_some(true);
        self.kit.paragraph(Head { style: style.into(), props, mark: runs.any(), label }, pieces, out)?;
        Ok(starts_page)
    }

    /// Goes through what is in a paragraph. Returns the size of most of its letters.
    fn contents(
        &mut self,
        node: Node<'_, '_>,
        runs: &mut Runs<'_>,
        place: Where,
        flow: &mut Flow,
    ) -> Result<Length, Error> {
        let codes = node.first(tag::TEXT).map(Node::data).unwrap_or_default();
        self.kit.budget.work(codes.len())?;
        self.kit.budget.memory(2 * codes.len())?;
        let mut controls = node.inner().filter(|node| node.kind() == tag::CONTROL);
        let mut fields: Vec<Opened> = Vec::new();
        let mut sizes: HashMap<u32, usize> = HashMap::new();
        let mut at = 0;
        while 2 * at + 1 < codes.len() {
            let code = word(codes, 2 * at);
            let place_of = at as u32;
            runs.go_to(place_of, &mut self.info, &mut self.kit)?;
            let is_there = !runs.is_taken_out;
            at += 1;
            let letter = match code {
                // The end, that has the look of what is typed there.
                13 => continue,
                0 => continue,
                10 => {
                    if is_there {
                        flow.add(InlineKind::LineBreak, runs.any(), &mut self.kit.budget)?;
                    }
                    continue;
                }
                24 => '-',
                25..=29 => {
                    self.kit.lose(What::Character, How::Dropped);
                    continue;
                }
                30 => '\u{a0}',
                31 => {
                    self.kit.lose(What::Character, How::Approximated);
                    ' '
                }
                1..=23 => {
                    at += 7;
                    let control = if has_record(code) { controls.next() } else { None };
                    self.kit.budget.work(16)?;
                    if !is_there {
                        continue;
                    }
                    match (code, control) {
                        (_, Some(control)) => {
                            self.control(control, runs, place, flow, &mut fields)?;
                        }
                        (4, _) => self.end_field(&mut fields, runs.any(), flow)?,
                        (9, _) => flow.add(InlineKind::Tab, runs.any(), &mut self.kit.budget)?,
                        // A mark for a table of contents.
                        (8, _) => self.kit.lose(What::Field, How::Dropped),
                        _ if has_record(code) => self.kit.lose(What::Damage, How::Dropped),
                        _ => self.kit.lose(What::Unknown, How::Dropped),
                    }
                    continue;
                }
                0xd800..=0xdbff => {
                    let pair = [code, word(codes, 2 * at)];
                    match char::decode_utf16(pair).next() {
                        Some(Ok(letter)) => {
                            at += 1;
                            letter
                        }
                        _ => char::REPLACEMENT_CHARACTER,
                    }
                }
                code => char::from_u32(code.into()).unwrap_or(char::REPLACEMENT_CHARACTER),
            };
            if is_there {
                *sizes.entry(runs.number).or_default() += 1;
                self.letter(letter, runs, flow)?;
            }
        }
        // Without their place in the text: the file is damaged, but what is in them is there.
        for control in controls {
            self.kit.lose(What::Damage, How::Dropped);
            self.control(control, runs, place, flow, &mut fields)?;
        }
        while !fields.is_empty() {
            self.end_field(&mut fields, runs.any(), flow)?;
        }
        let most = sizes.into_iter().max_by_key(|&(number, count)| (count, number));
        Ok(self.info.size(most.map_or(runs.number, |(number, _)| number)))
    }

    fn letter(&mut self, letter: char, runs: &mut Runs<'_>, flow: &mut Flow) -> Result<(), Error> {
        let letter = match u32::from(letter) {
            // Numbers in a circle on a dark ground.
            code @ 0xf02b1..=0xf02c4 => {
                self.kit.lose(What::Character, How::Approximated);
                circled(code - 0xf02b0).unwrap_or(letter)
            }
            // Only the program and its fonts know what these are.
            0xe000..=0xefff | 0xf100..=0xf8ff | 0xf0000.. => {
                self.kit.lose(What::Character, How::Approximated);
                letter
            }
            0xfffd => {
                self.kit.lose(What::Character, How::Replaced);
                letter
            }
            _ => letter,
        };
        let look = runs.look(letter);
        flow.letter(letter, look, &mut self.kit.budget)
    }

    fn end_field(&mut self, fields: &mut Vec<Opened>, look: LookId, flow: &mut Flow) -> Result<(), Error> {
        match fields.pop() {
            Some(Opened::Bookmark(name)) => {
                let end = Bookmark::End(name.into());
                flow.add(InlineKind::Bookmark(end), look, &mut self.kit.budget)
            }
            Some(Opened::Link) => flow.close_link(&mut self.kit.budget),
            Some(Opened::Other) | None => Ok(()),
        }
    }

    /// Everything that is more than a letter.
    fn control(
        &mut self,
        control: Node<'_, '_>,
        runs: &mut Runs<'_>,
        place: Where,
        flow: &mut Flow,
        fields: &mut Vec<Opened>,
    ) -> Result<(), Error> {
        let data = control.data();
        let look = runs.any();
        match &control.name() {
            b"secd" => self.section(control)?,
            b"cold" => self.columns(data)?,
            b"head" | b"foot" => {
                let before = self.kit.budget.memory_left();
                let blocks = self.list(control.inner(), Where::Inside)?;
                let kept = Kept { blocks, cost: before - self.kit.budget.memory_left() };
                let on = match long(data, 4) & 3 {
                    1 => On::Even,
                    2 => On::Odd,
                    _ => On::Both,
                };
                let is_header = control.name() == *b"head";
                let is_right = self.kit.pages.band(is_header, on, kept, &mut self.kit.budget)?;
                self.kit.lose_unless(is_right, What::Header, How::Approximated);
            }
            b"fn  " | b"en  " => {
                let kind = if control.name() == *b"en  " { NoteKind::Endnote } else { NoteKind::Footnote };
                let blocks = self.list(control.inner(), Where::Note)?;
                // Signs around the number are only in the note itself.
                self.kit.lose_unless(long(data, 8) == 0, What::Note, How::Approximated);
                let note = self.kit.note(kind, long(data, 4), blocks)?;
                flow.piece(note, &mut self.kit.budget)?;
            }
            b"atno" => self.number(data, look, place, flow)?,
            b"nwno" => {
                // Notes, figures and tables have their number with them.
                if long(data, 4) & 15 == 0 {
                    let is_right = self.kit.pages.number(word(data, 8).into(), &mut self.kit.budget)?;
                    self.kit.lose_unless(is_right, What::Section, How::Approximated);
                }
            }
            b"pghd" => self.hide(long(data, 4))?,
            b"pgct" => {
                let is_odd = long(data, 4) & 3;
                if is_odd != 0 {
                    let is_right = self.kit.pages.start_on(is_odd == 2, &mut self.kit.budget)?;
                    self.kit.lose_unless(is_right, What::Section, How::Approximated);
                }
            }
            b"pgnp" => self.page_numbers(data)?,
            b"bokm" => {
                if let Some(name) = name(control) {
                    let name: std::sync::Arc<str> = name.into();
                    let start = Bookmark::Start(name.clone());
                    flow.add(InlineKind::Bookmark(start), look, &mut self.kit.budget)?;
                    flow.add(InlineKind::Bookmark(Bookmark::End(name)), look, &mut self.kit.budget)?;
                }
            }
            b"tcps" => self.over_each_other(&text(data, 4).0, runs, flow)?,
            b"tdut" => {
                // Small letters above others.
                let (main, end) = text(data, 4);
                let (above, _) = text(data, end);
                self.kit.lose(What::Character, How::Approximated);
                flow.text(&format!("{main}({above})"), look, &mut self.kit.budget)?;
            }
            b"tcmt" => self.kit.lose(What::Comment, How::Dropped),
            b"idxm" => self.kit.lose(What::Field, How::Dropped),
            b"tbl " => self.table(control, runs.alignment, flow)?,
            b"gso " => self.object(control, look, flow)?,
            b"eqed" => self.equation(control, look, flow)?,
            [b'%', ..] => self.field(control, look, flow, fields)?,
            b"form" => self.kit.lose(What::Object, How::Dropped),
            _ => self.kit.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    /// The start of a field. What it shows comes after it, up to a code of its own.
    fn field(
        &mut self,
        control: Node<'_, '_>,
        look: LookId,
        flow: &mut Flow,
        fields: &mut Vec<Opened>,
    ) -> Result<(), Error> {
        self.kit.budget.memory(48)?;
        let mut opened = Opened::Other;
        match &control.name() {
            b"%hlk" => {
                let address = address(&text(control.data(), 9).0);
                self.kit.lose_unless(!address.is_empty(), What::Field, How::Approximated);
                if !address.is_empty() {
                    flow.open_link(address, &mut self.kit.budget)?;
                    opened = Opened::Link;
                }
            }
            b"%bmk" => {
                if let Some(name) = name(control) {
                    let start = Bookmark::Start(name.as_str().into());
                    flow.add(InlineKind::Bookmark(start), look, &mut self.kit.budget)?;
                    opened = Opened::Bookmark(name);
                }
            }
            b"%%me" => self.kit.lose(What::Comment, How::Dropped),
            [b'%', b'%', b'*', _] | b"%sig" | b"%spl" | b"%%mr" => {
                self.kit.lose(What::Revision, How::Dropped);
            }
            _ => self.kit.lose(What::Field, How::Approximated),
        }
        fields.push(opened);
        Ok(())
    }

    /// Pages, notes and more, from here on.
    fn section(&mut self, control: Node<'_, '_>) -> Result<(), Error> {
        let data = control.data();
        if let Some(page) = control.first(tag::PAGE) {
            self.kit.pages.new_page(page_of(page.data()), &mut self.kit.budget)?;
            // What columns it has is said behind this.
            self.kit.pages.columns(Columns::default(), &mut self.kit.budget)?;
            self.kit.document.mirrored_margins |= long(page.data(), 36) >> 1 & 3 == 1;
        }
        self.outline = word(data, 18);
        if let Some(tab) = Some(int(data, 14)).filter(|&tab| tab > 0) {
            // It is counted as the lengths of paragraphs are.
            self.kit.document.default_tab = Some(units(tab).scaled(1, 2));
        }
        if word(data, 20) != 0 {
            self.kit.pages.number(word(data, 20).into(), &mut self.kit.budget)?;
        }
        let flags = long(data, 4);
        let hidden = Hidden { header: flags & 1 != 0, footer: flags & 2 != 0, numbers: flags & 32 != 0 };
        self.kit.pages.hide(hidden, &mut self.kit.budget)?;
        // Text from above to below.
        self.kit.lose_unless(flags >> 16 & 7 == 0, What::Section, How::Dropped);
        for (at, shape) in control.inner().filter(|node| node.kind() == tag::NOTES).take(2).enumerate() {
            let shape = shape.data();
            let kind = Shape(byte(shape, 0)).kind();
            let endnotes = &mut self.kit.document.endnotes;
            let numbers = if at == 0 { &mut self.kit.document.footnotes } else { endnotes };
            numbers.kind = kind.unwrap_or_default();
            numbers.again = match long(shape, 0) >> 10 & 3 {
                1 => NumbersAgain::Section,
                2 => NumbersAgain::Page,
                _ => NumbersAgain::Never,
            };
            self.kit.lose_unless(kind.is_some(), What::Note, How::Approximated);
        }
        // Lines around the page, or something behind it.
        let borders = control.inner().filter(|node| node.kind() == tag::PAGE_BORDER);
        let shows = |node: Node<'_, '_>| {
            let fill = self.info.fill(word(node.data(), 12));
            fill.is_some_and(|fill| {
                fill.has_more || fill.sides != Sides::default() || fill.color != docmeleon_core::Color::Auto
            })
        };
        let has_borders = borders.map(shows).fold(false, |any, one| any | one);
        self.kit.lose_unless(!has_borders, What::Section, How::Dropped);
        // Text and pictures that stand behind those of every page.
        if control.first(tag::LIST).is_some() {
            self.kit.lose(What::Header, How::Dropped);
        }
        Ok(())
    }

    fn columns(&mut self, data: &[u8]) -> Result<(), Error> {
        let flags = word(data, 4);
        let count = (flags >> 2 & 0xff).max(1);
        let is_even = flags & 1 << 12 != 0;
        // Where not all are as wide, the widths stand before the line between them.
        let line = if is_even { 10 } else { 10 + 2 * usize::from(count) };
        let columns = match count {
            1 => Columns::default(),
            _ => {
                Columns { count, gap: units(short(data, 6)), line: byte(data, line) != 0, uneven: Vec::new() }
            }
        };
        self.kit.lose_unless(is_even || count == 1, What::Section, How::Approximated);
        self.kit.pages.columns(columns, &mut self.kit.budget)
    }

    fn hide(&mut self, what: u32) -> Result<(), Error> {
        let hidden = Hidden { header: what & 1 != 0, footer: what & 2 != 0, numbers: what & 32 != 0 };
        let can = self.kit.pages.hide(hidden, &mut self.kit.budget)?;
        self.kit.lose_unless(can, What::Header, How::Approximated);
        Ok(())
    }

    /// The numbers that all pages show.
    fn page_numbers(&mut self, data: &[u8]) -> Result<(), Error> {
        let flags = long(data, 4);
        let shape = Shape(flags as u8);
        let at = flags >> 8 & 15;
        let edge = match at {
            1 | 4 => Edge::Left,
            2 | 5 => Edge::Middle,
            3 | 6 => Edge::Right,
            7 | 8 => Edge::Outside,
            _ => Edge::Inside,
        };
        let sign = |at: usize| sign(data, at).map_or_else(String::new, String::from);
        let dash = sign(14);
        let around = match dash.is_empty() {
            true => [sign(10), sign(12)],
            false => [format!("{dash} {}", sign(10)), format!("{} {dash}", sign(12))],
        };
        let numbers = PageNumbers { is_on_top: matches!(at, 1..=3 | 7 | 9), edge, shape, around };
        let is_shown = (1..=10).contains(&at);
        self.kit.lose_unless(!is_shown || shape.kind().is_some(), What::Header, How::Approximated);
        let is_right = self.kit.pages.numbers(is_shown.then_some(numbers), &mut self.kit.budget)?;
        self.kit.lose_unless(is_right, What::Header, How::Approximated);
        Ok(())
    }

    /// A number that the program works out.
    fn number(&mut self, data: &[u8], look: LookId, place: Where, flow: &mut Flow) -> Result<(), Error> {
        let flags = long(data, 4);
        let kind = match (flags & 15, place) {
            (0, _) => Some(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() })),
            (1 | 2, Where::Note) => Some(InlineKind::NoteNumber),
            _ => None,
        };
        let budget = &mut self.kit.budget;
        if let Some(before) = sign(data, 12) {
            flow.letter(before, look, budget)?;
        }
        match kind {
            Some(kind) => flow.add(kind, look, budget)?,
            None => {
                let shape = Shape((flags >> 4) as u8);
                flow.text(&shape.show(word(data, 8).into()), look, budget)?;
                self.kit.lose(What::Field, How::Approximated);
            }
        }
        if let Some(behind) = sign(data, 14) {
            flow.letter(behind, look, &mut self.kit.budget)?;
        }
        Ok(())
    }

    /// Letters at the same place. Older files make the numbers in a circle from 10 on so, of two halves.
    fn over_each_other(&mut self, text: &str, runs: &mut Runs<'_>, flow: &mut Flow) -> Result<(), Error> {
        let mut letters = text.chars().map(u32::from);
        if let (Some(tens @ 0xa289..=0xa291), Some(ones @ 0xa292..=0xa29b), None) =
            (letters.next(), letters.next(), letters.next())
            && let Some(sign) = circled(10 * (tens - 0xa288) + ones - 0xa292)
        {
            let look = runs.look(sign);
            return flow.letter(sign, look, &mut self.kit.budget);
        }
        self.kit.lose(What::Character, How::Approximated);
        text.chars().try_for_each(|letter| self.letter(letter, runs, flow))
    }
}

/// A sign that may be there.
fn sign(data: &[u8], at: usize) -> Option<char> {
    char::from_u32(word(data, at).into()).filter(|sign| !sign.is_control())
}

/// The paper and its margins. A header stands between the margin and the text.
fn page_of(data: &[u8]) -> Page {
    let at = |n: usize| units(int(data, 4 * n));
    let (width, height) = if long(data, 36) & 1 == 0 { (at(0), at(1)) } else { (at(1), at(0)) };
    if width <= Length::ZERO || height <= Length::ZERO {
        return Page::default();
    }
    Page {
        width,
        height,
        margins: Sides { left: at(2), right: at(3), top: at(4) + at(6), bottom: at(5) + at(7) },
        header: at(4),
        footer: at(5),
        gutter: at(8),
    }
}

/// Where a link goes: up to the first `;` that has no `\` before it. The rest says how it is opened.
fn address(command: &str) -> String {
    let mut out = String::new();
    let mut letters = command.chars();
    while let Some(letter) = letters.next() {
        match letter {
            ';' => break,
            '\\' => out.extend(letters.next()),
            _ => out.push(letter),
        }
    }
    if out.starts_with("www.") { format!("http://{out}") } else { out }
}
