//! Paragraphs: indents, tab stops and tabs.

use super::held::{MOST_STOPS, ONE, Stop};
use super::inlines::Piece;
use super::*;

/// The numbers of what lines stand along.
pub(super) fn alignment(alignment: Alignment) -> u8 {
    match alignment {
        Alignment::Left => 0,
        Alignment::Justify => 1,
        Alignment::Center => 2,
        Alignment::Right => 3,
    }
}

/// The kind of a tab stop that is only a line.
const BAR: u8 = 4;
/// How narrow a line can become.
const LEAST_LINE: i32 = 300;

/// From line to line: in 65536ths of a line, how high a line is, and how high at least; 0 for as high as its letters are.
pub(super) fn spacing(props: &ParaProps) -> [u32; 3] {
    match props.line_spacing.unwrap_or_default() {
        LineSpacing::Multiple(lines) => [lines.in_parts(ONE).clamp(1, 100 * ONE), 0, 0],
        LineSpacing::Exactly(height) => [ONE, held::word(units(height).max(1)).into(), 0],
        LineSpacing::AtLeast(least) => [ONE, 0, held::word(units(least)).into()],
    }
}

/// How high a line with this font is, about, if codes say so much.
pub(super) fn line_height(face: &Face, height: u16) -> i32 {
    if height > 0 { height.into() } else { i32::from(face.size) * 7 / 18 }
}

/// The room between paragraphs as WordPerfect has it: in 65536ths of a line that is so high, and with the line itself.
///
/// The second number is room that does not go by the line, which versions 6 and 7 do not know. So it is only for lines that are too
/// low to count in.
pub(super) fn below(gap: i32, line: i32) -> (u32, i32) {
    if gap / 20 >= line {
        return (ONE, gap);
    }
    let (gap, line) = (i64::from(gap.max(0)), i64::from(line.max(1)));
    (ONE + (gap * i64::from(ONE) + line / 2).div_euclid(line) as u32, 0)
}

/// How a paragraph stands. Places are from the left edge of the text.
struct Shape {
    left: i32,
    /// From the right edge to the left.
    right: i32,
    /// Where its first line starts, from its left edge on.
    first: i32,
    alignment: u8,
    spacing: u32,
    height: [u16; 2],
    no_lone_lines: bool,
    is_hyphenated: bool,
    is_right_to_left: bool,
    around: [u16; 2],
    /// All places that tabs go to between the edges of the text, and their kinds.
    stops: Vec<Stop>,
}

/// What of a paragraph a line is that is written as one for itself.
#[derive(Clone, Copy)]
struct Part {
    is_first: bool,
    /// The room above it, if what is before it has none below it.
    above: i32,
    /// The room below it.
    gap: i32,
    /// The code that keeps paragraphs on one page starts before it, or ends after it.
    starts_block: bool,
    ends_block: bool,
}

