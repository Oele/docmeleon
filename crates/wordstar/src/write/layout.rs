//! How paragraphs stand: the commands before them, and their lines.

use super::*;

/// Lines end at most so far from the left edge.
const MOST: Length = Length::points(2160);
/// More tab stops than this are not in one command.
const MOST_TABS: usize = 32;

/// The nearest place that is a whole number of hundredths of an inch.
pub(super) fn round(length: Length) -> Length {
    Length::new(length.in_units(HUNDREDTH), HUNDREDTH)
}

/// A place in a command.
pub(super) fn inches(length: Length) -> String {
    let n = length.in_units(HUNDREDTH).max(0);
    format!("{}.{:02}\"", n / 100, n % 100)
}

/// How high a line is, as a command has it: in 48ths of an inch, or in hundredths if that is nearer.
fn high(height: Length) -> (Length, String) {
    let n = height.in_units(Unit::per_inch(48));
    let (parts, hundredths) = (Length::new(n, Unit::per_inch(48)), round(height));
    let far = |other: Length| (other - height).smallest().abs();
    if far(parts) <= far(hundredths) { (parts, n.to_string()) } else { (hundredths, inches(hundredths)) }
}

impl Lay {
    pub(super) fn first() -> Lay {
        Lay {
            left: Length::ZERO,
            right: crate::read::RIGHT,
            first: Length::ZERO,
            tabs: None,
            alignment: Alignment::Left,
            spacing: 1,
            height: HIGH,
        }
    }
}

impl Out {
    pub(super) fn new(kind: Kind) -> Out {
        Out {
            kind,
            bytes: Vec::new(),
            look: Look::first(),
            lay: Lay::first(),
            has_alignment: false,
            underlines_spaces: false,
            has_set: false,
            sheet: Sheet::first(),
        }
    }

    pub(super) fn command(&mut self, line: &str) {
        self.bytes.extend(line.bytes());
        self.bytes.extend(b"\r\n");
    }

    /// Writes the commands for a paragraph that stands like this.
    fn commands(&mut self, lay: &Lay) {
        let last = std::mem::replace(&mut self.lay, lay.clone());
        if last.left != lay.left {
            self.command(&format!(".lm {}", inches(lay.left)));
        }
        if last.right != lay.right {
            self.command(&format!(".rm {}", inches(lay.right)));
        }
        if last.first != lay.first || last.left != lay.left {
            self.command(&format!(".pm {}", inches(lay.first)));
        }
        if last.tabs != lay.tabs {
            let plain = crate::read::plain_tabs();
            let stops = lay.tabs.as_ref().unwrap_or(&plain);
            let stop = |stop: &TabStop| {
                let sign = if stop.kind == TabKind::Decimal { "#" } else { "" };
                format!(" {sign}{}", inches(stop.position))
            };
            let line: String = stops.iter().map(stop).collect();
            self.command(&format!(".tb{}", if line.is_empty() { " 0" } else { &line }));
        }
        if !std::mem::replace(&mut self.has_alignment, true) || last.alignment != lay.alignment {
            let was_centered = last.alignment == Alignment::Center;
            let is_centered = lay.alignment == Alignment::Center;
            if was_centered && !is_centered {
                self.command(".oc off");
            }
            self.command(if lay.alignment == Alignment::Justify { ".oj on" } else { ".oj off" });
            if is_centered {
                self.command(".oc on");
            }
        }
        if last.spacing != lay.spacing {
            self.command(&format!(".ls {}", lay.spacing));
        }
        if last.height != lay.height {
            self.command(&format!(".lh {}", high(lay.height).1));
        }
    }
}

/// The line that is being written.
#[derive(Default)]
struct Line {
    bytes: Vec<u8>,
    /// Whether anything in it can be seen.
    has_text: bool,
    /// How far it goes, in 1/1800 inch.
    end: i64,
    /// Where it can be broken, and how far it goes up to there.
    broken: Option<(usize, i64)>,
    /// The last letter was a space, or a hyphen after a letter.
    can_break: bool,
    last: u8,
}

