//! Lines with a dot command.

use docmeleon_text::{Bands, Break, Columns, NoteNumbers, NumberKind, NumbersAgain, Page};

use super::settings::{Band, LINE as HIGH, RIGHT, own_tabs};
use super::*;
use crate::dots::{self, Measure};
use crate::file::is_harmless;

/// An inch, and the paper that a page of its length is on: the A sizes, and otherwise letter.
const INCH: Length = Length::points(72);
const A4: [Length; 2] = [Length::from_smallest(7_560_000), Length::from_smallest(10_692_000)];
/// So much a length may differ from that of a paper: a line of WordStar's.
const ABOUT: i64 = 76_200;

/// How wide a page is of this length.
pub(crate) fn width_of(length: Length, is_wide: bool) -> Length {
    let is_about = |other: Length| (length.smallest() - other.smallest()).abs() <= ABOUT;
    match is_wide {
        false if is_about(A4[1]) => A4[0],
        false => INCH.scaled(17, 2),
        true if is_about(A4[0]) => A4[1],
        true => INCH.scaled(11, 1),
    }
}

/// The footer of a page if a text says nothing of it: its number in the middle.
pub(crate) fn plain_footer() -> Vec<Block> {
    let number = InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() });
    let props = ParaProps { alignment: Some(Alignment::Center), ..ParaProps::default() };
    vec![Block::Paragraph(Paragraph { props, inlines: vec![Inline::new(number)], ..Paragraph::default() })]
}

