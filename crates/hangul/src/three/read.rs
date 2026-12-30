//! Makes a document of version 3.

use std::collections::HashMap;

use docmeleon_core::{Error, How, Length, Limits, Losses, What};
use docmeleon_text::{
    Block, Bookmark, Break, Document, Field, FieldKind, Inline, InlineKind, Label, NoteKind, Page, PictureId,
    Sides, StyleKind,
};

use super::looks::{Letters, TAB, columns, paras, units};
use super::{Control, END, Para, Part, Parts, body};
use crate::bytes::{byte, long, word, words};
use crate::file::File;
use crate::flow::{Flow, Piece};
use crate::grid::nothing;
use crate::kit::{Head, Kit};
use crate::looks::{CLASSES, KOREAN, LookId, class};
use crate::numbers::{Shape, circled};
use crate::pages::{Edge, Hidden, Kept, On, PageNumbers};
use crate::signs::{self, Sign, line, part_of_circled};

/// Where a paragraph is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Where {
    /// In the text itself.
    Text,
    /// In a table, a box, a header or a footer.
    Inside,
    Note(NoteKind),
}

/// Reads the document in a file of version 2.1 or 3.
pub(crate) fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut kit = Kit::new(Page::default(), units(TAB), limits);
    let parts = Parts::new(file.data(), &mut kit.budget)?;
    let is_early = file.version().0[0] == 2;
    let body = body(&parts.body, is_early, &mut kit.budget)?;
    kit.lose_unless(parts.is_whole && body.is_whole, What::Damage, How::Dropped);
    kit.pages = crate::pages::Pages::new(page(parts.paper));
    let first = word(parts.paper, 98);
    if first > 1 {
        kit.pages.number(first.into(), &mut kit.budget)?;
    }
    info(parts.info, &mut kit.document);
    let letters = Letters::new(&body.fonts, &mut kit)?;
    let mut pictures = HashMap::new();
    for (at, (name, _)) in body.pictures.iter().enumerate() {
        pictures.entry(signs::text(name.get(..16).unwrap_or_default()).to_lowercase()).or_insert(at);
    }
    let mut reading = Reading {
        kit,
        letters,
        is_early,
        files: body.pictures,
        pictures,
        taken: HashMap::new(),
        links: body.links,
        next_link: 0,
        depth: 0,
    };
    for style in &body.styles {
        let looks = reading.letters.looks(style.chars, &mut reading.kit)?;
        let paras = paras(style.paras, units(word(style.chars, 0)));
        reading.kit.style(signs::text(style.name), StyleKind::Paragraph, None, looks[KOREAN], paras)?;
    }
    let mut blocks = Vec::new();
    for para in &body.paragraphs {
        let starts_page = reading.paragraph(para, Where::Text, &mut blocks)?;
        reading.kit.pages.add(&mut blocks, starts_page);
    }
    reading.kit.finish()
}

/// The paper and its margins. A header stands between the margin and the text.
fn page(paper: &[u8]) -> Page {
    let at = |place: usize| units(word(paper, place));
    let (length, width) = (at(6), at(8));
    if length == Length::ZERO || width == Length::ZERO {
        return Page::default();
    }
    let (width, height) = if byte(paper, 5) == 0 { (width, length) } else { (length, width) };
    Page {
        width,
        height,
        margins: Sides { top: at(10) + at(18), right: at(16), bottom: at(12) + at(20), left: at(14) },
        gutter: at(22),
        header: at(10),
        footer: at(12),
    }
}

/// The title and the like: nine texts of 56 letters, the last ones two of keywords and three of remarks.
fn info(data: &[u8], document: &mut Document) {
    let text = |at: usize| data.get(112 * at..).map_or_else(String::new, |rest| line(words(rest).take(56)));
    let joined = |at: std::ops::Range<usize>| {
        let lines: Vec<String> = at.map(text).filter(|line| !line.trim().is_empty()).collect();
        Some(lines.join("\n")).filter(|text| !text.is_empty())
    };
    document.info.title = joined(0..1);
    document.info.subject = joined(1..2);
    document.info.author = joined(2..3);
    document.info.keywords = joined(4..6);
    document.info.comment = joined(6..9);
}