impl<'a> Writer<'a> {
    /// Counts what paragraphs do not have in WordStar.
    pub(super) fn count_paras(&mut self, props: &ParaProps) {
        let is_length = |length: Option<Length>| length.is_some_and(|length| length != Length::ZERO);
        let has = [
            is_length(props.above),
            is_length(props.below),
            props.keep_together == Some(true),
            props.keep_with_next == Some(true),
            props.outline_level.is_some_and(|level| level > 0),
            props.right_to_left == Some(true),
        ];
        for _ in has.into_iter().filter(|&has| has) {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
    }

    /// How a paragraph stands whose lines end at `edge` if it does not say otherwise.
    pub(super) fn lay(&mut self, props: &ParaProps, edge: Length, pieces: &[Piece], kind: Kind) -> Lay {
        let alignment = props.alignment.unwrap_or_default();
        let is_set = matches!(alignment, Alignment::Center | Alignment::Right);
        let [left, right, by] =
            [props.left, props.right, props.first_line].map(|length| round(length.unwrap_or_default()));
        // Without commands nothing says where the middle would be otherwise.
        let is_moved = is_set && kind != Kind::Main && left != Length::ZERO;
        let left = if is_moved { Length::ZERO } else { left };
        let is_out =
            is_moved || left < Length::ZERO || left + by < Length::ZERO || is_set && by != Length::ZERO;
        let left = left.clamp(Length::ZERO, MOST - LEAST);
        let first = if is_set { left } else { (left + by).clamp(Length::ZERO, MOST - LEAST) };
        // Only commands say where lines end, and notes have none.
        let place = if kind == Kind::Main { edge - right } else { edge };
        let end = place.clamp(left.max(first) + LEAST, MOST);
        let is_same = if kind == Kind::Main { end == place } else { right == Length::ZERO };
        if is_out || !is_same {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        let (spacing, height) = self.spacing(props.line_spacing.unwrap_or_default());
        let has_tabs = pieces.iter().any(|piece| matches!(piece, Piece::Tab(_)));
        let tabs = self.tabs(props, has_tabs, [first, end], is_set);
        Lay { left, right: end, first, tabs, alignment, spacing, height }
    }

    fn spacing(&mut self, spacing: LineSpacing) -> (u8, Length) {
        let (lines, height, is_exact) = match spacing {
            LineSpacing::Multiple(lines) => {
                let whole = lines.in_parts(1);
                if Lines::new(whole, 1) == lines && (1..=9).contains(&whole) {
                    (whole as u8, HIGH, true)
                } else {
                    (1, HIGH.scaled(lines.in_parts(240).into(), 240), false)
                }
            }
            LineSpacing::AtLeast(height) => (1, height.max(HIGH), height <= HIGH),
            LineSpacing::Exactly(height) => (1, height, true),
        };
        let fits = high(height).0.clamp(HIGH.scaled(1, 8), HIGH.scaled(30, 1));
        if !is_exact || fits != height {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        (lines, fits)
    }

    /// The tab stops of a paragraph. WordStar has those where text starts and those for decimal points; text in the middle and along the
    /// right edge has tabs of its own there and nowhere else.
    fn tabs(
        &mut self,
        props: &ParaProps,
        has_tabs: bool,
        [first, end]: [Length; 2],
        is_set: bool,
    ) -> Option<Vec<TabStop>> {
        let mut stops: Vec<TabStop> = Vec::new();
        let middle = (round(props.left.unwrap_or_default()) + end).scaled(1, 2);
        for stop in props.tabs.iter().flatten() {
            let stop = TabStop { position: round(stop.position), ..*stop };
            let kind = match stop.kind {
                TabKind::Center if !is_set && is_near(stop.position, middle) => TabKind::Center,
                TabKind::Right if !is_set && is_near(stop.position, end) => TabKind::Right,
                TabKind::Center => TabKind::Left,
                TabKind::Right => TabKind::Decimal,
                TabKind::Bar => {
                    self.lose(What::ParagraphFormat, How::Dropped);
                    continue;
                }
                kind => kind,
            };
            let has_leader =
                !matches!(stop.leader, TabLeader::None | TabLeader::MiddleDots | TabLeader::ThickLine);
            if kind != stop.kind || stop.leader != TabLeader::None && !(has_leader && kind == TabKind::Left) {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            if stop.position <= Length::ZERO || stops.len() >= MOST_TABS {
                self.lose(What::ParagraphFormat, How::Dropped);
                continue;
            }
            stops.push(TabStop { kind, ..stop });
        }
        stops.sort_by_key(|stop| stop.position);
        stops.dedup_by_key(|stop| stop.position);
        let each = round(self.document.default_tab.unwrap_or(EACH_TAB));
        if stops.is_empty() && each == EACH_TAB || !has_tabs && stops.is_empty() {
            return None;
        }
        // Those that a document has everywhere are after the last of its own.
        if has_tabs && each != EACH_TAB && each > Length::ZERO {
            let last = stops.last().map_or(first, |stop| stop.position.max(first));
            let from = last.smallest() / each.smallest() + 1;
            let more = (from..).map(|n| each.scaled(n, 1)).take_while(|&at| at < end);
            let room = MOST_TABS.saturating_sub(stops.len()).min(16);
            stops.extend(more.take(room).map(|position| TabStop { position, ..TabStop::default() }));
        }
        (stops != crate::read::plain_tabs()).then_some(stops)
    }

    /// Writes the pieces of a paragraph, whose end looks like `mark`.
    pub(super) fn pieces(
        &mut self,
        pieces: Vec<Piece>,
        lay: Lay,
        mark: Look,
        out: &mut Out,
    ) -> Result<(), Error> {
        if out.kind == Kind::Main {
            self.underline(&pieces, mark, out);
            let stops = lay.tabs.iter().flatten();
            let plain: Vec<TabStop> = stops
                .filter(|stop| matches!(stop.kind, TabKind::Left | TabKind::Decimal))
                .map(|stop| TabStop { leader: TabLeader::None, ..*stop })
                .collect();
            let tabs = lay.tabs.as_ref().map(|_| plain).filter(|tabs| *tabs != crate::read::plain_tabs());
            out.commands(&Lay { tabs, ..lay.clone() });
        }
        self.budget.memory(size_of::<Lay>() + 256)?;
        let mut lines =
            Writing { lay: &lay, page: self.page, is_first: true, has_text: false, line: Line::default() };
        lines.start();
        let mut pieces = pieces.into_iter().peekable();
        while let Some(piece) = pieces.next() {
            match piece {
                Piece::Text(letters, look) => {
                    self.budget.memory(4 * letters.len() + 64)?;
                    self.budget.work(4 * letters.len())?;
                    letters.into_iter().for_each(|letter| lines.letter(letter, look, out));
                }
                Piece::Tab(look) => {
                    self.budget.memory(64)?;
                    let after = match pieces.peek() {
                        Some(Piece::Text(letters, look)) => (&letters[..], *look),
                        _ => (&[][..], look),
                    };
                    lines.tab(look, after, out);
                }
                Piece::Note(kind, data, look) => {
                    self.budget.memory(2 * data.len() + 64)?;
                    lines.sequence(kind, &data, look, out);
                }
                Piece::PageNumber(look) => lines.sign(b"#", look, out),
                Piece::Line => {
                    lines.end(false, out);
                    lines.is_first = false;
                    if out.kind == Kind::Main {
                        let now = Lay { first: out.lay.left, ..out.lay.clone() };
                        out.commands(&now);
                    }
                    lines.start();
                }
                Piece::Break(to) => {
                    if lines.has_text {
                        lines.end(true, out);
                    }
                    out.command(if to == Break::Page { ".pa" } else { ".cb" });
                    lines.is_first &= !lines.has_text;
                    lines.start();
                }
            }
        }
        if !lines.has_text && lay.alignment == Alignment::Right {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        lines.finish(mark, out);
        Ok(())
    }

    /// Says whether the spaces of underlined text are too.
    fn underline(&mut self, pieces: &[Piece], mark: Look, out: &mut Out) {
        let looks = pieces.iter().filter_map(Piece::look).chain([mark]).filter(|look| look.is_underlined());
        let mut kinds = looks.map(|look| look.underlines_spaces);
        let Some(first) = kinds.next() else { return };
        if kinds.any(|other| other != first) {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        if std::mem::replace(&mut out.underlines_spaces, first) != first {
            out.command(if first { ".ul on" } else { ".ul off" });
        }
    }
}

/// A paragraph that is being written.
struct Writing<'l> {
    lay: &'l Lay,
    page: u16,
    /// Whether the line is its first, and whether it has any text yet.
    is_first: bool,
    has_text: bool,
    line: Line,
}

fn across(length: Length) -> i64 {
    length.in_units(ACROSS)
}

/// The sequence of a tab from one place to another.
fn put_tab(from: i64, to: i64, letter: u8, out: &mut Vec<u8>) {
    let to = to.clamp(0, 0xffff);
    let size = (to - from).clamp(0, 0xffff);
    let mut data = [size as u16, to as u16].map(u16::to_le_bytes).concat();
    data.extend([letter, (size / 180).min(255) as u8]);
    put_sequence(9, &data, out);
}

impl Writing<'_> {
    fn margin(&self) -> i64 {
        across(if self.is_first { self.lay.first } else { self.lay.left })
    }

    fn start(&mut self) {
        self.line = Line { end: self.margin(), ..Line::default() };
    }

    /// Before something that is no space: the line can be broken here if there was one, and has it in its look.
    fn before(&mut self, look: Look, out: &mut Out) {
        if std::mem::take(&mut self.line.can_break) {
            self.line.broken = Some((self.line.bytes.len(), self.line.end));
        }
        out.change(look, self.page, &mut self.line.bytes);
        (self.has_text, self.line.has_text) = (true, true);
    }

    /// Goes on for so long; what does not fit on the line comes on the next one.
    fn go(&mut self, wide: i64, out: &mut Out) {
        if out.kind != Kind::Band
            && self.line.end + wide > across(self.lay.right)
            && let Some((at, end)) = self.line.broken.take()
        {
            let rest = self.line.bytes.split_off(at);
            let long = self.line.end - end;
            self.line.end = end;
            self.end(true, out);
            self.is_first = false;
            self.start();
            self.line.end += long;
            (self.line.bytes, self.line.has_text) = (rest, true);
        }
        self.line.end += wide;
    }

    fn letter(&mut self, letter: Letter, look: Look, out: &mut Out) {
        let is_space = letter == Letter::Plain(b' ');
        if is_space {
            let can_break = self.line.can_break;
            self.line.can_break = false;
            self.before(look, out);
            self.line.can_break = can_break;
            self.line.end += look.width(letter);
        } else {
            self.before(look, out);
            self.go(look.width(letter), out);
        }
        let bytes = &mut self.line.bytes;
        match letter {
            // In a header these mean something.
            Letter::Plain(sign @ (b'#' | b'\\')) if out.kind == Kind::Band => bytes.extend([b'\\', sign]),
            letter => put_letter(letter, bytes),
        }
        let last = if let Letter::Plain(byte) = letter { byte } else { 0 };
        self.line.can_break = is_space || last == b'-' && self.line.last.is_ascii_alphanumeric();
        self.line.last = last;
    }

    /// Writes a sequence that shows as a letter or two.
    fn sequence(&mut self, kind: u8, data: &[u8], look: Look, out: &mut Out) {
        self.before(look, out);
        self.go(look.width(Letter::Plain(b'1')), out);
        put_sequence(kind, data, &mut self.line.bytes);
        self.line.last = 0;
    }

    fn sign(&mut self, sign: &[u8], look: Look, out: &mut Out) {
        self.before(look, out);
        self.go(look.width(Letter::Plain(b'1')), out);
        self.line.bytes.extend(sign);
        self.line.last = 0;
    }

    /// Writes a tab to the next stop, before these letters.
    fn tab(&mut self, look: Look, (after, look_after): (&[Letter], Look), out: &mut Out) {
        self.before(look, out);
        // Nothing before a tab goes to another line any more.
        (self.line.broken, self.line.last) = (None, 0);
        let from = self.line.end;
        let plain;
        let stops = match &self.lay.tabs {
            Some(stops) => stops,
            None => {
                plain = crate::read::plain_tabs();
                &plain
            }
        };
        let next = stops.iter().find(|stop| across(stop.position) > from);
        let left = across(self.lay.left);
        let edge =
            Some(left).filter(|&left| from < left && next.is_none_or(|next| across(next.position) > left));
        let wide = |letters: &[Letter]| letters.iter().map(|&letter| look_after.width(letter)).sum::<i64>();
        let (to, letter) = match (edge, next) {
            (Some(left), _) => (left, b' '),
            (None, Some(stop)) => {
                let at = across(stop.position);
                match stop.kind {
                    TabKind::Center => ((at - wide(after) / 2).max(from), b'!'),
                    TabKind::Right => ((at - wide(after)).max(from), b']'),
                    TabKind::Decimal => {
                        let is_whole = |letter: &&Letter| matches!(letter, Letter::Plain(byte) if fonts::is_whole(*byte));
                        // A number that looks otherwise is not found when this is read.
                        let most = if look_after == look { fonts::MOST_WHOLE } else { 0 };
                        let whole = after.iter().take(most).take_while(is_whole).count();
                        ((at - wide(&after[..whole])).max(from), b'#')
                    }
                    _ => (at, leader(stop.leader)),
                }
            }
            (None, None) => {
                let each = across(EACH_TAB);
                let last = stops.last().map_or(0, |stop| across(stop.position)).max(from);
                // The last place of all is that of the last stop that fits in a word.
                (((last / each + 1) * each).min(0xffff / each * each), b' ')
            }
        };
        put_tab(from, to, letter, &mut self.line.bytes);
        self.line.end = to;
    }

    /// Writes the line, with what stands before it.
    fn put(&mut self, out: &mut Out) {
        let line = std::mem::take(&mut self.line);
        let margin = self.margin();
        let (right, wide) = (across(self.lay.right), line.end - margin);
        let is_main = out.kind == Kind::Main;
        let (to, letter) = match self.lay.alignment {
            Alignment::Center if is_main => ((margin + right - wide) / 2, 0xa0),
            Alignment::Center => ((margin + right - wide) / 2, b'!'),
            Alignment::Right => (right - wide, b']'),
            _ => (margin, 0xa0),
        };
        let to = to.max(margin);
        let has_tab =
            line.has_text && (to > 0 || letter != 0xa0) && (out.kind != Kind::Band || letter != 0xa0);
        if has_tab {
            put_tab(0, to, letter, &mut out.bytes);
        }
        // A line that starts with a dot would be a command.
        if !has_tab && out.kind != Kind::Band && line.bytes.first() == Some(&b'.') {
            put_letter(Letter::Extended(b'.'), &mut out.bytes);
            out.bytes.extend(&line.bytes[1..]);
        } else {
            out.bytes.extend(&line.bytes);
        }
    }

    /// Ends the line, and the paragraph if that is no soft end.
    fn end(&mut self, is_soft: bool, out: &mut Out) {
        self.put(out);
        if out.kind == Kind::Band {
            return;
        }
        let between = if out.kind == Kind::Main { self.lay.spacing.max(1) - 1 } else { 0 };
        for _ in 0..between + u8::from(is_soft) {
            out.bytes.extend([0x8d, b'\n']);
        }
        if !is_soft {
            out.bytes.extend(b"\r\n");
        }
    }

    fn finish(&mut self, mark: Look, out: &mut Out) {
        out.change(mark, self.page, &mut self.line.bytes);
        self.end(false, out);
    }
}

fn leader(leader: TabLeader) -> u8 {
    match leader {
        TabLeader::None => b' ',
        TabLeader::Hyphens => b'-',
        TabLeader::Line => b'_',
        TabLeader::Equals => b'=',
        _ => b'.',
    }
}