impl Reader {
    /// The name of the command in a line, if it is one.
    pub(super) fn command_of(&mut self, line: &[(usize, Code<'_>)]) -> Option<[u8; 2]> {
        let byte = |at: usize| match line.get(at) {
            Some(&(_, Code::Letter(byte))) => byte,
            _ => 0,
        };
        if byte(0) != b'.' {
            return None;
        }
        // Two dots are for a remark. With three a line of text goes on, whatever WordStar makes of it when it prints.
        if byte(1) == b'.' && byte(2) != b'.' {
            return Some(*b"..");
        }
        let name = dots::name(byte(1), byte(2)).filter(|name| {
            // Before a number there is no letter: a line may start with the end of a file's name.
            let has_number = matches!(
                name,
                [b'L' | b'R' | b'P' | b'H' | b'F', b'M']
                    | [b'M', b'T' | b'B']
                    | [b'P', b'L' | b'N' | b'A' | b'C' | b'G']
                    | [b'L', b'S']
                    | [b'C', b'W' | b'O' | b'B' | b'P' | b'C']
                    | [b'T', b'B']
                    | [b'O', b'P']
            );
            name != b".."
                && !(has_number
                    && byte(3).is_ascii_alphabetic()
                    && !matches!(byte(4), b'0'..=b'9' | b'.' | b' '))
        });
        if name.is_none() {
            // WordStar would not print it, but whoever wrote it may have meant text.
            self.lose(What::Unknown, How::Approximated);
        }
        name
    }

    /// Does what a command says, or keeps it with the next paragraph if the document has no place for it.
    pub(super) fn command(
        &mut self,
        name: [u8; 2],
        raw: &[u8],
        line: &[(usize, Code<'_>)],
        start: usize,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.budget.work(raw.len())?;
        self.budget.memory(raw.len())?;
        let text = dots::plain(raw, self.version);
        let value = text.get(3..).unwrap_or_default();
        let is_band = matches!(name, [b'H', b'E' | b'1'..=b'5'] | [b'F', b'O' | b'1'..=b'5']);
        let is_done = if is_band {
            self.band(name, line, start, flow)?
        } else {
            self.for_pages(name, value, flow)? || for_text(name, value, &mut flow.settings)
        };
        if !is_done {
            if raw.len() < 0x8000 && is_harmless(raw) {
                self.budget.memory(size_of::<Own>())?;
                flow.own.push(Own { format: crate::NAME, key: LINE, data: raw.into() });
            } else {
                self.lose(What::Unknown, How::Dropped);
            }
        }
        // Sequences in the line that hold for the text after it. Those of a header are its own.
        for &(place, code) in line.iter().filter(|_| !is_band && is_done) {
            self.place = start + place;
            if let Code::Sequence { kind: 1 | 2 | 0x11 | 0x15, .. } = code {
                self.codes(&[(place, code)], false, start, flow)?;
            }
        }
        Ok(())
    }

    /// Does a command that is about pages. Gives whether it is one, with a value that is understood.
    fn for_pages(&mut self, name: [u8; 2], value: &str, flow: &mut Flow) -> Result<bool, Error> {
        let measure = dots::measure(value).map(|found| found.0);
        let settings = &mut flow.settings;
        let columns = settings.column;
        // The measure of a command, more or less than the one that holds.
        let set = |own: &mut Length, unit: Length| {
            let Some(measure) = measure else { return false };
            let length = measure.length(unit);
            *own = (if measure.is_change { *own + length } else { length })
                .clamp(Length::ZERO, INCH.scaled(100, 1));
            true
        };
        let is_done = match &name {
            b"MT" => set(&mut settings.top, HIGH),
            b"MB" => set(&mut settings.bottom, HIGH),
            b"HM" => set(&mut settings.header_margin, HIGH),
            b"FM" => set(&mut settings.footer_margin, HIGH),
            b"PL" => {
                let is_said = set(&mut settings.length, HIGH);
                settings.length = settings.length.max(INCH);
                // In hundredths of an inch it is not exactly that of the paper.
                let is_paper =
                    |paper: &Length| (settings.length - *paper).smallest().abs() < Length::PER_INCH / 200;
                settings.length = A4.into_iter().find(is_paper).unwrap_or(settings.length);
                is_said
            }
            b"PO" => {
                // One for the pages with an odd number, which have the first page, or for the others.
                let pages = value.trim_start().chars().next().map(|c| c.to_ascii_lowercase());
                match (pages, value.trim_start().get(1..).and_then(dots::measure)) {
                    (Some('e'), Some(_)) => {
                        self.lose(What::Section, How::Dropped);
                        true
                    }
                    (Some('o'), Some((measure, _))) => {
                        settings.offset = measure.length(columns);
                        true
                    }
                    _ => set(&mut settings.offset, columns),
                }
            }
            b"PR" => {
                let value: String = value.chars().filter(|c| !c.is_whitespace()).collect();
                match value.to_ascii_lowercase().get(..4) {
                    Some("or=l") => settings.is_wide = true,
                    Some("or=p") => settings.is_wide = false,
                    _ => return Ok(false),
                }
                true
            }
            b"CO" => {
                let (count, rest) =
                    dots::measure(value).map_or((1, ""), |(count, rest)| (count.number(), rest));
                settings.columns = count.clamp(1, 8) as u16;
                let gap = rest.trim_start_matches([',', ' ']);
                if let Some((gap, _)) = dots::measure(gap) {
                    settings.gap = gap.length(columns).clamp(Length::ZERO, INCH.scaled(20, 1));
                }
                true
            }
            b"OP" => {
                settings.has_numbers = false;
                true
            }
            b"PG" => {
                settings.has_numbers = true;
                true
            }
            b"PN" => {
                settings.has_numbers = true;
                flow.page_number =
                    measure.map(|n| n.number().clamp(0, 9_999_999) as u32).filter(|_| flow.is_main);
                true
            }
            b"PA" | b"CB" => {
                self.new_page(name == *b"PA", flow)?;
                return Ok(true);
            }
            b"F#" | b"E#" => return Ok(self.note_numbers(name[0] == b'E', value)),
            _ => return Ok(false),
        };
        flow.has_new_sheet = flow.is_main;
        if !flow.is_main && is_done {
            self.lose(What::Section, How::Dropped);
        }
        Ok(is_done)
    }

    /// A new page or a new column, also in the middle of a paragraph.
    fn new_page(&mut self, is_page: bool, flow: &mut Flow) -> Result<(), Error> {
        if !flow.is_main {
            self.lose(What::Section, How::Dropped);
            return Ok(());
        }
        if flow.open.as_ref().is_some_and(|open| open.last.is_some()) {
            if let Some(open) = &mut flow.open {
                // No space is needed here, and the paragraph goes on after it.
                open.last = Some(' ');
            }
            self.add(InlineKind::Break(if is_page { Break::Page } else { Break::Column }), flow)?;
            if let Some(open) = &mut flow.open {
                open.soft = Some(0);
            }
            return Ok(());
        }
        if flow.new_page || flow.new_column {
            // There is nothing on the page before this.
            self.start(flow)?;
            self.finish(flow)?;
        }
        if is_page {
            flow.new_page = true;
        } else {
            flow.new_column = true;
        }
        Ok(())
    }

    /// How notes are counted, if there was none yet.
    fn note_numbers(&mut self, is_end: bool, value: &str) -> bool {
        let value = value.trim();
        let (kind, start) = match value.as_bytes() {
            [b'0'..=b'9', ..] if value.len() < 7 && value.bytes().all(|byte| byte.is_ascii_digit()) => {
                (NumberKind::Decimal, value.parse().unwrap_or(1))
            }
            [letter @ b'A'..=b'Z'] => (NumberKind::UpperLetter, u32::from(letter - b'A') + 1),
            [letter @ b'a'..=b'z'] => (NumberKind::LowerLetter, u32::from(letter - b'a') + 1),
            _ => return false,
        };
        if std::mem::replace(&mut self.notes_begun[usize::from(is_end)], true) {
            return false;
        }
        let numbers = if is_end { &mut self.document.endnotes } else { &mut self.document.footnotes };
        *numbers = NoteNumbers { kind, start, again: NumbersAgain::Never };
        true
    }

    /// A line of a header or a footer.
    fn band(
        &mut self,
        name: [u8; 2],
        line: &[(usize, Code<'_>)],
        start: usize,
        flow: &mut Flow,
    ) -> Result<bool, Error> {
        let byte = |at: usize| match line.get(at) {
            Some(&(_, Code::Letter(byte))) => Some(byte),
            _ => None,
        };
        let number = if name[1].is_ascii_digit() { usize::from(name[1] - b'1') } else { 0 };
        let is_alone = byte(4).is_none_or(|byte| byte == b' ');
        let pages = match byte(3).map(|byte| byte.to_ascii_lowercase()) {
            Some(b'o') if is_alone => 1,
            Some(b'e') if is_alone => 2,
            _ => 0,
        };
        let from = 3 + usize::from(pages > 0);
        let from = from + usize::from(byte(from) == Some(b' '));
        let line = line.get(from..).unwrap_or_default();
        let paragraph = if line.is_empty() { None } else { Some(self.band_line(line, start, flow)?) };
        let bands = Arc::make_mut(&mut flow.settings.bands);
        let band: &mut Band = &mut bands[usize::from(name[0] == b'F')];
        // The copy for this command is paid for by its line, and there are at most 30 lines.
        self.budget.memory(30 * size_of::<Paragraph>())?;
        if pages == 0 {
            band.iter_mut().for_each(|lines| lines[number] = None);
        }
        band[pages][number] = paragraph;
        flow.has_new_sheet = flow.is_main;
        Ok(true)
    }

    fn band_line(
        &mut self,
        line: &[(usize, Code<'_>)],
        start: usize,
        flow: &Flow,
    ) -> Result<Paragraph, Error> {
        let mut inside = Flow::new(false, self.version);
        inside.settings = flow.settings.clone();
        inside.settings.look.controls = 0;
        inside.settings.look.style = None;
        (inside.settings.left, inside.settings.first, inside.settings.is_centered) =
            (Length::ZERO, None, false);
        inside.settings.alignment = Some(Alignment::Left);
        (inside.settings.spacing, inside.settings.line_height) = (None, None);
        self.budget.memory(size_of::<Flow>())?;
        self.start(&mut inside)?;
        let is_empty = line.iter().all(|(_, code)| matches!(code, Code::Letter(b' ') | Code::SoftSpace));
        let mut from = 0;
        let mut is_plain = false;
        for (at, &(_, code)) in line.iter().enumerate().filter(|_| !is_empty) {
            // A number sign is the number of the page, unless a backslash is before it.
            if is_plain {
                is_plain = false;
                continue;
            }
            match code {
                Code::Letter(b'#') => {
                    self.codes(&line[from..at], false, start, &mut inside)?;
                    let number = Field { kind: FieldKind::PageNumber, result: Vec::new() };
                    self.add(InlineKind::Field(number), &mut inside)?;
                    from = at + 1;
                }
                Code::Letter(b'\\') => {
                    self.codes(&line[from..at], false, start, &mut inside)?;
                    from = at + 1;
                    is_plain = true;
                }
                // The spaces after this are only for pages at the right.
                Code::Control(0x0b) => {
                    self.codes(&line[from..at], false, start, &mut inside)?;
                    self.lose(What::Header, How::Approximated);
                    from = at + 1;
                }
                _ => {}
            }
        }
        if !is_empty {
            self.codes(&line[from..], false, start, &mut inside)?;
        }
        self.finish(&mut inside)?;
        let plain = super::settings::plain_paras();
        let Some(Block::Paragraph(mut p)) = inside.blocks.pop() else { return Ok(Paragraph::default()) };
        p.props.right = None;
        p.props = p.props.beyond(&ParaProps::default(), &plain);
        Ok(p)
    }

    /// The pages as the settings have them, as a section without text.
    pub(super) fn sheet(&mut self, settings: &Settings) -> Result<Section, Error> {
        let size = |p: &Paragraph| size_of::<Block>() + 2 * p.inlines.len() * size_of::<Inline>();
        let lines = settings.bands.iter().flatten().flatten().flatten();
        self.budget.memory(size_of::<Section>() + 2 * lines.map(size).sum::<usize>())?;
        let width = width_of(settings.length, settings.is_wide);
        // Some room is left for the text.
        let left = settings.offset.min(width - INCH);
        let [headers, footers] = [0, 1].map(|number| bands_of(&settings.bands[number]));
        let mut page = Page { width, height: settings.length, ..Page::default() };
        page.margins.left = left;
        (page.margins.top, page.margins.bottom) = (settings.top, settings.bottom);
        // From the edge of the paper: what is left of the margin beside the lines and the room below them.
        let from_edge = |margin: Length, room: Length, bands: &Bands| {
            let lines = bands.other.as_ref().map_or(1, |blocks| blocks.len().max(1)) as i64;
            (margin - room - HIGH.scaled(lines, 1)).max(Length::ZERO)
        };
        page.header = from_edge(settings.top, settings.header_margin, &headers);
        page.footer = from_edge(settings.bottom, settings.footer_margin, &footers);
        let mut section = Section {
            page,
            columns: Columns { count: settings.columns, ..Columns::default() },
            headers,
            footers,
            ..Section::default()
        };
        if settings.columns > 1 {
            section.columns.gap = settings.gap;
        }
        if section.footers == Bands::default() && settings.has_numbers && settings.bottom > Length::ZERO {
            section.footers.other = Some(plain_footer());
        }
        let has_even = [&section.headers, &section.footers].iter().any(|bands| bands.even.is_some());
        self.document.even_pages_differ |= has_even;
        Ok(section)
    }
}

/// The header or the footer that some lines make.
fn bands_of(band: &Band) -> Bands {
    let [all, odd, even] = band;
    let differs = odd.iter().chain(even).any(Option::is_some);
    let blocks = |own: &[Option<Paragraph>; 5]| {
        let line = |number: usize| own[number].as_ref().or(all[number].as_ref());
        let count = (0..5).rev().find(|&number| line(number).is_some()).map_or(0, |last| last + 1);
        let blocks = (0..count).map(|number| Block::Paragraph(line(number).cloned().unwrap_or_default()));
        Some(blocks.collect::<Vec<_>>()).filter(|blocks| !blocks.is_empty())
    };
    Bands {
        other: blocks(odd),
        first: None,
        even: if differs { Some(blocks(even).unwrap_or_default()) } else { None },
    }
}

/// Does a command that is about lines of text. Gives whether it is one, with a value that is understood.
fn for_text(name: [u8; 2], value: &str, settings: &mut Settings) -> bool {
    if name == *b"RR" {
        return ruler(value, settings);
    }
    let value = value.trim();
    let measure = dots::measure(value).map(|found| found.0);
    let is_on = |value: &str| match value.to_ascii_lowercase().as_str() {
        "on" | "" => Some(true),
        "off" => Some(false),
        _ => None,
    };
    // A column's number is that of its first letter, and the lines end with the last letter.
    let place = |measure: Measure, now: Length, first: i64| {
        let length = measure.length(settings.column);
        let is_own = measure.unit == dots::Unit::Own && !measure.is_change;
        let length = if is_own { length - settings.column.scaled(first, 1) } else { length };
        (if measure.is_change { now + length } else { length }).clamp(Length::ZERO, INCH.scaled(30, 1))
    };
    match &name {
        b"LM" => {
            let Some(measure) = measure else {
                return value.is_empty() && reset(&mut settings.left, Length::ZERO);
            };
            settings.left = place(measure, settings.left, 1);
        }
        b"RM" => {
            let Some(measure) = measure else { return value.is_empty() && reset(&mut settings.right, RIGHT) };
            settings.right = place(measure, settings.right, 0);
        }
        b"PM" => match measure {
            Some(measure) => {
                settings.first = Some(place(measure, settings.first.unwrap_or(settings.left), 1))
            }
            None if value.is_empty() => settings.first = None,
            None => return false,
        },
        b"TB" => {
            let mut stops = Vec::new();
            for part in value.split([' ', ',']).filter(|part| !part.is_empty()) {
                let kind = if part.starts_with('#') { TabKind::Decimal } else { TabKind::Left };
                let Some((measure, "")) = dots::measure(part.trim_start_matches('#')) else { return false };
                let position = place(measure, Length::ZERO, 1);
                stops.push(TabStop { position, kind, leader: TabLeader::None });
            }
            settings.tabs = if stops.is_empty() { None } else { own_tabs(stops) };
        }
        b"LS" => match measure.map(Measure::number) {
            Some(lines @ 1..=9) => settings.spacing = Some(lines as u8),
            _ => return false,
        },
        b"LH" => match measure {
            Some(measure) if measure.amount > 0 && !measure.is_change => {
                let height = measure.length(Length::from_smallest(Length::PER_INCH / 48));
                settings.line_height = Some(height).filter(|&height| height != HIGH);
            }
            _ if value.eq_ignore_ascii_case("a") => settings.line_height = None,
            _ => return false,
        },
        b"CW" => match measure {
            Some(measure)
                if (1000..=240_000).contains(&measure.amount) && measure.unit == dots::Unit::Own =>
            {
                // Letters of ten to the inch are twelve points high, and others in the same way.
                let width = measure.length(Length::from_smallest(Length::PER_INCH / 120));
                settings.look.size = Some(measure.length(Length::points(1))).filter(|&size| size != SIZE);
                if settings.look.font.is_none() {
                    settings.column = width;
                }
            }
            _ => return false,
        },
        b"OC" => match is_on(value) {
            Some(is_on) => settings.is_centered = is_on,
            None => return false,
        },
        b"OJ" => {
            settings.alignment = Some(match value.to_ascii_lowercase().as_str() {
                "on" | "" => Alignment::Justify,
                "off" => Alignment::Left,
                "c" => Alignment::Center,
                "r" => Alignment::Right,
                _ => return false,
            });
        }
        // The lines of a document are always set anew, and the writer says so in each file.
        b"PF" => return value.eq_ignore_ascii_case("on"),
        b"UL" => match is_on(value) {
            Some(is_on) => settings.look.underlines_spaces = is_on,
            None => return false,
        },
        _ => return false,
    }
    true
}

fn reset(own: &mut Length, to: Length) -> bool {
    *own = to;
    true
}

/// A picture of the line above the text: its margins and tab stops are where the signs for them stand. The command's own letters
/// stand for the first three columns.
fn ruler(value: &str, settings: &mut Settings) -> bool {
    if let &[number @ b'0'..=b'9'] = value.trim().as_bytes() {
        // Those that WordStar comes with.
        let half = INCH.scaled(1, 2);
        let (left, right, first) = match number {
            b'0' => (Length::ZERO, RIGHT, None),
            b'1' => (half, RIGHT - half, None),
            b'2' => (half, RIGHT, Some(Length::ZERO)),
            _ => return false,
        };
        (settings.left, settings.right, settings.first, settings.tabs) = (left, right, first, None);
        return true;
    }
    let at = |column: usize| settings.column.scaled(column as i64 + 3, 1);
    let (mut left, mut right, mut first, mut stops) = (Length::ZERO, None, None, Vec::new());
    for (column, sign) in value.trim_end().bytes().enumerate() {
        let kind = match sign.to_ascii_uppercase() {
            b'L' => {
                left = at(column);
                continue;
            }
            b'P' => {
                first = Some(at(column));
                continue;
            }
            b'R' => {
                right = Some(at(column + 1));
                continue;
            }
            b'!' => TabKind::Left,
            b'#' => TabKind::Decimal,
            b'-' | b' ' | b'V' | b'.' | b'=' => continue,
            _ => return false,
        };
        // More stops than a line has columns are none.
        if column > 300 {
            return false;
        }
        stops.push(TabStop { position: at(column), kind, leader: TabLeader::None });
    }
    let Some(right) = right else { return false };
    (settings.left, settings.right, settings.first) = (left, right, first);
    settings.tabs = own_tabs(stops);
    true
}
