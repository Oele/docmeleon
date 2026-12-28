//! Lines of text, and the paragraphs that they make.

use docmeleon_text::{Break, Note, NoteId, NoteKind, NumberKind};

use super::settings::{
    ACROSS, BOLD, DOUBLE, HUNDREDTH, ITALIC, STRIKE, SUB, SUPER, UNDERLINE, own_tabs, plain_tabs,
};
use super::*;
use crate::file::Font;

/// What a tab is for, by the letter that it has: this one for one that WordStar put in.
const SOFT: u8 = 0xa0;

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// A tab as a sequence has it: where it goes, and its letter.
fn tab(code: Code<'_>) -> Option<(Length, u8)> {
    match code {
        Code::Sequence { kind: 9, data } => Some((Length::new(word(data, 2)?.into(), ACROSS), *data.get(4)?)),
        _ => None,
    }
}

/// A tab that sets the text after it in the middle or along the right edge.
fn sets(letter: u8) -> Option<(Alignment, TabKind)> {
    match letter {
        b'!' => Some((Alignment::Center, TabKind::Center)),
        // The description has the first of these, and files have the second.
        b'[' | b']' => Some((Alignment::Right, TabKind::Right)),
        _ => None,
    }
}

impl Reader {
    /// Reads a line that is no command, with how it ends.
    pub(super) fn line(
        &mut self,
        line: &[(usize, Code<'_>)],
        end: Option<Code<'_>>,
        start: usize,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        if flow.open.is_none() {
            self.start(flow)?;
        }
        let is_soft = end == Some(Code::Return { soft: true });
        let rest = self.margin(line, start, flow)?;
        let had = flow.open.as_ref().is_some_and(|open| open.soft.is_some());
        let has_text = !line[rest..].is_empty();
        self.codes(&line[rest..], is_soft, start, flow)?;
        let Some(open) = &mut flow.open else { return Ok(()) };
        match end {
            Some(Code::Return { soft: true }) => {
                open.soft = Some(if had && !has_text { open.soft.unwrap_or(0) + 1 } else { 0 });
            }
            Some(Code::Overprint) => {
                if has_text {
                    self.add(InlineKind::LineBreak, flow)?;
                    self.lose(What::ParagraphFormat, How::Approximated);
                }
            }
            _ => {
                if had && !has_text && !open.is_after_break() {
                    // In a text with double lines a paragraph ends with an empty one.
                    let lines = open.soft.unwrap_or(0) + 1;
                    open.between = Some(open.between.map_or(lines, |between| between.min(lines)));
                }
                self.finish(flow)?;
            }
        }
        Ok(())
    }

    /// Reads what stands before the text of a line because of a margin. Gives where the text begins.
    fn margin(&mut self, line: &[(usize, Code<'_>)], start: usize, flow: &mut Flow) -> Result<usize, Error> {
        let goes_on = flow.open.as_ref().is_some_and(|open| open.soft.is_some());
        // Spaces are the margin's where WordStar broke the line.
        let is_broken = goes_on && !flow.open.as_ref().is_some_and(Open::is_after_break);
        let mut indent = None;
        let mut at = 0;
        while let Some(&(place, code)) = line.get(at) {
            match code {
                Code::SoftSpace => indent = Some(indent.unwrap_or(Length::ZERO) + flow.settings.column),
                Code::Letter(b' ') if is_broken => {
                    indent = Some(indent.unwrap_or(Length::ZERO) + flow.settings.column);
                }
                Code::Sequence { kind: 9, .. } => match tab(code) {
                    Some((to, SOFT)) => indent = Some(to),
                    // Each line of a paragraph that is in the middle has its own.
                    Some((_, letter)) if goes_on && sets(letter).is_some() => {}
                    _ => break,
                },
                Code::Control(_) | Code::Sequence { kind: 1 | 2 | 0x0b | 0x11 | 0x15, .. }
                    if !is_letter(code) =>
                {
                    self.place = start + place;
                    self.code(code, flow)?;
                }
                _ => break,
            }
            at += 1;
        }
        // A line with nothing else has no margin that says anything.
        if at < line.len()
            && let Some(open) = &mut flow.open
        {
            if goes_on {
                let indent = indent.unwrap_or(Length::ZERO);
                open.next = Some(open.next.map_or(indent, |next| next.min(indent)));
                open.has_more = true;
            } else {
                open.first = indent;
            }
        }
        Ok(at)
    }

    /// Reads what is in a line after its margin.
    pub(super) fn codes(
        &mut self,
        line: &[(usize, Code<'_>)],
        is_soft: bool,
        start: usize,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let setting =
            line.iter().filter(|(_, code)| tab(*code).is_some_and(|tab| sets(tab.1).is_some())).count();
        let mut has_text = false;
        for (at, &(place, code)) in line.iter().enumerate() {
            self.place = start + place;
            match code {
                Code::SoftSpace => {
                    // Those that fill a line stand beside a space or a tab. One that stands alone is one that parts words.
                    let is_space = |at: Option<usize>| {
                        let beside = at.and_then(|at| line.get(at)).map(|beside| beside.1);
                        matches!(beside, Some(Code::Letter(b' ') | Code::Control(b'\t')))
                    };
                    let is_next = at > 0 && line[at - 1].1 == Code::SoftSpace;
                    let is_filling = is_next || is_space(at.checked_sub(1)) || {
                        let run = line[at..].iter().take_while(|(_, code)| *code == Code::SoftSpace);
                        is_space(Some(at + run.count()))
                    };
                    if !is_soft || !is_filling {
                        self.letter(' ', flow)?;
                    }
                }
                Code::Sequence { kind: 9, .. } => match tab(code) {
                    Some((to, letter)) if setting == 1 && !has_text && sets(letter).is_some() => {
                        let (alignment, _) = sets(letter).unwrap_or_default();
                        self.begin(flow)?;
                        if let Some(open) = &mut flow.open {
                            open.aligned = Some((alignment, to, letter));
                        }
                    }
                    Some((to, letter)) => self.tab(to, letter, &line[at + 1..], flow)?,
                    None => self.lose(What::Damage, How::Dropped),
                },
                code => self.code(code, flow)?,
            }
            has_text |= is_letter(code) || matches!(code, Code::Sequence { kind: 9, .. });
        }
        Ok(())
    }

    /// Reads one thing that is no space of WordStar's own, tab with a place, or return.
    fn code(&mut self, code: Code<'_>, flow: &mut Flow) -> Result<(), Error> {
        let controls = &mut flow.settings.look.controls;
        match code {
            Code::Letter(byte) | Code::Extended(byte) => {
                let font = flow.settings.look.font.filter(|font| fonts::has_signs(font.typestyle));
                let c = match font {
                    Some(_) if byte > b' ' => {
                        char::from_u32(0xf000 + u32::from(byte)).unwrap_or(char::REPLACEMENT_CHARACTER)
                    }
                    _ => letters::character(byte, flow.settings.look.page()),
                };
                // The byte 0 shows nothing.
                if code != Code::Extended(0) {
                    self.letter(c, flow)?;
                }
            }
            Code::SoftSpace => self.letter(' ', flow)?,
            Code::Control(control) => match control {
                0x02 => *controls ^= BOLD,
                0x04 => {
                    *controls ^= DOUBLE;
                    if *controls & DOUBLE != 0 {
                        self.lose(What::CharacterFormat, How::Approximated);
                    }
                }
                0x13 => *controls ^= UNDERLINE,
                0x14 => *controls ^= SUPER,
                0x16 => *controls ^= SUB,
                0x18 => *controls ^= STRIKE,
                0x19 => *controls ^= ITALIC,
                0x08 => {
                    if let Some(open) = &mut flow.open {
                        open.is_over = open.last.is_some();
                    }
                }
                b'\t' => self.add(InlineKind::Tab, flow)?,
                0x0c => self.add(InlineKind::Break(Break::Page), flow)?,
                0x0f => self.letter('\u{a0}', flow)?,
                0x1e | 0x1f => self.letter('\u{ad}', flow)?,
                // The normal width of letters again.
                0x0e => {}
                // Words between two of these come in the index.
                0x0b => self.lose(What::Field, How::Dropped),
                0x01 | 0x05 | 0x11 | 0x12 | 0x17 => self.lose(What::CharacterFormat, How::Dropped),
                0x06 | 0x07 => self.lose(What::Character, How::Dropped),
                _ => self.lose(What::Unknown, How::Dropped),
            },
            Code::Sequence { kind, data } => self.sequence(kind, data, flow)?,
            Code::Damaged => self.lose(What::Damage, How::Dropped),
            Code::Return { .. } | Code::Overprint => {}
        }
        Ok(())
    }

    fn sequence(&mut self, kind: u8, data: &[u8], flow: &mut Flow) -> Result<(), Error> {
        let look = &mut flow.settings.look;
        match kind {
            1 => match data.first() {
                Some(&color) if fonts::color(color).is_some() => look.color = color,
                _ => self.lose(What::CharacterFormat, How::Dropped),
            },
            // The second has before it whether it is the alternate font.
            2 | 0x15 => {
                let data = if kind == 2 { data } else { data.get(1..).unwrap_or_default() };
                match (word(data, 0), word(data, 2), word(data, 4)) {
                    (Some(width), Some(height), Some(typestyle)) if height > 0 => {
                        look.font = Some(Font { width, height, typestyle });
                        if fonts::name(typestyle).is_none() {
                            self.lose(What::Font, How::Replaced);
                        }
                    }
                    _ => self.lose(What::Font, How::Dropped),
                }
            }
            3..=5 => self.note(kind, data, flow)?,
            6 => self.lose(What::Comment, How::Dropped),
            // Where a page ended, and what is only for a printer.
            0x0b | 0x0c => {}
            0x0d => self.number(data, flow)?,
            0x0e => self.lose(What::Field, How::Dropped),
            0x10 => self.lose(What::Picture, How::Dropped),
            0x11 => match data.first().and_then(|&number| self.styles.get(usize::from(number))) {
                Some(known) => flow.settings.take(known),
                None => self.lose(What::Style, How::Dropped),
            },
            0x16 => self.lose(What::Damage, How::Dropped),
            _ => self.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    /// The number of a paragraph. WordStar counts anew when something changes; here it is text.
    fn number(&mut self, data: &[u8], flow: &mut Flow) -> Result<(), Error> {
        self.lose(What::List, How::Approximated);
        let level = usize::from(data.get(2).copied().unwrap_or(1).clamp(1, 8)) - 1;
        let number = u32::from(word(data, 3 + 2 * level).unwrap_or(0)) + 1;
        let format = |at: usize| data.get(19 + 2 * level + at).copied().unwrap_or(0);
        let kind = match format(0) {
            b'A' => NumberKind::UpperLetter,
            b'a' => NumberKind::LowerLetter,
            b'I' => NumberKind::UpperRoman,
            b'i' => NumberKind::LowerRoman,
            _ => NumberKind::Decimal,
        };
        let mut text = kind.show(number, None);
        // The last level has nothing after it in the format.
        text.push(if format(1).is_ascii_punctuation() { char::from(format(1)) } else { '.' });
        text.chars().try_for_each(|c| self.letter(c, flow))
    }

    fn note(&mut self, kind: u8, data: &[u8], flow: &mut Flow) -> Result<(), Error> {
        let (Some(tag), Some(&conversion), true) = (word(data, 2), data.get(4), flow.is_main) else {
            // In a note the sequence of its own kind is its number.
            let has_number = !flow.is_main && flow.open.is_some() && data.len() >= 5;
            if has_number {
                return self.add(InlineKind::NoteNumber, flow);
            }
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        let text = &data[5..];
        // What is said of the number stands with the number if there is one.
        let inner = codes(text, self.version).find_map(|(_, code)| match code {
            Code::Sequence { kind: own, data } if own == kind => Some(data),
            _ => None,
        });
        let conversion = inner.and_then(|inner| inner.get(4).copied()).unwrap_or(conversion);
        // A mark of one's own stands there, and has nothing of the kind.
        let conversion = if kind == 5 { 0 } else { conversion };
        let kind_of = |number: u8| match number {
            4 => Some(NoteKind::Endnote),
            6 => None,
            _ => Some(NoteKind::Footnote),
        };
        let note_kind = kind_of(if conversion & 15 == 0 { kind } else { conversion & 15 });
        let Some(note_kind) = note_kind else {
            self.lose(What::Comment, How::Dropped);
            return Ok(());
        };
        let mark: Option<Arc<str>> = inner.filter(|_| kind == 5).map(|inner| {
            let letters = codes(inner.get(4..).unwrap_or_default(), self.version);
            let own = letters.filter_map(|(_, code)| match code {
                Code::Letter(byte) | Code::Extended(byte @ 1..) => Some(letters::character(byte, PC)),
                _ => None,
            });
            own.collect::<String>().into()
        });
        let is_end = note_kind == NoteKind::Endnote;
        if !std::mem::replace(&mut self.notes_begun[usize::from(is_end)], true) && kind != 5 {
            let number = inner.and_then(|inner| word(inner, 2)).unwrap_or(tag & 0x7fff);
            let numbers = if is_end { &mut self.document.endnotes } else { &mut self.document.footnotes };
            numbers.start = u32::from(number.max(1));
            numbers.kind = match conversion >> 4 {
                1 => NumberKind::UpperLetter,
                2 => NumberKind::LowerLetter,
                _ => NumberKind::Decimal,
            };
        }
        self.budget.memory(size_of::<Note>() + size_of::<Flow>() + size_of::<Settings>())?;
        let mut inside = Flow::new(false, self.version);
        let place = self.place;
        self.text(text, place, &mut inside)?;
        if !inside.own.is_empty() {
            self.lose(What::Unknown, How::Dropped);
        }
        let id = NoteId(self.document.notes.len() as u32);
        let mark = mark.filter(|mark| !mark.is_empty());
        self.document.notes.push(Note { kind: note_kind, mark, blocks: inside.blocks });
        self.place = place;
        self.add(InlineKind::Note(id), flow)
    }

    /// A tab that goes to a place of its own.
    fn tab(
        &mut self,
        to: Length,
        letter: u8,
        after: &[(usize, Code<'_>)],
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.begin(flow)?;
        let Flow { settings, is_main, open: Some(open), .. } = flow else { return Ok(()) };
        let mut stop = TabStop { position: to, ..TabStop::default() };
        let is_new = match letter {
            b' ' | SOFT => {
                if open.went.last() != Some(&to) && open.went.len() < MOST_STOPS {
                    open.went.push(to);
                }
                false
            }
            b'#' => {
                // The tab goes to where the number begins, and the stop is where its point is.
                let Font { height, typestyle, .. } = settings.look.font.unwrap_or(fonts::FIRST);
                let whole = after.iter().map_while(|&(_, code)| match code {
                    Code::Letter(byte) if fonts::is_whole(byte) => {
                        Some(fonts::letter_width(typestyle, height, byte))
                    }
                    _ => None,
                });
                let point = to + Length::new(whole.take(fonts::MOST_WHOLE).sum(), ACROSS);
                // The next whole hundredth of an inch: never before where the tab began.
                let hundredth = Length::new(1, HUNDREDTH).smallest();
                stop.position =
                    Length::from_smallest((point.smallest() + hundredth - 1) / hundredth * hundredth);
                stop.kind = TabKind::Decimal;
                let has = |stop: &TabStop| stop.kind == TabKind::Decimal;
                !*is_main || !settings.tabs.as_deref().unwrap_or_default().iter().any(has)
            }
            // In a paragraph that a tab has set already this one only goes to its place.
            b'!' | b'[' | b']' if open.aligned.is_some() => true,
            _ => match sets(letter) {
                Some((_, TabKind::Center)) => {
                    stop.position = (settings.left + settings.right).scaled(1, 2);
                    stop.kind = TabKind::Center;
                    true
                }
                Some((_, kind)) => {
                    (stop.position, stop.kind) = (settings.right, kind);
                    true
                }
                None => {
                    stop.leader = match letter {
                        b'-' => TabLeader::Hyphens,
                        b'_' => TabLeader::Line,
                        b'=' => TabLeader::Equals,
                        _ => TabLeader::Dots,
                    };
                    if !matches!(letter, b'-' | b'_' | b'=' | b'.') {
                        self.lose(What::ParagraphFormat, How::Approximated);
                    }
                    true
                }
            },
        };
        if is_new && !open.stops.contains(&stop) {
            if open.stops.len() < MOST_STOPS {
                open.stops.push(stop);
            } else {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
        }
        self.add(InlineKind::Tab, flow)
    }

    // The paragraph.

    /// Opens a paragraph, in a new section if the pages are others now.
    pub(super) fn start(&mut self, flow: &mut Flow) -> Result<(), Error> {
        self.budget.memory(size_of::<Open>() + size_of::<Block>())?;
        if flow.is_main && (std::mem::take(&mut flow.has_new_sheet) || flow.page_number.is_some()) {
            let mut section = self.sheet(&flow.settings)?;
            let is_first = self.document.sections.is_empty();
            if is_first || !self.is_last_sheet(&section) || flow.page_number.is_some() {
                let last = self.last_section();
                if is_first {
                    self.document.sections.clear();
                } else {
                    last.blocks = std::mem::take(&mut flow.blocks);
                    section.start = if std::mem::take(&mut flow.new_page) {
                        SectionStart::Page
                    } else {
                        SectionStart::Continuous
                    };
                }
                section.first_page = flow.page_number.take();
                self.budget.memory(size_of::<Section>())?;
                self.document.sections.push(section);
            }
        }
        let mut open = Open::default();
        open.paragraph.own = std::mem::take(&mut flow.own);
        open.paragraph.props.page_break_before = std::mem::take(&mut flow.new_page).then_some(true);
        flow.open = Some(open);
        if std::mem::take(&mut flow.new_column) {
            self.add(InlineKind::Break(Break::Column), flow)?;
        }
        Ok(())
    }

    /// The text of a paragraph begins: what holds here holds for all of it.
    fn begin(&mut self, flow: &mut Flow) -> Result<(), Error> {
        if let Some(open) = &mut flow.open
            && open.settings.is_none()
        {
            self.budget.memory(size_of::<Settings>())?;
            open.settings = Some(Box::new(flow.settings.clone()));
        }
        Ok(())
    }

    /// Goes on after a soft return, with a space if there is none.
    fn join(&mut self, flow: &mut Flow) -> Result<(), Error> {
        let Some(open) = &mut flow.open else { return Ok(()) };
        let Some(between) = open.soft.take() else { return Ok(()) };
        if !open.is_after_break() {
            open.between = Some(open.between.map_or(between, |least| least.min(between)));
        }
        let has_space = open.last.is_none_or(|last| matches!(last, ' ' | '\u{ad}' | '-'));
        if has_space { Ok(()) } else { self.letter(' ', flow) }
    }

    /// Adds a letter to the text, over the one before it if there was a control for that.
    pub(super) fn letter(&mut self, c: char, flow: &mut Flow) -> Result<(), Error> {
        self.begin(flow)?;
        self.join(flow)?;
        let mut look = flow.settings.look;
        let Some(open) = &mut flow.open else { return Ok(()) };
        if std::mem::take(&mut open.is_over)
            && let Some(last) = open.last
            && let Some(Inline { kind: InlineKind::Text(text), .. }) = open.paragraph.inlines.last_mut()
        {
            let one = if c == last { Some(c) } else { letters::over(last, c) };
            let is_line = c != last && (c == '_' || last == '_');
            if one.is_some() || is_line {
                text.pop();
                if text.is_empty() {
                    open.paragraph.inlines.pop();
                }
                look.controls |= match one {
                    Some(_) if c == last => BOLD,
                    _ if is_line => UNDERLINE,
                    _ => 0,
                };
                let c = one.unwrap_or(if c == '_' { last } else { c });
                return self.put(c, look, flow);
            }
            self.losses.add(What::Character, How::Approximated, Place::Byte(self.place as u64));
        }
        self.put(c, look, flow)
    }

    fn put(&mut self, c: char, look: Look, flow: &mut Flow) -> Result<(), Error> {
        self.budget.memory(c.len_utf8())?;
        let props = self.chars(look)?;
        let Some(open) = &mut flow.open else { return Ok(()) };
        open.last = Some(c);
        match open.paragraph.inlines.last_mut() {
            Some(Inline { kind: InlineKind::Text(text), props: last, .. }) if *last == props => text.push(c),
            _ => {
                self.budget.memory(size_of::<Inline>())?;
                open.paragraph.inlines.push(Inline { props, ..Inline::text(c) });
            }
        }
        Ok(())
    }

    /// Adds something that is no letter.
    pub(super) fn add(&mut self, kind: InlineKind, flow: &mut Flow) -> Result<(), Error> {
        self.begin(flow)?;
        self.join(flow)?;
        self.budget.memory(size_of::<Inline>())?;
        let props = self.chars(flow.settings.look)?;
        let Some(open) = &mut flow.open else { return Ok(()) };
        // After these a line that goes on needs no space.
        let is_end = matches!(kind, InlineKind::Tab | InlineKind::LineBreak | InlineKind::Break(_));
        open.last = is_end.then_some(' ').or(Some('\u{fffc}'));
        open.is_over = false;
        open.paragraph.inlines.push(Inline { props, ..Inline::new(kind) });
        Ok(())
    }

    /// The end of a paragraph.
    pub(super) fn finish(&mut self, flow: &mut Flow) -> Result<(), Error> {
        self.begin(flow)?;
        let look = Look { style: None, ..flow.settings.look };
        // With nothing after it, a tab to the middle is only a tab.
        if let Some(Open { aligned, paragraph, .. }) = &mut flow.open
            && paragraph.inlines.is_empty()
            && let Some((_, to, letter)) = aligned.take()
        {
            self.tab(to, letter, &[], flow)?;
        }
        let Some(open) = flow.open.take() else { return Ok(()) };
        let mut p = open.paragraph;
        let Some(settings) = open.settings else { return Ok(()) };
        p.style = settings.look.style;
        p.mark = self.chars(Look { style: p.style, ..look })?;
        let page_break_before = p.props.page_break_before;
        let alignment = if settings.is_centered {
            Some(Alignment::Center)
        } else {
            open.aligned.map(|aligned| aligned.0)
        };
        let (left, first) = match (alignment, open.has_more) {
            (Some(_), _) => (settings.left, Length::ZERO),
            // Where no command says anything, the lines do.
            (None, true) if !flow.is_main => {
                let left = open.next.unwrap_or(Length::ZERO);
                (left, open.first.unwrap_or(Length::ZERO) - left)
            }
            (None, false) if !flow.is_main => (open.first.unwrap_or(Length::ZERO), Length::ZERO),
            (None, has_more) => {
                let next = open.next.filter(|_| has_more);
                edges(settings.left, settings.first, open.first, next)
            }
        };
        // The first line may hang out before the edge of the others, where a tab goes too.
        let went = open.went.into_iter().filter(|&to| first >= Length::ZERO || !is_near(to, left));
        let tabs = if flow.is_main {
            tabs(settings.tabs.as_deref(), open.stops, went)
        } else {
            // No command says which there are, so there are those that are used.
            only_used(open.stops, went)
        };
        self.budget.memory(tabs.len() * size_of::<TabStop>())?;
        p.props = ParaProps {
            alignment: alignment.or(settings.alignment).or(Some(self.justified)),
            left: Some(left),
            first_line: Some(first),
            // For now this is where its lines end; they are never shorter than this.
            right: flow.is_main.then(|| settings.right.max(left.max(left + first) + LEAST)),
            line_spacing: Some(settings.line_spacing(open.between)),
            // Without any there are those that every document has.
            tabs: own_tabs(tabs).filter(|tabs| !tabs.is_empty()).map(|tabs| tabs.to_vec()),
            page_break_before,
            ..ParaProps::default()
        };
        flow.blocks.push(Block::Paragraph(p));
        Ok(())
    }
}

fn is_letter(code: Code<'_>) -> bool {
    matches!(code, Code::Letter(_) | Code::Extended(_) | Code::SoftSpace)
        || matches!(code, Code::Control(b'\t' | 0x0c | 0x0f | 0x1e | 0x1f))
        || matches!(code, Code::Sequence { kind: 3..=5 | 0x0d, .. })
}

/// Where a paragraph begins and its first line from there: what the commands say if the lines stand so, and otherwise where
/// they do stand. `first` and `next` are what WordStar put before the first line and the others.
fn edges(left: Length, own: Option<Length>, first: Option<Length>, next: Option<Length>) -> (Length, Length) {
    let begins = own.unwrap_or(left);
    match (first, next) {
        (None, None) => (left, begins - left),
        (Some(first), None) if is_near(first, begins) => (left, begins - left),
        (Some(first), None) if is_near(first, left) => (left, Length::ZERO),
        (Some(first), None) => (first, Length::ZERO),
        // Commands that nothing in the lines agrees with are for text that was set anew only when it was printed.
        (None, Some(Length::ZERO)) => (left, begins - left),
        (first, Some(next)) => {
            let first = first.unwrap_or(Length::ZERO);
            let left = if is_near(next, left) { left } else { next };
            (left, if is_near(first, begins) { begins } else { first } - left)
        }
    }
}

/// Those stops that tabs make or go to, or none if there is one at every half inch.
fn only_used(mut stops: Vec<TabStop>, went: impl Iterator<Item = Length>) -> Vec<TabStop> {
    let is_half = |stop: &TabStop| stop.position.smallest() % EACH_TAB.smallest() == 0;
    let is_plain = stops.is_empty();
    stops.extend(went.map(|position| TabStop { position, ..TabStop::default() }));
    if is_plain && stops.iter().all(is_half) {
        stops.clear();
    }
    stops
}

/// The tab stops of a paragraph: those that are set, those of tabs that make their own, and places where tabs went that are none
/// of them.
fn tabs(own: Option<&[TabStop]>, more: Vec<TabStop>, went: impl Iterator<Item = Length>) -> Vec<TabStop> {
    let mut stops = own.map_or_else(plain_tabs, <[TabStop]>::to_vec);
    let last = own.and_then(<[TabStop]>::last).map_or(Length::ZERO, |stop| stop.position);
    let is_half = |to: Length| {
        to > last && is_near(to, EACH_TAB.scaled((to.smallest() + NEAR.smallest()) / EACH_TAB.smallest(), 1))
    };
    let strange =
        went.filter(|&to| !stops.iter().chain(&more).any(|stop| is_near(stop.position, to)) && !is_half(to));
    let strange: Vec<TabStop> = strange.map(|position| TabStop { position, ..TabStop::default() }).collect();
    for stop in more {
        stops.retain(|other| !is_near(other.position, stop.position));
        stops.push(stop);
    }
    stops.extend(strange);
    stops
}