/// What reading has at hand.
pub(super) struct Reading<'a> {
    pub(super) kit: Kit,
    letters: Letters<'a>,
    pub(super) is_early: bool,
    /// The pictures in the file, and where the one with a name is.
    pub(super) files: Vec<(&'a [u8], &'a [u8])>,
    pub(super) pictures: HashMap<String, usize>,
    /// Those that the document has already.
    pub(super) taken: HashMap<usize, Option<PictureId>>,
    pub(super) links: Vec<&'a [u8]>,
    pub(super) next_link: usize,
    pub(super) depth: usize,
}

/// What a paragraph has in it.
pub(super) struct Contents {
    pub(super) pieces: Vec<Piece>,
    pub(super) label: Option<Label>,
    /// How its end looks.
    mark: LookId,
    /// The size of most of its letters.
    size: Length,
}

/// Which looks hold at a place in a paragraph.
struct Runs<'p, 'a> {
    chars: &'p [(u16, &'a [u8])],
    next: usize,
    looks: [LookId; CLASSES],
    size: Length,
    /// The kind of the last letter: a space goes with it.
    class: usize,
}

impl<'a> Runs<'_, 'a> {
    /// Goes on to a letter.
    fn go_to(&mut self, at: u16, reading: &mut Reading<'a>) -> Result<(), Error> {
        while let Some(&(_, chars)) = self.chars.get(self.next).filter(|run| run.0 <= at) {
            self.looks = reading.letters.looks(chars, &mut reading.kit)?;
            self.size = units(word(chars, 0));
            self.next += 1;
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

impl<'a> Reading<'a> {
    /// The paragraphs of a cell, a note and the like.
    pub(super) fn list(&mut self, list: &[Para<'a>], place: Where) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        for para in list {
            self.paragraph(para, place, &mut blocks)?;
        }
        Ok(if blocks.is_empty() { nothing() } else { blocks })
    }

    /// Makes blocks of a paragraph. Returns whether it starts a page.
    fn paragraph(&mut self, para: &Para<'a>, place: Where, out: &mut Vec<Block>) -> Result<bool, Error> {
        let mut breaks_column = false;
        if place == Where::Text {
            let columns = columns(para.paras);
            breaks_column = para.flags & 1 != 0 && columns.count > 1;
            // In one column its end is that of the page.
            self.kit.pages.starts_page = para.flags & 6 != 0 || para.flags & 1 != 0 && columns.count == 1;
            self.kit.pages.columns(columns, &mut self.kit.budget)?;
        }
        let mut contents = self.contents(para, place)?;
        if breaks_column {
            let is_new = Piece::Inline(InlineKind::Break(Break::Column), contents.mark);
            contents.pieces.insert(0, is_new);
        }
        let mut props = paras(para.paras, contents.size);
        if para.flags & 1 << 6 != 0 {
            props.widow_control = Some(true);
        }
        if para.flags & 1 << 3 | para.flags & 1 << 4 != 0 {
            props.keep_with_next = Some(true);
        }
        let starts_page = place == Where::Text && self.kit.pages.takes_page_break();
        props.page_break_before = starts_page.then_some(true);
        let Contents { pieces, label, mark, .. } = contents;
        self.kit.paragraph(Head { style: para.style.into(), props, mark, label }, pieces, out)?;
        Ok(starts_page)
    }

    /// What is in a paragraph.
    pub(super) fn contents(&mut self, para: &Para<'a>, place: Where) -> Result<Contents, Error> {
        let mut runs =
            Runs { chars: &para.chars, next: 0, looks: [0; CLASSES], size: Length::ZERO, class: KOREAN };
        runs.go_to(0, self)?;
        let mut sizes: HashMap<Length, usize> = HashMap::new();
        let mut flow = Flow::default();
        let mut label = None;
        let mut mark = None;
        for part in &para.parts {
            match part {
                Part::Text(first, codes) => {
                    self.kit.budget.work(codes.len())?;
                    self.kit.budget.memory(2 * codes.len())?;
                    for (at, code) in (*first..=u16::MAX).zip(words(codes)) {
                        runs.go_to(at, self)?;
                        if code == END {
                            mark = Some(runs.any());
                            continue;
                        }
                        *sizes.entry(runs.size).or_default() += 1;
                        self.letter(code, &mut runs, &mut flow)?;
                    }
                }
                Part::Control(control) => {
                    runs.go_to(control.at, self)?;
                    self.kit.budget.work(16)?;
                    if control.code == 28 {
                        self.outline(control, runs.any(), &mut flow, &mut label)?;
                    } else {
                        self.control(control, para, &mut runs, place, &mut flow)?;
                    }
                }
            }
        }
        let size = sizes.into_iter().max_by_key(|&(size, count)| (count, size)).map(|(size, _)| size);
        Ok(Contents {
            pieces: flow.finish(&mut self.kit.budget)?,
            label,
            mark: mark.unwrap_or(runs.any()),
            size: size.unwrap_or(runs.size),
        })
    }

    fn letter(&mut self, code: u16, runs: &mut Runs<'_, 'a>, flow: &mut Flow) -> Result<(), Error> {
        let (letter, how) = match signs::sign(code) {
            Sign::Is(letter) => (letter, None),
            Sign::Near(letter) => (letter, Some(How::Approximated)),
            Sign::Key(key) => {
                self.kit.lose(What::Character, How::Approximated);
                let look = runs.look('A');
                return flow.text(key, look, &mut self.kit.budget);
            }
            Sign::Old(text) => {
                let look = runs.looks[KOREAN];
                return flow.text(text, look, &mut self.kit.budget);
            }
            // Codes below 32 of which nothing says that they are more than a letter.
            Sign::Unknown if code < 32 => {
                self.kit.lose(What::Character, How::Dropped);
                return Ok(());
            }
            Sign::Unknown => (char::REPLACEMENT_CHARACTER, Some(How::Replaced)),
        };
        if let Some(how) = how {
            self.kit.lose(What::Character, how);
        }
        let look = runs.look(letter);
        flow.letter(letter, look, &mut self.kit.budget)
    }

    /// Everything that is more than a letter.
    fn control(
        &mut self,
        control: &Control<'a>,
        para: &Para<'a>,
        runs: &mut Runs<'_, 'a>,
        place: Where,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let data = control.data;
        let look = runs.any();
        match control.code {
            // A field has a code before what it shows, and one behind it.
            5 if word(data, 6) == 1 => self.kit.lose(What::Field, How::Approximated),
            5 => {}
            6 => self.bookmark(data, look, flow)?,
            7 => {
                let date = Field { kind: FieldKind::Date, result: Vec::new() };
                flow.add(InlineKind::Field(date), look, &mut self.kit.budget)?;
            }
            8 => {
                self.kit.lose(What::Field, How::Approximated);
                flow.text(&date(data), look, &mut self.kit.budget)?;
            }
            9 => flow.add(InlineKind::Tab, look, &mut self.kit.budget)?,
            10 => self.table(control, para, place, flow)?,
            11 => self.picture(control, look, flow)?,
            14 => self.kit.lose(What::Object, How::Dropped),
            15 => self.kit.lose(What::Comment, How::Dropped),
            16 => self.band(control)?,
            17 => {
                let kind = if word(data, 10) == 1 { NoteKind::Endnote } else { NoteKind::Footnote };
                let list = control.lists.first().map(Vec::as_slice).unwrap_or_default();
                let blocks = self.nested(list, Where::Note(kind))?;
                let Piece::Inline(note, _) = self.kit.note(kind, word(data, 8).into(), blocks)? else {
                    return Ok(());
                };
                flow.add(note, look, &mut self.kit.budget)?;
            }
            18 => self.number(data, look, place, flow)?,
            19 => {
                // Notes have their number with them, and so have figures and tables.
                if word(data, 0) == 0 {
                    let is_right = self.kit.pages.number(word(data, 2).into(), &mut self.kit.budget)?;
                    self.kit.lose_unless(is_right, What::Section, How::Approximated);
                }
            }
            20 => self.page_numbers(data)?,
            21 if word(data, 0) == 0 => {
                let is_right = self.kit.pages.start_on(true, &mut self.kit.budget)?;
                self.kit.lose_unless(is_right, What::Section, How::Approximated);
            }
            21 => {
                let what = word(data, 2);
                let hidden = Hidden { header: what & 1 != 0, footer: what & 2 != 0, numbers: what & 4 != 0 };
                let can = self.kit.pages.hide(hidden, &mut self.kit.budget)?;
                self.kit.lose_unless(can, What::Header, How::Approximated);
            }
            22 => {
                let name = signs::text(data);
                let shown = Inline::text(format!("«{name}»"));
                let kind = FieldKind::Word(format!("MERGEFIELD \"{}\"", name.replace(['"', '\\'], "")));
                flow.add(InlineKind::Field(Field { kind, result: vec![shown] }), look, &mut self.kit.budget)?;
            }
            23 => self.over_each_other(data, runs, flow)?,
            // It shows only at the end of a line, if its width says so.
            24 => flow.letter(if word(data, 0) == 0 { '\u{ad}' } else { '-' }, look, &mut self.kit.budget)?,
            // Marks for a table of contents and for an index.
            25 | 26 => self.kit.lose(What::Field, How::Dropped),
            29 => {
                // A place that is referred to shows nothing.
                if byte(data, 0) == 0 {
                    self.kit.lose(What::Bookmark, How::Dropped);
                } else {
                    self.kit.lose(What::Field, How::Approximated);
                    let text = line(words(data.get(46..).unwrap_or_default()));
                    flow.text(&text, look, &mut self.kit.budget)?;
                }
            }
            30 => flow.letter('\u{a0}', look, &mut self.kit.budget)?,
            31 => {
                self.kit.lose(What::Character, How::Approximated);
                flow.letter(' ', look, &mut self.kit.budget)?;
            }
            _ => self.kit.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    /// Paragraphs that are in something else.
    pub(super) fn nested(&mut self, list: &[Para<'a>], place: Where) -> Result<Vec<Block>, Error> {
        self.depth += 1;
        self.kit.budget.depth(self.depth)?;
        let blocks = self.list(list, place);
        self.depth -= 1;
        blocks
    }

    fn bookmark(&mut self, data: &[u8], look: LookId, flow: &mut Flow) -> Result<(), Error> {
        let name: std::sync::Arc<str> = line(words(data).take(16)).into();
        let (starts, ends) = match word(data, 32) {
            1 => (true, false),
            2 => (false, true),
            _ => (true, true),
        };
        if starts {
            let mark = Bookmark::Start(name.clone());
            flow.add(InlineKind::Bookmark(mark), look, &mut self.kit.budget)?;
        }
        if ends {
            flow.add(InlineKind::Bookmark(Bookmark::End(name)), look, &mut self.kit.budget)?;
        }
        Ok(())
    }

    /// A header or a footer.
    fn band(&mut self, control: &Control<'a>) -> Result<(), Error> {
        let before = self.kit.budget.memory_left();
        let list = control.lists.first().map(Vec::as_slice).unwrap_or_default();
        let blocks = self.nested(list, Where::Inside)?;
        let kept = Kept { blocks, cost: before - self.kit.budget.memory_left() };
        let on = match byte(control.data, 9) {
            1 => On::Even,
            2 => On::Odd,
            _ => On::Both,
        };
        let is_header = byte(control.data, 8) == 0;
        let is_right = self.kit.pages.band(is_header, on, kept, &mut self.kit.budget)?;
        self.kit.lose_unless(is_right, What::Header, How::Approximated);
        Ok(())
    }

    /// A number that the program works out.
    fn number(&mut self, data: &[u8], look: LookId, place: Where, flow: &mut Flow) -> Result<(), Error> {
        let budget = &mut self.kit.budget;
        match (word(data, 0), place) {
            (0, _) => {
                let number = Field { kind: FieldKind::PageNumber, result: Vec::new() };
                flow.add(InlineKind::Field(number), look, budget)
            }
            (1 | 2, Where::Note(_)) => flow.add(InlineKind::NoteNumber, look, budget),
            _ => {
                flow.text(&word(data, 2).to_string(), look, budget)?;
                self.kit.lose(What::Field, How::Approximated);
                Ok(())
            }
        }
    }

    fn page_numbers(&mut self, data: &[u8]) -> Result<(), Error> {
        let (at, shape) = (word(data, 0), word(data, 2));
        let edge = match at {
            1 | 4 => Edge::Left,
            2 | 5 => Edge::Middle,
            3 | 6 => Edge::Right,
            _ => Edge::Outside,
        };
        let around =
            if (3..=5).contains(&shape) { ["- ".to_owned(), " -".to_owned()] } else { Default::default() };
        let shape = Shape([0, 2, 3][usize::from(shape % 3)]);
        let numbers = PageNumbers { is_on_top: matches!(at, 1..=3 | 7), edge, shape, around };
        let is_right =
            self.kit.pages.numbers((1..=8).contains(&at).then_some(numbers), &mut self.kit.budget)?;
        self.kit.lose_unless(is_right, What::Header, How::Approximated);
        Ok(())
    }

    /// Up to three letters at the same place.
    fn over_each_other(
        &mut self,
        data: &[u8],
        runs: &mut Runs<'_, 'a>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        if let ((Some(tens), _), (_, Some(ones))) =
            (part_of_circled(word(data, 0)), part_of_circled(word(data, 2)))
            && let Some(sign) = circled(10 * tens + ones)
            && word(data, 4) == 0
        {
            let look = runs.look(sign);
            return flow.letter(sign, look, &mut self.kit.budget);
        }
        self.kit.lose(What::Character, How::Approximated);
        words(data).filter(|&code| code != 0).try_for_each(|code| self.letter(code, runs, flow))
    }

    /// The number of a heading, that the file has with all numbers of the levels above it.
    fn outline(
        &mut self,
        control: &Control<'_>,
        look: LookId,
        flow: &mut Flow,
        label: &mut Option<Label>,
    ) -> Result<(), Error> {
        let data = control.data;
        if word(data, 0) != 1 {
            return Ok(());
        }
        let text = outline(data);
        self.kit.lose(What::List, How::Approximated);
        if flow.is_empty() && label.is_none() {
            self.kit.budget.memory(2 * size_of::<Inline>() + text.len())?;
            *label = Some(Label { inlines: vec![Inline::text(text)], item: None });
            return Ok(());
        }
        flow.text(&text, look, &mut self.kit.budget)
    }
}

/// What the number of a heading looks like.
fn outline(data: &[u8]) -> String {
    let (form, level) = (byte(data, 2), usize::from(byte(data, 3)).min(6));
    let number = |level: usize| u32::from(word(data, 4 + 2 * level)) + 1;
    let path = |to: usize| (0..=to).map(|level| number(level).to_string()).collect::<Vec<_>>().join(".");
    let shown = |shape: u8| Shape(shape).show(number(level));
    // For each level how it looks and what stands around it.
    let of = |shapes: [(&str, u8, &str); 7]| {
        let (before, shape, behind) = shapes[level];
        format!("{before}{}{behind}", shown(shape))
    };
    match form {
        1 => path(level) + ".",
        2 if level == 0 => path(0) + ".",
        2 => path(level),
        3 => of([
            ("", 2, "."),
            ("", 8, "."),
            ("", 0, "."),
            ("", 8, ")"),
            ("(", 0, ")"),
            ("(", 8, ")"),
            ("", 3, ")"),
        ]),
        4 => of([
            ("", 2, "."),
            ("", 4, "."),
            ("", 0, "."),
            ("", 5, ")"),
            ("(", 0, ")"),
            ("(", 5, ")"),
            ("", 3, ")"),
        ]),
        5 => of([
            ("", 0, "."),
            ("", 8, "."),
            ("(", 0, ")"),
            ("(", 8, ")"),
            ("", 0, ")"),
            ("", 8, ")"),
            ("", 5, "."),
        ]),
        130 => "◆".to_owned(),
        129..=132 => "●".to_owned(),
        _ => {
            let shape = word(data, 18 + 2 * level);
            let around = |at: usize| line(std::iter::once(word(data, 32 + 4 * level + 2 * at)));
            let sign = match shape {
                0 => shown(0),
                1 => shown(2),
                2 => shown(3),
                3 => shown(4),
                4 => shown(5),
                5 => shown(8),
                6 => shown(10),
                12 => path(level),
                // Five shapes that no file was seen with: the number itself.
                7..=11 => shown(0),
                128 => String::new(),
                sign => line(std::iter::once(sign)),
            };
            around(0) + &sign + &around(1)
        }
    }
}

/// A date as its pattern says.
fn date(data: &[u8]) -> String {
    let at = |place: usize| u32::from(word(data, 80 + 2 * place));
    let [year, month, week, day, hour, minute] = [0, 1, 2, 3, 4, 5].map(at);
    let mut out = String::new();
    let mut codes = words(data).take(40).take_while(|&code| code != 0).peekable();
    while let Some(code) = codes.next() {
        let is_full = code == u16::from(b'0');
        let code = if is_full { codes.next().unwrap_or_default() } else { code };
        let number = |n: u32| if is_full { format!("{n:02}") } else { n.to_string() };
        let of = |names: &str, n: u32| names.chars().nth(n as usize).map_or_else(String::new, String::from);
        out += &match u8::try_from(code).unwrap_or_default() {
            b'1' => year.to_string(),
            b'!' => format!("{:02}", year % 100),
            b'2' => number(month),
            b'3' => number(day),
            b'6' => of("일월화수목금토", week),
            b'4' => number(if hour % 12 == 0 { 12 } else { hour % 12 }),
            b'$' => number(hour),
            b'5' | b'%' => number(minute),
            b'7' => if hour < 12 { "오전" } else { "오후" }.to_owned(),
            b'\\' => line(codes.next().into_iter()),
            _ => line(std::iter::once(code)),
        };
    }
    out
}

/// The address that a link goes to.
pub(super) fn address(link: &[u8]) -> String {
    let file = signs::text(link.get(..256).unwrap_or(link));
    let place = link.get(256..).map_or_else(String::new, |rest| line(words(rest).take(16)));
    if place.is_empty() { file } else { format!("{file}#{place}") }
}

/// Four numbers of two bytes from a place on: left, right, above, below.
pub(super) fn sides(data: &[u8], at: usize) -> Sides<Length> {
    let side = |n: usize| units(word(data, at + 2 * n));
    Sides { left: side(0), right: side(1), top: side(2), bottom: side(3) }
}

/// The parts of a drawing that have text, each as its bytes, and whether all of them were found.
pub(super) fn texts(data: &[u8]) -> (Vec<&[u8]>, bool) {
    const TEXT_BOX: u16 = 6;
    let mut texts = Vec::new();
    let mut at = 4 + long(data, 0) as usize;
    for _ in 0..long(data, 8) {
        let Some(rest) = data.get(at..) else { return (texts, false) };
        let Some(head) = rest.get(..4 + long(rest, 0) as usize).filter(|head| head.len() >= 6) else {
            return (texts, false);
        };
        let has = |bit: u32| long(head, 88) & 1 << bit != 0;
        if has(19) {
            // A shape with text in it, which stands behind what some shapes have and others not: colours that go over into each
            // other, how the shape is turned, and a pattern.
            let before = [(16, 28), (17, 32), (18, 278)].iter().filter(|part| has(part.0));
            let Some((text, _)) = second(head, 92 + before.map(|part| part.1).sum::<usize>()) else {
                return (texts, false);
            };
            texts.push(text);
        }
        let Some((detail, length)) = second(rest, head.len()) else { return (texts, false) };
        if word(head, 4) == TEXT_BOX {
            texts.push(detail);
        }
        at += length;
    }
    (texts, true)
}

/// Of two stretches with their lengths before them the second, and where it ends.
fn second(data: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let part = |at: usize| {
        let length = u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?);
        let end = (at + 4).checked_add(length as usize)?;
        Some((data.get(at + 4..end)?, end))
    };
    part(part(at)?.1)
}