impl<'a> Writer<'a> {
    /// The blocks of a text one after another.
    pub(super) fn blocks(&mut self, blocks: &'a [Block]) -> Result<(), Error> {
        self.enter()?;
        for (i, block) in blocks.iter().enumerate() {
            self.budget.work(1)?;
            let next = blocks.get(i + 1).or(self.beyond.filter(|_| self.out.is_main()));
            match block {
                Block::Paragraph(p) => self.paragraph(p, next)?,
                Block::Table(table) => self.kept_table(table, next)?,
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// Writes a table, on one page with what is before or after it if its paragraphs say so.
    fn kept_table(&mut self, table: &'a Table, next: Option<&Block>) -> Result<(), Error> {
        if !self.out.is_main() {
            return self.table(table);
        }
        let is_kept =
            |row: Option<&Row>| row.and_then(|row| row.cells.first()).is_some_and(|c| self.is_kept(c));
        let goes_on = is_kept(table.rows.last()) && next.is_some_and(|next| !self.starts_page(next));
        self.out.starts_block = is_kept(table.rows.first()) && !self.out.is_held;
        self.out.goes_on = goes_on;
        self.table(table)?;
        self.out.starts_block = false;
        if self.out.is_held && !goes_on {
            self.out.is_held = false;
            if self.out.end.is_some() {
                self.out.ends_block = true;
            } else {
                self.out.end_block();
            }
        }
        Ok(())
    }

    /// Whether a block is on another page than what is before it.
    fn starts_page(&self, block: &Block) -> bool {
        matches!(block, Block::Paragraph(p) if self.said(p, |props| props.page_break_before) == Some(true))
    }

    /// Whether a cell is on one page with what comes after it, as its first paragraph says.
    pub(super) fn is_kept(&self, cell: &Cell) -> bool {
        let first = cell.blocks.first();
        matches!(first, Some(Block::Paragraph(p)) if self.said(p, |props| props.keep_with_next) == Some(true))
    }

    /// Starts what is on one page before a table.
    pub(super) fn start_kept(&mut self) {
        if std::mem::take(&mut self.out.starts_block) {
            self.out.is_held = true;
            self.out.start_block();
        }
    }

    /// Writes a text that stands by itself, and says whether there is something in it.
    pub(super) fn story(&mut self, kind: Kind, blocks: &'a [Block]) -> Result<(Vec<u8>, bool), Error> {
        self.apart(kind, self.page_frame(), |writer| writer.blocks(blocks))
    }

    /// Writes something that stands by itself between these edges, and says whether there is something in it.
    pub(super) fn apart(
        &mut self,
        kind: Kind,
        frame: Frame,
        write: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<(Vec<u8>, bool), Error> {
        self.enter()?;
        let around = std::mem::replace(&mut self.out, Out::new(kind, self.first.clone(), frame));
        let after = std::mem::take(&mut self.after);
        self.start_text();
        write(self)?;
        // Notes of notes.
        while !self.after.is_empty() {
            for blocks in std::mem::take(&mut self.after) {
                self.blocks(blocks)?;
            }
        }
        self.out.attributes_off(0);
        self.after = after;
        let own = std::mem::replace(&mut self.out, around);
        self.budget.memory(own.text.len())?;
        self.depth -= 1;
        Ok((own.text, own.shows))
    }

    /// What is said of a paragraph, by itself, its style or the document.
    pub(super) fn said<T: Copy>(&self, p: &Paragraph, get: fn(&ParaProps) -> Option<T>) -> Option<T> {
        let of_style = p.style.and_then(|id| self.full.get(id.0 as usize)).map(|full| &full.1);
        [Some(&p.props), of_style, Some(&self.document.default_paras)].into_iter().flatten().find_map(get)
    }

    /// How paragraphs like this one stand along the edges.
    pub(super) fn alignment_of(&self, p: &Paragraph) -> u8 {
        alignment(self.said(p, |props| props.alignment).unwrap_or_default())
    }

    /// Whether the room above a block goes below what is before it. At the top of a page it does not.
    fn goes_below(&self, next: &Block) -> bool {
        let Block::Paragraph(p) = next else { return false };
        let is_break = matches!(p.inlines.first(), Some(Inline { kind: InlineKind::Break(_), .. }));
        !(self.out.is_main() && (self.starts_page(next) || is_break && p.typed_label().is_empty()))
    }

    /// The room between a paragraph and what comes after it.
    pub(super) fn gap(&self, p: &Paragraph, next: Option<&Block>) -> i32 {
        let below = self.said(p, |props| props.below).unwrap_or_default();
        let next = next.filter(|next| self.goes_below(next));
        let Some(Block::Paragraph(next)) = next else { return units(below).max(0) };
        let is_joined = |p: &Paragraph| self.said(p, |props| props.none_between_same) == Some(true);
        if p.style == next.style && is_joined(p) && is_joined(next) {
            return 0;
        }
        let above = self.said(next, |props| props.above).unwrap_or_default();
        let (below, above) = (units(below).max(0), units(above).max(0));
        if self.document.shared_room { below.max(above) } else { below + above }
    }

    fn paragraph(&mut self, p: &'a Paragraph, next: Option<&Block>) -> Result<(), Error> {
        if p.own.iter().any(|own| own.format != crate::NAME) {
            self.lose(What::Own, How::Dropped);
        }
        let of_style = p.style.and_then(|id| self.full.get(id.0 as usize)).map(|full| &full.1);
        let props = match of_style {
            Some(of_style) => p.props.over(of_style),
            None => p.props.clone(),
        };
        let props = props.over(&self.document.default_paras);
        self.budget.memory(props.tabs.as_ref().map_or(0, |tabs| size_of_val(&tabs[..])))?;
        if props.outline_level.is_some_and(|level| level > 0) {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        let is_main = self.out.is_main();
        if props.page_break_before == Some(true) && is_main {
            let is_there = self.out.end == Some(End::Page) || self.out.end.is_none() && self.out.is_fresh;
            if !is_there {
                self.end_with(End::Page);
            }
        }
        let has_room = std::mem::take(&mut self.out.has_room);
        let above = if has_room { 0 } else { units(props.above.unwrap_or_default()).max(0) };
        let mut gap = self.gap(p, next);
        if next.is_none() && !self.out.is_main() && gap > 0 {
            // Only a hard return has room below it, and the last line of a cell or a header has none.
            self.lose(What::ParagraphFormat, How::Dropped);
            gap = 0;
        }
        let mut pieces = Vec::new();
        self.is_label = true;
        self.inlines(p.typed_label(), p.style, &mut pieces)?;
        self.is_label = false;
        self.inlines(&p.inlines, p.style, &mut pieces)?;
        let mark = self.mark(p);
        let shape = self.shape(&props);

        let with_next = props.keep_with_next == Some(true) && is_main;
        let goes_on = with_next && next.is_some_and(|next| !self.starts_page(next));
        let is_kept = goes_on || props.keep_together == Some(true) && is_main;
        let part = Part {
            is_first: true,
            above,
            gap,
            starts_block: is_kept && !self.out.is_held,
            ends_block: is_main && (is_kept || self.out.is_held) && !goes_on,
        };
        self.parts(pieces, &shape, &mark, part)?;
        if is_main {
            self.out.is_held = goes_on;
        }
        self.paragraph += 1;
        if self.out.kind == Kind::Main && !self.after.is_empty() {
            for blocks in std::mem::take(&mut self.after) {
                self.blocks(blocks)?;
            }
        }
        self.out.has_room = next.is_some_and(|next| self.goes_below(next));
        Ok(())
    }

    /// Writes the pieces of a paragraph, parted where a page or a column ends in it: that ends a paragraph in WordPerfect.
    fn parts(
        &mut self,
        pieces: Vec<Piece>,
        shape: &Shape,
        mark: &Rc<Dress>,
        whole: Part,
    ) -> Result<(), Error> {
        let mut part = Part { gap: 0, ends_block: false, ..whole };
        let mut line = Vec::new();
        let count = pieces.len();
        for (i, piece) in pieces.into_iter().enumerate() {
            let end = match piece {
                Piece::Break(Break::Column) if self.out.has_columns => End::Column,
                Piece::Break(_) => End::Page,
                piece => {
                    line.push(piece);
                    continue;
                }
            };
            // A break at the start is one before the paragraph.
            if i > 0 {
                if !line.is_empty() {
                    let after =
                        line.iter().rev().find_map(Piece::dress).cloned().unwrap_or_else(|| mark.clone());
                    self.line(std::mem::take(&mut line), shape, &after, part)?;
                    part = Part { is_first: false, above: 0, starts_block: false, ..part };
                }
                if i + 1 < count {
                    self.lose(What::ParagraphFormat, How::Approximated);
                }
            }
            self.end_with(end);
        }
        self.line(line, shape, mark, Part { gap: whole.gap, ends_block: whole.ends_block, ..part })
    }

    /// Works out how a paragraph stands.
    fn shape(&mut self, props: &ParaProps) -> Shape {
        let frame = self.out.frame;
        let width = frame.width();
        let mut left = units(props.left.unwrap_or_default());
        let mut right = units(props.right.unwrap_or_default());
        let mut first = units(props.first_line.unwrap_or_default());
        let alignment = alignment(props.alignment.unwrap_or_default());
        // The paper is where lines can be.
        let (most_left, most_right) = (frame.edges[0].max(0), (self.paper - frame.edges[1]).max(0));
        let was = (left, right, first);
        left = left.clamp(-most_left, (width - LEAST_LINE).max(0));
        right = right.clamp(-most_right, (width - left - LEAST_LINE).max(0));
        first = first.clamp(-most_left - left, (width - right - left - LEAST_LINE).max(0));
        if (left, right, first) != was {
            self.lose(What::ParagraphFormat, How::Approximated);
        }

        let mut stops: Vec<Stop> = Vec::new();
        for tab in props.tabs.iter().flatten() {
            let place = units(tab.position);
            let (kind, is_so) = held::stop_of(tab.kind, tab.leader);
            if place <= 0 {
                // One before all lines says nothing, and there always is a plain one at the edge.
                if place > left + first.min(0) && (place, kind) != (0, 0) {
                    self.lose(What::ParagraphFormat, How::Dropped);
                }
                continue;
            }
            if !is_so {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            // One outside the paper is of no use here, and neither is one outside a cell.
            if place <= width + if frame.is_fixed { 0 } else { most_right } {
                stops.push((place, kind));
            }
        }
        stops.sort_by_key(|stop| stop.0);
        stops.dedup_by_key(|stop| stop.0);
        let own = stops.len();
        let apart = self.default_tab();
        if apart > 0 {
            let last = stops.last().map_or(0, |stop| stop.0);
            let next = (last / apart + 1) * apart;
            // One is at the left edge.
            let count = (MOST_STOPS - 1).saturating_sub(stops.len());
            stops.extend((0..count as i32).map(|n| (next + n * apart, 0)).take_while(|stop| stop.0 <= width));
        }
        // The text after a first line that starts further to the left goes to where the others start.
        let hang = Some(left).filter(|&left| first < 0 && left > 0);
        let place = hang.and_then(|left| stops.binary_search_by_key(&left, |stop| stop.0).err());
        stops.truncate(MOST_STOPS - usize::from(place.is_some()));
        if stops.len() < own {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        if let Some(at) = place {
            stops.insert(at.min(stops.len()), (left, 0));
        }
        let [spacing, height, least] = spacing(props);
        Shape {
            left,
            right,
            first,
            alignment,
            spacing,
            height: [height as u16, least as u16],
            no_lone_lines: props.widow_control == Some(true),
            is_hyphenated: props.hyphenation == Some(true),
            is_right_to_left: props.right_to_left == Some(true),
            around: [
                props.borders.as_ref().map_or(0, |borders| self.border_packet(borders)),
                props.background.map_or(0, |color| self.fill_packet(color)),
            ],
            stops,
        }
    }

    /// Something of the text starts here.
    pub(super) fn start_block(&mut self) {
        // Two lines without anything are something too.
        self.out.shows |= self.out.end.is_some();
        self.out.flush();
        if self.out.is_main() {
            if !self.starts_section
                && let Some(layout) = self.later.take()
            {
                self.put_layout(layout);
            }
            self.starts_section = false;
        }
        if std::mem::take(&mut self.out.is_fresh) && self.out.after == After::Columns {
            // The page is what it comes after.
            self.out.after = After::Line;
        }
        (self.out.is_empty_line, self.out.is_after_table) = (false, false);
    }

    /// Puts the codes for how a paragraph stands that starts with this font.
    fn stand(&mut self, shape: &Shape, first: i32, gap: i32, face: &Face) {
        let frame = self.out.frame;
        let now = &self.out.now.ruler;
        // Those beyond the text do not matter.
        let to = shape.stops.last().map_or(0, |stop| stop.0).max(frame.width());
        let ruler = if now.within(to).eq(shape.stops.iter().copied()) {
            now.clone()
        } else {
            Rc::new(Ruler(shape.stops.clone()))
        };
        let to = Held {
            margins: if frame.is_fixed {
                self.out.now.margins
            } else {
                [frame.edges[0], self.paper - frame.edges[1]]
            },
            indents: [shape.left, shape.right],
            first_line: first,
            alignment: shape.alignment,
            spacing: shape.spacing,
            height: shape.height,
            below: below(gap, line_height(face, shape.height[0])),
            no_lone_lines: shape.no_lone_lines,
            is_hyphenated: shape.is_hyphenated,
            is_right_to_left: shape.is_right_to_left,
            ruler,
            around: shape.around,
            ..self.out.now.clone()
        };
        self.out.stand(to);
    }

    /// Writes a paragraph of WordPerfect's, that looks like this at its end.
    fn line(&mut self, pieces: Vec<Piece>, shape: &Shape, mark: &Rc<Dress>, part: Part) -> Result<(), Error> {
        self.start_block();
        self.out.is_empty_line = pieces.is_empty();
        self.out.shows |= !pieces.is_empty() || shape.around != [0; 2];
        self.budget.memory(1024 + 16 * pieces.len())?;
        if part.starts_block {
            self.out.start_block();
        }
        let first = pieces.iter().find_map(Piece::dress).unwrap_or(mark).clone();
        self.stand(shape, if part.is_first { shape.first } else { 0 }, part.gap, &first.face);
        if part.above > 0 {
            let [low, high] = held::signed(part.above);
            // So much further down than it would be.
            put(0xd4, 0x05, &[], &[0, low, high], &[], &mut self.out.text);
        }
        self.out.wear(&first);

        // Where the text is, in thousandths of 1/1200 inch from the left edge.
        let line = i64::from(self.out.frame.width() - shape.right - shape.left).max(1) * 1000;
        let left = i64::from(shape.left) * 1000;
        let wrapped = |x: i64| if x > left + line { left + (x - left) % line } else { x };
        let mut x = left + if part.is_first { i64::from(shape.first) * 1000 } else { 0 };
        // What tab the text comes after, if it does not start there: it ends with a code. And the room before the tab's stop that
        // text can have which ends there, or has its middle there.
        let (mut tab, mut room) = (None, 0);
        for piece in pieces {
            let Some(dress) = piece.dress() else { continue };
            self.out.wear(dress);
            match piece {
                Piece::Text { bytes, wide, .. } => {
                    self.budget.memory(bytes.len())?;
                    let before = match tab {
                        None => 0,
                        Some(1) => wide / 2,
                        _ => wide,
                    };
                    let before = before.min(room);
                    room -= before;
                    x += wide - before;
                    self.out.text.extend(bytes);
                }
                Piece::Tab(_) => {
                    self.end_tab(&mut tab);
                    x = wrapped(x);
                    let from = (x + 999).div_euclid(1000) as i32;
                    let stop = shape.stops.iter().find(|stop| stop.0 > from && stop.1 & 15 != BAR).copied();
                    self.tab(stop);
                    if let Some((to, kind)) = stop {
                        (room, x) = (i64::from(to - from) * 1000, i64::from(to) * 1000);
                        tab = Some(kind & 3).filter(|&kind| kind != 0);
                    }
                }
                Piece::Line(_) => {
                    self.end_tab(&mut tab);
                    x = left;
                    /// All that WordPerfect worked out itself, of which there is nothing; and that the paragraph goes on.
                    const IN_PARAGRAPH: [u8; 4] = [1, 0, 0x20, 0x8d];
                    put(0xd0, 0x14, &[], &IN_PARAGRAPH, &[], &mut self.out.text);
                }
                Piece::Break(_) => {}
            }
        }
        self.end_tab(&mut tab);
        self.out.wear(mark);
        self.out.ends_block = part.ends_block;
        self.out.end = Some(End::Line);
        Ok(())
    }

    /// Ends the text that a tab put to the left of its stop.
    fn end_tab(&mut self, tab: &mut Option<u8>) {
        if tab.take().is_some() {
            self.out.text.push(0x88);
        }
    }

    /// Puts a tab that goes to this stop, or as far as WordPerfect finds.
    fn tab(&mut self, stop: Option<Stop>) {
        let edge = self.out.frame.edges[0];
        let (to, kind) = stop.unwrap_or((0, 0));
        let at = held::word((edge + to).max(1)).to_le_bytes();
        // It changes with the tab stops, of which the kind is there too.
        let which = [0x11, 0x51, 0x91, 0xd1][usize::from(kind & 3)] | if kind & 0x10 != 0 { 2 } else { 0 };
        // Where the text after it starts. Of the other kinds the last word is the stop.
        let rest = match (stop, kind & 3) {
            (None, _) => Vec::new(),
            (_, 0) => at.to_vec(),
            _ => [at, at, [0; 2], at].concat(),
        };
        put(0xe0, which, &[], &[], &rest, &mut self.out.text);
    }
}
