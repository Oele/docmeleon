//! Paragraphs: margins, indents, tab stops and tabs.

use super::inlines::Piece;
use super::*;
use crate::codes::codes;

/// The numbers of what lines stand along.
pub(super) fn alignment(alignment: Alignment) -> u8 {
    match alignment {
        Alignment::Left => 0,
        Alignment::Justify => 1,
        Alignment::Center => 2,
        Alignment::Right => 3,
    }
}

/// So many codes for an indent a paragraph starts with at most. With more, codes change the margins.
const MOST_INDENTS: usize = 8;
/// How narrow a line can become.
const LEAST_LINE: i32 = 300;

/// How a paragraph stands. Places are from the left edge of the text.
struct Shape {
    left: i32,
    /// From the right edge to the left.
    right: i32,
    /// Where its first line starts.
    start: i32,
    /// It has codes for an indent, and margins stay as they are.
    is_indented: bool,
    alignment: u8,
    spacing: u16,
    height: u16,
    no_lone_lines: bool,
    /// All places that tabs go to between the edges of the text, and their kinds.
    stops: Vec<(i32, u8)>,
}

/// What of a paragraph a line is that is written as one for itself.
#[derive(Clone, Copy)]
struct Part {
    is_first: bool,
    /// The room above it, if what is before it has none below it.
    above: i32,
    /// What the end of it adds below.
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
                self.out.put(&Code::Fixed(0xc5, &[1, 0, 0]));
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
            self.out.put(&Code::Fixed(0xc5, &[0, 0, 0]));
        }
    }

    /// A text that stands by itself, and how high it is.
    pub(super) fn story(
        &mut self,
        kind: Kind,
        blocks: &'a [Block],
        frame: Frame,
    ) -> Result<(Vec<u8>, i32), Error> {
        self.apart(kind, frame, |writer| {
            writer.blocks(blocks)?;
            // Notes of notes.
            while !writer.after.is_empty() {
                for blocks in std::mem::take(&mut writer.after) {
                    writer.blocks(blocks)?;
                }
            }
            Ok(())
        })
    }

    /// Writes something into a text of its own.
    pub(super) fn apart(
        &mut self,
        kind: Kind,
        frame: Frame,
        write: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<(Vec<u8>, i32), Error> {
        self.enter()?;
        let mut own = Out::new(kind, self.first.clone(), frame);
        // WordPerfect gives some of these texts a font of their own.
        own.now.put_face(&self.first.face, &mut own.text);
        let around = std::mem::replace(&mut self.out, own);
        let after = std::mem::take(&mut self.after);
        write(self)?;
        self.out.attributes_off(0);
        // What is still to come after a text comes after the one around it.
        let own_after = std::mem::replace(&mut self.after, after);
        self.after.extend(own_after);
        let own = std::mem::replace(&mut self.out, around);
        self.budget.memory(own.text.len())?;
        self.depth -= 1;
        Ok((own.text, own.height))
    }

    /// What is said of a paragraph, by itself, its style or the document.
    fn said<T: Copy>(&self, p: &Paragraph, get: fn(&ParaProps) -> Option<T>) -> Option<T> {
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
    fn gap(&self, p: &Paragraph, next: Option<&Block>) -> i32 {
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

    /// From line to line: in 256ths of a line, and how high a line is, or 0 for as high as its letters are, which are at most so
    /// high.
    pub(super) fn spacing(&mut self, props: &ParaProps, letters: i32) -> (u16, u16) {
        match props.line_spacing.unwrap_or_default() {
            LineSpacing::Multiple(lines) => (lines.in_parts(256).clamp(1, 0xffff) as u16, 0),
            LineSpacing::Exactly(height) => (256, held::word(units(height).max(1))),
            LineSpacing::AtLeast(height) if units(height) <= letters => (256, 0),
            LineSpacing::AtLeast(height) => {
                self.lose(What::ParagraphFormat, How::Approximated);
                (256, held::word(units(height)))
            }
        }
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
        if props.right_to_left == Some(true) {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        if props.outline_level.is_some_and(|level| level > 0) {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        let is_main = self.out.is_main();
        if props.page_break_before == Some(true) && is_main {
            let is_there = self.out.end == Some(End::Page) || self.out.end.is_none() && self.out.is_fresh;
            if !is_there {
                self.out.end_with(End::Page);
            }
        }
        let has_room = std::mem::take(&mut self.out.has_room);
        let above = if has_room { 0 } else { units(props.above.unwrap_or_default()).clamp(0, 0x7fff) };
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
        let rule = self.rule(&props, pieces.is_empty());
        let props = if rule.is_some() {
            // It says itself where it is.
            ParaProps { left: None, right: None, first_line: None, ..props }
        } else {
            props
        };
        if let Some(code) = rule {
            pieces.push(Piece::Text { bytes: code, dress: mark.clone(), wide: 0, height: 0 });
        }
        let letters = pieces.iter().filter_map(Piece::dress).chain([&mark]).map(|dress| dress.face.height());
        let shape = self.shape(&props, letters.max().unwrap_or(0));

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

    /// WordPerfect has no lines around paragraphs. But one below a paragraph without text can be drawn: this gives the code.
    fn rule(&mut self, props: &ParaProps, is_empty: bool) -> Option<Vec<u8>> {
        let borders = props.borders.unwrap_or_default();
        let has_fill = !matches!(props.background, None | Some(Color::Auto));
        let Sides { top, right, bottom, left } = borders.sides;
        let look = bottom.filter(|_| is_empty && !has_fill && [top, right, left] == [None; 3]);
        let [indent, less] = [props.left, props.right].map(|side| units(side.unwrap_or_default()));
        let edges = self.out.frame.edges;
        let [from, to] = [(edges[0] + indent).max(0), (edges[1] - less).min(self.paper)];
        let Some(look) = look.filter(|_| from < to) else {
            if has_fill || (Borders { room: Sides::default(), ..borders }) != Borders::default() {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
            return None;
        };
        let [red, green, blue] = match look.color {
            Color::Auto => [0; 3],
            Color::Rgb(rgb) => rgb.to_bytes().map(u32::from),
        };
        if look.kind != BorderKind::Single || red != green || green != blue {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        let light = (30 * red + 59 * green + 11 * blue) / 100;
        // From margin to margin, or at a place.
        let along = if (indent, less) == (0, 0) { 3 } else { 4 };
        let mut data = vec![0, 0, 0, along];
        for n in [to - from, units(look.width).max(1), from, 0] {
            data.extend(held::word(n).to_le_bytes());
        }
        data.resize(32, 0);
        data.push((100 - (light * 100 + 127) / 255) as u8);
        data.resize(40, 0);
        // As large as it is.
        data.extend([100, 0, 100, 0]);
        data.resize(117, 0);
        let mut code = Vec::new();
        put(&Code::Group(0xda, 5, &data), &mut code);
        Some(code)
    }

    /// Writes the pieces of a paragraph, parted where a line, a page or a column ends in it: WordPerfect has only one kind of
    /// hard return.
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
                Piece::Line => End::Line,
                Piece::Break(Break::Page) => End::Page,
                Piece::Break(Break::Column) if self.out.has_columns => End::Column,
                Piece::Break(Break::Column) => End::Page,
                piece => {
                    line.push(piece);
                    continue;
                }
            };
            // A break at the start is one before the paragraph.
            if i > 0 || end == End::Line {
                if !line.is_empty() || end == End::Line {
                    let after =
                        line.iter().rev().find_map(Piece::dress).cloned().unwrap_or_else(|| mark.clone());
                    self.line(std::mem::take(&mut line), shape, &after, part)?;
                    part = Part { is_first: false, above: 0, starts_block: false, ..part };
                }
                if i + 1 < count || end == End::Line {
                    self.lose(What::ParagraphFormat, How::Approximated);
                }
            }
            if end != End::Line {
                self.out.end_with(end);
            }
        }
        self.line(line, shape, mark, Part { gap: whole.gap, ends_block: whole.ends_block, ..part })
    }

    /// Works out how a paragraph with letters so high stands.
    fn shape(&mut self, props: &ParaProps, letters: i32) -> Shape {
        let frame = self.out.frame;
        let width = frame.width();
        let mut left = units(props.left.unwrap_or_default());
        let mut right = units(props.right.unwrap_or_default());
        let mut first = units(props.first_line.unwrap_or_default());
        let alignment = alignment(props.alignment.unwrap_or_default());
        // The paper is where lines can be, or the column.
        let (most_left, most_right) =
            if frame.is_fixed { (0, 0) } else { (frame.edges[0], self.paper - frame.edges[1]) };
        let was = (left, right, first);
        left = left.clamp(-most_left, (width - LEAST_LINE).max(0));
        right = right.clamp(-most_right, (width - left - LEAST_LINE).max(0));
        first = first.clamp(-most_left - left, (width - right - left - LEAST_LINE).max(0));
        // A line in the middle or at the right does not start anywhere.
        if alignment > 1 && first != 0 {
            first = 0;
        }
        if (left, right, first) != was {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        let start = left + first;

        let mut stops: Vec<(i32, u8)> = Vec::new();
        for tab in props.tabs.iter().flatten() {
            let place = units(tab.position);
            let Some(kind) = held::number_of(tab.kind).filter(|_| place > 0) else {
                self.lose(What::ParagraphFormat, How::Dropped);
                continue;
            };
            let has_dots = tab.leader != TabLeader::None;
            if has_dots && tab.leader != TabLeader::Dots {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            // One outside the paper is of no use here.
            if place <= width + most_right {
                stops.push((place, kind | if has_dots { 4 } else { 0 }));
            }
        }
        stops.sort_by_key(|stop| stop.0);
        stops.dedup_by_key(|stop| stop.0);
        let own = stops.len();
        let apart = self.default_tab();
        if apart > 0 {
            let last = stops.last().map_or(0, |stop| stop.0);
            let next = (last / apart + 1) * apart;
            // Two are at the left edge, or before it.
            let count = (held::MOST_STOPS - 2).saturating_sub(stops.len());
            stops.extend((0..count as i32).map(|n| (next + n * apart, 0)).take_while(|stop| stop.0 <= width));
        }
        let is_stop = |stops: &[(i32, u8)], place: i32| stops.binary_search_by_key(&place, |stop| stop.0);
        // How many codes for an indent bring the text to its edge, if they can.
        let can = left > 0 && (right == 0 || right == left);
        let count = is_stop(&stops, left).map_or(usize::MAX, |at| at + 1);
        let is_indented = can && (frame.is_fixed || count <= MOST_INDENTS);
        if frame.is_fixed && !can && right != 0 {
            self.lose(What::ParagraphFormat, How::Dropped);
            right = 0;
        }
        let is_indented = is_indented || frame.is_fixed && left > 0;
        // A tab stop is where the codes go to.
        let mut also = Vec::new();
        if start != left {
            also.extend([left, start]);
        } else if is_indented {
            also.push(left);
        }
        also.retain(|&place| place > 0 && is_stop(&stops, place).is_err());
        stops.truncate(held::MOST_STOPS - also.len());
        if stops.len() < own {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        for place in also {
            if let Err(at) = is_stop(&stops, place) {
                stops.insert(at, (place, 0));
            }
        }
        let (spacing, height) = self.spacing(props, letters);
        Shape {
            left,
            right,
            start,
            is_indented,
            alignment,
            spacing,
            height,
            no_lone_lines: props.widow_control == Some(true),
            stops,
        }
    }

    /// Something of the text starts here.
    pub(super) fn start_block(&mut self) {
        self.out.flush();
        if self.out.is_main() {
            if !self.starts_section
                && let Some(layout) = self.later.take()
            {
                self.put_layout(layout);
            }
            self.starts_section = false;
        }
        (self.out.is_fresh, self.out.is_empty_line) = (false, false);
    }

    /// Puts the codes for how a paragraph stands.
    fn stand(&mut self, shape: &Shape, gap: i32) {
        let frame = self.out.frame;
        let edges = frame.edges;
        let mut margins =
            if frame.is_fixed { self.first_margins() } else { [edges[0], self.paper - edges[1]] };
        let mut left = edges[0];
        if !frame.is_fixed && !shape.is_indented {
            margins = [margins[0] + shape.left, margins[1] + shape.right];
            left = margins[0];
        }
        let now = &self.out.now.ruler;
        let stops = shape.stops.iter().map(|&(place, kind)| (edges[0] + place, kind));
        let to = stops.clone().next_back().map_or(edges[1], |stop| stop.0.max(edges[1]));
        let is_so = now.within(left, edges[0] + 1, to).eq(stops.clone());
        // A line that hangs out starts at a stop as well.
        let start = edges[0] + shape.start;
        let is_so = is_so && (shape.start == shape.left || now.within(left, start, start).next().is_some());
        let ruler = if is_so {
            now.clone()
        } else {
            let mut places = Vec::with_capacity(held::MOST_STOPS);
            if shape.start < 0 {
                places.push((start, 0));
            }
            places.push((edges[0], 0));
            // If all are taken, those of the text come first.
            places.truncate(held::MOST_STOPS - shape.stops.len());
            places.extend(stops);
            // In a column or a cell they go along with its edge.
            Rc::new(Ruler { stops: places, margin: frame.is_fixed.then_some(edges[0]) })
        };
        let to = Held {
            margins,
            alignment: shape.alignment,
            spacing: shape.spacing,
            height: shape.height,
            leading: held::word(gap),
            no_lone_lines: shape.no_lone_lines,
            ruler,
            ..self.out.now.clone()
        };
        self.out.stand(to);
    }

    /// The margins of the pages, which hold around columns and tables.
    pub(super) fn first_margins(&self) -> [i32; 2] {
        if self.out.kind == Kind::Box {
            self.out.now.margins
        } else {
            [self.page[0], self.paper - self.page[1]]
        }
    }

    /// Writes a line of WordPerfect's, that ends with a hard return and looks like this at its end.
    fn line(&mut self, pieces: Vec<Piece>, shape: &Shape, mark: &Rc<Dress>, part: Part) -> Result<(), Error> {
        self.start_block();
        self.out.is_empty_line = pieces.is_empty();
        self.budget.memory(1024 + 16 * pieces.len())?;
        if part.starts_block {
            self.out.put(&Code::Fixed(0xc5, &[0, 0, 0]));
        }
        self.stand(shape, part.gap);
        if part.above > 0 {
            // So much further down than it would be. Before that is where it was, which WordPerfect works out itself.
            let [low, high] = held::word(part.above).to_le_bytes();
            self.out.put(&Code::Group(0xd3, 6, &[0, 0, 0, low, high]));
        }
        let start = if part.is_first { shape.start } else { shape.left };
        let first = pieces.iter().find_map(Piece::dress).unwrap_or(mark);
        if first.attributes & looks::UNDERLINES != 0 && (shape.is_indented || start != shape.left) {
            // An indent would be underlined as well.
            let attributes = first.attributes & !looks::UNDERLINES;
            self.out.wear(&Dress { attributes, ..(**first).clone() });
        } else {
            self.out.wear(first);
        }
        self.indents(shape, start);
        self.out.wear(first);

        // Where the text is, in thousandths of 1/1200 inch from the left edge.
        let line = i64::from(self.out.frame.width() - shape.right - shape.left).max(1) * 1000;
        let left = i64::from(shape.left) * 1000;
        let wrapped = |x: i64| if x > left + line { left + (x - left) % line } else { x };
        let mut x = i64::from(start) * 1000;
        let (mut picture, mut letters) = (0, mark.face.height());
        let mut all = i64::from((start - shape.left).max(0)) * 1000;
        // What tab the text comes after, if it does not start there: it ends with a code.
        let mut tab = None;
        // The room before the tab's stop that text can have which ends there, or has its middle there.
        let mut room = 0;
        // Where the last tab has the place that its text starts at.
        let mut at = 0;
        for piece in pieces {
            let Some(dress) = piece.dress().cloned() else { continue };
            self.out.wear(&dress);
            letters = letters.max(dress.face.height());
            match piece {
                Piece::Text { bytes, wide, height, .. } => {
                    self.budget.work(bytes.len())?;
                    self.budget.memory(bytes.len())?;
                    // The decimal point ends what is right of its place.
                    let point = if tab == Some(3) {
                        codes(&bytes).find_map(|(at, code)| point(at, code))
                    } else {
                        None
                    };
                    let before = match (tab, point) {
                        (None, _) => 0,
                        (Some(1), _) => wide / 2,
                        (_, None) => wide,
                        (_, Some(point)) => {
                            let wide = |&byte: &u8| dress.face.wide(byte.into(), dress.is_bold());
                            let letters = codes(&bytes[..point]).map(|(_, code)| match code {
                                Code::Letters(letters) => letters.iter().map(wide).sum(),
                                _ => wide(&b'n'),
                            });
                            letters.sum()
                        }
                    }
                    .min(room);
                    room -= before;
                    if before > 0 {
                        let start = [self.out.text[at], self.out.text[at + 1]];
                        let start = u16::from_le_bytes(start).saturating_sub((before / 1000) as u16);
                        self.out.text[at..at + 2].copy_from_slice(&start.to_le_bytes());
                    }
                    x += wide - before;
                    all += wide - before;
                    picture = picture.max(height);
                    let (before, after) = bytes.split_at(point.unwrap_or(0));
                    self.out.text.extend(before);
                    if point.is_some() {
                        self.out.text.push(0x83);
                        tab = None;
                    }
                    self.out.text.extend(after);
                }
                Piece::Tab(_) => {
                    if tab.take().is_some() {
                        self.out.text.push(0x83);
                    }
                    x = wrapped(x);
                    let from = (x + 999).div_euclid(1000) as i32;
                    let stop = shape.stops.iter().find(|stop| stop.0 > from).copied();
                    let (to, kind) = stop.unwrap_or((0, 0));
                    self.tab(stop.map(|_| to), kind);
                    at = self.out.text.len() - 7;
                    all = all.max(i64::from(to - shape.left) * 1000);
                    if stop.is_some() {
                        (room, x) = (i64::from(to - from) * 1000, i64::from(to) * 1000);
                    }
                    if kind & 3 != 0 {
                        tab = Some(kind & 3);
                    }
                }
                Piece::Line | Piece::Break(_) => {}
            }
        }
        if tab.is_some() {
            self.out.text.push(0x83);
        }
        self.out.wear(mark);
        if shape.is_indented {
            // Between what the text stood, and the zone in which words are parted.
            let [from, to] = self.out.frame.edges;
            let edges = [to - shape.right, from + shape.left].map(held::word).map(u16::to_le_bytes);
            self.out.put(&Code::Fixed(0xc6, &edges.concat()));
        }
        self.out.ends_block = part.ends_block;
        self.out.end = Some(End::Line);
        let height = match shape.height {
            0 => letters.max(picture) * i32::from(shape.spacing) / 256,
            height => height.into(),
        };
        let lines = (all / line + i64::from(all % line > 0 || all == 0)).min(100_000) as i32;
        self.out.height = self
            .out
            .height
            .saturating_add(lines.saturating_mul(height).saturating_add(part.gap + part.above));
        Ok(())
    }

    /// Puts the codes that bring the text to where the paragraph starts.
    fn indents(&mut self, shape: &Shape, start: i32) {
        let edge = self.out.frame.edges[0];
        let at = |place: i32| held::word((edge + place).max(1));
        let is_before = |stop: &&(i32, u8)| stop.0 < shape.left;
        let mut from = 0;
        if shape.is_indented {
            let before = shape.stops.iter().take_while(is_before).map(|stop| stop.0);
            for to in before.chain([shape.left]) {
                let both = u8::from(shape.right > 0);
                let words = [held::word(to - from), at(to), at(to), 0].map(u16::to_le_bytes).concat();
                put(&Code::Fixed(0xc2, &[&[both], &words[..]].concat()), &mut self.out.text);
                from = to;
            }
        }
        if start < shape.left {
            // Back over each stop.
            let back = shape.stops.iter().rev().map(|stop| stop.0);
            let edge_is_between = start < 0 && shape.left > 0;
            let back = back.filter(|&place| start < place && place < shape.left);
            for to in back.chain(edge_is_between.then_some(0)).chain([start]) {
                let words = [at(to), at(to), 0].map(u16::to_le_bytes).concat();
                put(&Code::Fixed(0xc1, &[&[0x80], &words[..]].concat()), &mut self.out.text);
            }
        } else if start > shape.left {
            // The first line starts further to the right only by a tab.
            self.lose(What::ParagraphFormat, How::Approximated);
            let stops: Vec<i32> = shape.stops.iter().map(|stop| stop.0).collect();
            for to in stops.into_iter().filter(|&place| shape.left < place && place <= start) {
                self.tab(Some(to), 0);
            }
        }
    }

    /// Puts a tab that goes to a stop of this kind, or as far as WordPerfect finds.
    fn tab(&mut self, to: Option<i32>, kind: u8) {
        let edge = self.out.frame.edges[0];
        let how = [0, 0xc8, 0x48, 0x40][usize::from(kind & 3)];
        // It changes with the tab stops, and tabs in cells are marked.
        let flags = how | 2 | if self.out.in_cell { 4 } else { 0 } | if kind & 4 != 0 { 0x10 } else { 0 };
        // Where the text after it starts, and the stop.
        let to = to.map_or(0, |to| held::word((edge + to).max(1)));
        let words = [to, to, 0];
        let data = [&[flags], &words.map(u16::to_le_bytes).concat()[..]].concat();
        put(&Code::Fixed(0xc1, &data), &mut self.out.text);
    }
}

/// Where the decimal point is in a code that is so far in a text.
fn point(at: usize, code: Code<'_>) -> Option<usize> {
    let Code::Letters(letters) = code else { return None };
    Some(at + letters.iter().position(|letter| matches!(letter, b'.' | b','))?)
}
