//! From a MacWrite file to a document.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place as Where, Unit, What};
use docmeleon_packing::{charset, mac_font as fonts};
use docmeleon_text::{
    Block, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Lines, Own, Page,
    ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Position, Section, Sides, TabKind,
    TabStop, Underline,
};

use crate::file::{
    Alignment, Content, File, Item, Look, Parts, Picture as Placed, Place, Ruler, STYLE_BOLD, Text, Window,
};
use crate::place::{self, Put};
use crate::record::{ORIGIN, Paper};

/// The key of the print record among what is MacWrite's own.
pub(crate) const RECORD: &str = "print record";

/// Text is not less wide than this, or the ruler is damaged.
const LEAST_WIDTH: Length = Length::points(36);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let mut losses = Losses::new();
    for _ in 0..parts.damaged {
        losses.add(What::Damage, How::Dropped, Where::Document);
    }
    let paper = Paper::of(&parts.record).unwrap_or_else(|| {
        losses.add(What::Section, How::Replaced, Where::Document);
        Paper::unknown()
    });
    if paper.is_scaled {
        losses.add(What::Section, How::Approximated, Where::Document);
    }
    let mut reader = Reader {
        across: paper.across,
        page: paper.page,
        plain: first_look(),
        last: Default::default(),
        document: Document::default(),
        losses,
        budget,
        paragraph: 0,
    };
    reader.document(&parts)?;
    Ok((reader.document, reader.losses))
}

struct Reader {
    /// The printer's dots.
    across: Unit,
    page: Page,
    /// The size and the font that most of the text has.
    plain: Look,
    /// The look of the last letter, and what it says beyond that.
    last: (Look, CharProps),
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
}

/// What holds where the reader is in a window.
struct State {
    ruler: Ruler,
    look: Look,
    /// The last paragraph is not at its end: its text had no carriage return.
    is_open: bool,
}

/// A character of a text, or something that is put in.
#[derive(Clone, Copy)]
enum Letter {
    Byte(u8),
    /// The page number, the date or the time.
    Icon(usize),
}

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn document(&mut self, parts: &Parts<'_>) -> Result<(), Error> {
        self.plain(parts)?;
        self.document.default_chars = CharProps {
            font: Some(fonts::name(self.plain.font).unwrap_or("Geneva").into()),
            size: Some(Length::points(self.plain.size.into())),
            ..CharProps::default()
        };
        self.margins(&parts.main)?;
        let mut section = Section { page: self.page, ..Section::default() };
        section.first_page = u32::try_from(parts.first_page).ok().filter(|&n| n != 1);
        // MacWrite keeps the text of a header that was taken out, but shows and prints it nowhere.
        if parts.has_header {
            section.headers.other = Some(self.window(&parts.header, false)?);
        }
        if parts.has_footer {
            section.footers.other = Some(self.window(&parts.footer, false)?);
        }
        section.first_page_differs = parts.title_page && (parts.has_header || parts.has_footer);
        section.blocks = self.window(&parts.main, true)?;
        if Paper::of(&parts.record).is_some() {
            let data = Arc::from(&parts.record[..]);
            section.own.push(Own { format: crate::NAME, key: RECORD, data });
        }
        self.document.sections.push(section);
        Ok(())
    }

    /// Finds the size and the font that most of the main text has.
    fn plain(&mut self, parts: &Parts<'_>) -> Result<(), Error> {
        let mut counts: HashMap<(u8, u16), usize> = HashMap::new();
        let mut look = first_look();
        for item in &parts.main.items {
            let Content::Text(text) = &item.content else { continue };
            self.budget.work(text.looks.len() + 1)?;
            let mut from = 0;
            for next in &text.looks {
                let to = usize::from(next.from).clamp(from, text.text.len());
                *counts.entry((look.size, look.font)).or_default() += to - from;
                (look, from) = (known(*next), to);
            }
            *counts.entry((look.size, look.font)).or_default() += text.text.len() - from;
        }
        let most = counts.iter().max_by_key(|&(&key, &count)| (count, std::cmp::Reverse(key)));
        let &(size, font) = most.map_or(&(12, fonts::GENEVA), |most| most.0);
        self.plain = Look { size, font, ..first_look() };
        Ok(())
    }

    /// Takes the page's margins from the ruler that most of the text has: then most of it has no indents.
    fn margins(&mut self, window: &Window<'_>) -> Result<(), Error> {
        // In the order that they come in: the first of those with as much text counts.
        let mut counts: Vec<([Length; 2], usize)> = Vec::new();
        let mut places: HashMap<[Length; 2], usize> = HashMap::new();
        let mut edges = self.edges(&self.first_ruler());
        for item in &window.items {
            self.budget.work(1)?;
            match &item.content {
                Content::Ruler(ruler) => edges = self.edges(ruler),
                Content::Text(text) => {
                    let Some(edges) = edges else { continue };
                    let at = *places.entry(edges).or_insert_with(|| {
                        counts.push((edges, 0));
                        counts.len() - 1
                    });
                    counts[at].1 += text.text.len() + 1;
                }
                _ => {}
            }
        }
        if let Some(([left, right], _)) = counts.iter().rev().max_by_key(|(_, count)| *count) {
            self.page.margins.left = *left;
            self.page.margins.right = self.page.width - *right;
        }
        Ok(())
    }

    /// The edges of a ruler's text from the paper's left edge, if there is room for text between them.
    fn edges(&self, ruler: &Ruler) -> Option<[Length; 2]> {
        let edges = [self.across_page(ruler.left), self.across_page(ruler.right)];
        (edges[1] - edges[0] >= LEAST_WIDTH).then_some(edges)
    }

    /// The ruler that holds until a window has its own: an eighth of an inch from both sides of six inches.
    fn first_ruler(&self) -> Ruler {
        let dots = |eighths: i64| Length::points(9 * eighths).in_units(self.across) as i16;
        Ruler { left: dots(1), first: dots(1), right: dots(48), ..Ruler::default() }
    }

    /// Where a place of a ruler is from the paper's left edge. Nothing is outside the paper.
    fn across_page(&self, dots: i16) -> Length {
        (ORIGIN + Length::new(dots.into(), self.across)).clamp(Length::ZERO, self.page.width)
    }

    /// The paragraphs of a window. Only the main text has pages.
    fn window(&mut self, window: &Window<'_>, is_main: bool) -> Result<Vec<Block>, Error> {
        let mut state = State { ruler: self.first_ruler(), look: first_look(), is_open: false };
        let mut out: Vec<Paragraph> = Vec::new();
        let mut new_page = false;
        let icons = if is_main { Vec::new() } else { icons(window) };
        for (number, item) in window.items.iter().enumerate() {
            self.budget.work(1)?;
            let from = out.len();
            let was_open = std::mem::take(&mut state.is_open);
            match &item.content {
                Content::Ruler(ruler) => state.ruler = ruler.clone(),
                Content::PageBreak => {
                    // What comes next starts the page: only one with nothing on it needs a paragraph.
                    if is_main && (new_page || out.is_empty()) {
                        let empty = self.empty(&state);
                        self.push(empty, &mut out)?;
                    }
                }
                Content::Picture(picture) => {
                    let paragraph = self.picture(picture, &state)?;
                    self.push(paragraph, &mut out)?;
                }
                Content::Text(text) => {
                    // MacWrite starts a line with each: an empty one after a text without a carriage return stays.
                    state.is_open = was_open && !matches!(text.text[..], [] | [b'\r']);
                    let icons =
                        icons.iter().filter(|(of, ..)| *of == number).map(|&(_, icon, at)| (icon, at));
                    self.text(text, icons.collect(), item.top, &mut state, &mut out)?;
                }
            }
            if let (true, Some(first)) = (new_page, out.get_mut(from)) {
                first.props.page_break_before = Some(true);
                new_page = false;
            }
            new_page |= is_main && item.content == Content::PageBreak;
        }
        if new_page || out.is_empty() {
            let mut empty = self.empty(&state);
            empty.props.page_break_before = new_page.then_some(true);
            self.push(empty, &mut out)?;
        }
        Ok(out.into_iter().map(Block::Paragraph).collect())
    }

    fn push(&mut self, paragraph: Paragraph, out: &mut Vec<Paragraph>) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>())?;
        self.paragraph += 1;
        out.push(paragraph);
        Ok(())
    }

    fn empty(&self, state: &State) -> Paragraph {
        let props = self.paras(&state.ruler, state.ruler.alignment);
        Paragraph { props, mark: self.chars(state.look), ..Paragraph::default() }
    }

    fn paras(&self, ruler: &Ruler, alignment: Alignment) -> ParaProps {
        use docmeleon_text::Alignment as Is;
        let said = |length: Length| Some(length).filter(|&length| length != Length::ZERO);
        let margins = &self.page.margins;
        let text = [margins.left, self.page.width - margins.right];
        let edges = self.edges(ruler);
        let [left, right] = edges.unwrap_or(text);
        let first = edges.map_or(left, |_| self.across_page(ruler.first));
        let mut tabs: Vec<TabStop> = Vec::new();
        for &tab in &ruler.tabs {
            let position =
                self.across_page(i16::try_from(tab.unsigned_abs()).unwrap_or(i16::MAX)) - margins.left;
            let kind = if tab < 0 { TabKind::Decimal } else { TabKind::Left };
            if tabs.iter().all(|other| other.position != position) {
                tabs.push(TabStop { position, kind, ..TabStop::default() });
            }
        }
        tabs.sort_by_key(|tab| tab.position);
        ParaProps {
            alignment: match alignment {
                Alignment::Left => None,
                Alignment::Center => Some(Is::Center),
                Alignment::Right => Some(Is::Right),
                Alignment::Justify => Some(Is::Justify),
            },
            left: said(left - margins.left),
            right: said(self.page.width - margins.right - right),
            first_line: said(first - left),
            line_spacing: match (ruler.spacing, ruler.six_lines) {
                (n @ 0..=2, true) => Some(LineSpacing::Exactly(Length::points(12 + 6 * i64::from(n)))),
                (n @ 1..=2, false) => Some(LineSpacing::Multiple(Lines::new(2 + u32::from(n), 2))),
                // MacWrite's rulers have no others.
                _ => None,
            },
            tabs: Some(tabs).filter(|tabs| !tabs.is_empty()),
            ..ParaProps::default()
        }
    }

    /// What a look says beyond the one that most of the text has.
    fn chars(&self, look: Look) -> CharProps {
        let on = |bit: u8| (look.style & bit != 0).then_some(true);
        CharProps {
            font: (look.font != self.plain.font).then(|| fonts::name(look.font).unwrap_or("Geneva").into()),
            size: (look.size != self.plain.size).then(|| Length::points(look.size.into())),
            bold: on(STYLE_BOLD),
            italic: on(2),
            underline: on(4).map(|_| Underline::Single),
            outline: on(8),
            shadow: on(16),
            position: on(64).map(|_| Position::Sub).or(on(32).map(|_| Position::Super)),
            ..CharProps::default()
        }
    }

    /// Adds the paragraphs of a text: one, unless there are carriage returns before its end.
    fn text(
        &mut self,
        text: &Text,
        icons: Vec<(usize, [i32; 2])>,
        top: i16,
        state: &mut State,
        out: &mut Vec<Paragraph>,
    ) -> Result<(), Error> {
        self.budget.work(text.text.len() + text.looks.len())?;
        let goes_on = std::mem::take(&mut state.is_open);
        state.is_open = !text.text.is_empty() && !text.text.ends_with(b"\r");
        let alignment = text.alignment.unwrap_or(state.ruler.alignment);
        let body = text.text.strip_suffix(b"\r").unwrap_or(&text.text);
        let start = state.look;
        let look_at = |at: usize| {
            let count = text.looks.partition_point(|look| usize::from(look.from) <= at);
            count.checked_sub(1).map_or(start, |last| known(text.looks[last]))
        };
        let mut props = self.paras(&state.ruler, alignment);
        let puts = self.puts(body, &icons, top, state, alignment, text, look_at)?;
        for tab in puts.iter().filter_map(|(_, put)| put.tab) {
            let place =
                |dots: i32| self.across_page(dots.clamp(0, i16::MAX.into()) as i16) - self.page.margins.left;
            let (from, position) = (place(tab.from), place(tab.to));
            let tabs = props.tabs.get_or_insert_default();
            // No other stop is on the way.
            tabs.retain(|other| other.position <= from || other.position > position);
            // Text without a decimal point ends at a decimal tab, and MacWrite has no right ones.
            let kind = if tab.is_end { TabKind::Decimal } else { TabKind::Left };
            tabs.push(TabStop { position, kind, ..TabStop::default() });
            tabs.sort_by_key(|tab| tab.position);
        }
        let mut last = match out.pop_if(|_| goes_on) {
            Some(open) => open,
            None => Paragraph { props: props.clone(), ..Paragraph::default() },
        };
        let mut puts = puts.iter().peekable();
        let mut looks = text.looks.iter().peekable();
        let mut at = 0;
        loop {
            while let Some(next) = looks.next_if(|look| usize::from(look.from) <= at) {
                state.look = known(*next);
                if fonts::name(next.font).is_none() {
                    self.lose(What::Font, How::Replaced);
                }
            }
            let mut instead_of = 0;
            while let Some((icon, put)) = puts.next_if(|(_, put)| put.at <= at) {
                let space = |on: bool| on.then_some(Letter::Byte(b' '));
                let tabs = put.tab.map(|_| Letter::Byte(b'\t')).into_iter();
                let letters =
                    tabs.chain(space(put.space[0])).chain([Letter::Icon(*icon)]).chain(space(put.space[1]));
                for letter in letters {
                    self.letter(letter, state.look, &mut last)?;
                }
                instead_of += put.instead_of;
            }
            if instead_of > 0 {
                at += instead_of;
                continue;
            }
            let Some(&byte) = body.get(at) else { break };
            if byte == b'\r' {
                last.mark = self.chars(state.look);
                let next = Paragraph { props: props.clone(), ..Paragraph::default() };
                self.budget.memory(props.tabs.as_ref().map_or(0, |tabs| size_of_val(&tabs[..])))?;
                self.push(std::mem::replace(&mut last, next), out)?;
            } else {
                self.letter(Letter::Byte(byte), state.look, &mut last)?;
            }
            at += 1;
        }
        // Those of characters that are not there.
        looks.for_each(|look| state.look = known(*look));
        last.mark = self.chars(state.look);
        if goes_on && at == 0 {
            out.push(last)
        } else {
            self.push(last, out)?
        }
        Ok(())
    }

    fn letter(&mut self, letter: Letter, look: Look, to: &mut Paragraph) -> Result<(), Error> {
        if self.last.0 != look {
            self.last = (look, self.chars(look));
        }
        let byte = match letter {
            Letter::Icon(icon) => {
                let kind = [FieldKind::PageNumber, FieldKind::Date, FieldKind::Time][icon].clone();
                return self.inline(InlineKind::Field(Field { kind, result: Vec::new() }), to);
            }
            Letter::Byte(b'\t') => return self.inline(InlineKind::Tab, to),
            Letter::Byte(byte) => byte,
        };
        let sign = usize::from(byte).checked_sub(0x11).and_then(|at| fonts::CHICAGO_SIGNS.get(at));
        let c = match sign.filter(|_| look.font == fonts::CHICAGO) {
            Some(&sign) => sign,
            None if byte.is_ascii_control() => {
                self.lose(What::Character, How::Dropped);
                return Ok(());
            }
            // Codes that only the font can show.
            None if byte != b' ' && fonts::has_signs(look.font) => {
                char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN)
            }
            None => charset::old_mac_roman(byte),
        };
        if let Some(Inline { props, kind: InlineKind::Text(text), .. }) = to.inlines.last_mut()
            && *props == self.last.1
        {
            text.push(c);
            return Ok(());
        }
        self.inline(InlineKind::Text(c.to_string()), to)
    }

    /// Adds something with the look of [`Reader::last`].
    fn inline(&mut self, kind: InlineKind, to: &mut Paragraph) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        to.inlines.push(Inline { props: self.last.1.clone(), ..Inline::new(kind) });
        Ok(())
    }

    /// Where the icons of a text come in it, in that order.
    #[expect(clippy::too_many_arguments, reason = "all of it is what holds for one text")]
    fn puts(
        &mut self,
        body: &[u8],
        icons: &[(usize, [i32; 2])],
        top: i16,
        state: &State,
        alignment: Alignment,
        text: &Text,
        look_at: impl Fn(usize) -> Look,
    ) -> Result<Vec<(usize, Put)>, Error> {
        if icons.is_empty() {
            return Ok(Vec::new());
        }
        self.budget.work(body.len().saturating_mul(16))?;
        self.budget.memory(8 * body.len())?;
        let ruler = &state.ruler;
        let places = place::places(body, &look_at, ruler, alignment);
        let height = i32::from(text.lines.first().copied().unwrap_or(0)).max(1);
        let one_line = text.lines.len() < 2;
        let mut puts: Vec<(usize, Put)> = Vec::new();
        let mut from = 0;
        for &(icon, [down, across]) in icons {
            let line = if one_line { 0 } else { line_of(down - i32::from(top), height) };
            let across =
                across + line * (i32::from(ruler.right) - i32::from(ruler.left)).max(place::LEAST_WIDE);
            let look = look_at(body.len());
            let put = place::put(icon, across, from, body, &places, ruler, &look);
            from = across + place::icon_width(icon, &look);
            puts.push((icon, put));
        }
        puts.sort_by_key(|(_, put)| put.at);
        // Two do not take the place of the same spaces.
        for k in 1..puts.len() {
            let end = puts[k - 1].1.at + puts[k - 1].1.instead_of;
            let put = &mut puts[k].1;
            let over = end.saturating_sub(put.at).min(put.instead_of);
            put.instead_of -= over;
            put.at = put.at.max(end);
        }
        Ok(puts)
    }

    fn picture(&mut self, placed: &Placed<'_>, state: &State) -> Result<Paragraph, Error> {
        let mut paragraph = self.empty(state);
        let [top, left, bottom, right] = placed.frame.map(i32::from);
        let (width, height) = (right - left, bottom - top);
        if width <= 0 || height <= 0 || placed.data.is_empty() {
            self.lose(What::Picture, How::Dropped);
            return Ok(paragraph);
        }
        // It stands where it is in the window, wherever the ruler would put it.
        let ruler = &state.ruler;
        let at_ruler = starts(ruler, ruler.alignment, width);
        if (left - at_ruler).abs() > 2 {
            let at = self.across_page(left.clamp(i16::MIN.into(), i16::MAX.into()) as i16)
                - self.page.margins.left;
            paragraph.props.left = Some(at).filter(|&at| at != Length::ZERO);
            (paragraph.props.first_line, paragraph.props.alignment) = (None, None);
        }
        self.budget.memory(placed.data.len() + size_of::<Picture>() + size_of::<Inline>())?;
        let picture = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Pict, data: Arc::from(&placed.data[..]) });
        // As with letters, a dot is a point.
        let [width, height] = [width, height].map(|n| Some(Length::points(n.into())));
        let kind = InlineKind::Picture(PlacedPicture {
            picture,
            width,
            height,
            crop: Sides::default(),
            description: None,
        });
        paragraph.inlines.push(Inline { props: paragraph.mark.clone(), ..Inline::new(kind) });
        Ok(paragraph)
    }
}

/// Where something so wide starts that is on a line by itself.
pub(crate) fn starts(ruler: &Ruler, alignment: Alignment, width: i32) -> i32 {
    let (left, right) = (i32::from(ruler.left), i32::from(ruler.right));
    match alignment {
        Alignment::Left | Alignment::Justify => ruler.first.into(),
        Alignment::Center => left + (right - left - width) / 2,
        Alignment::Right => right - width,
    }
}

/// The look before a file says any: MacWrite starts in Geneva 12.
fn first_look() -> Look {
    Look { size: 12, font: fonts::GENEVA, ..Look::default() }
}

/// A look with a size that letters can have, and with nothing that is the same as another look.
fn known(look: Look) -> Look {
    let size = if (1..=127).contains(&look.size) { look.size } else { 12 };
    // The font that was meant for documents is Geneva, and so is one without a name.
    let font = if look.font == 1 || fonts::name(look.font).is_none() { fonts::GENEVA } else { look.font };
    let style = if look.style & 64 != 0 { look.style & !32 } else { look.style };
    Look { from: 0, size, style: style & 0x7f, font }
}

/// On which line an icon is that is so far below a text's top, if all its lines are so high.
fn line_of(down: i32, height: i32) -> i32 {
    ((down - place::above_icon(height) + height / 2) / height).max(0)
}

/// The icons of a window from left to right, each with the text that has it on one of its lines.
fn icons(window: &Window<'_>) -> Vec<(usize, usize, [i32; 2])> {
    let mut texts: Vec<(usize, &Item<'_>, i32)> = Vec::new();
    for (number, item) in window.items.iter().enumerate() {
        if let Content::Text(text) = &item.content {
            texts.push((number, item, i32::from(text.lines.first().copied().unwrap_or(0)).max(1)));
        }
    }
    let mut icons: Vec<_> = [window.icons.page, window.icons.date, window.icons.time]
        .into_iter()
        .enumerate()
        .filter_map(|(icon, place)| {
            let Place { down, across } = place?;
            let down = i32::from(down);
            // Right on a line of a text, or else the text that has its middle.
            let is_on = |item: &Item<'_>, height: i32| {
                let below = down - i32::from(item.top) - place::above_icon(height);
                (0..item.height.into()).contains(&below) && below % height == 0
            };
            let on = texts.iter().find(|(_, item, height)| is_on(item, *height));
            let middle = down + place::ICON / 2;
            let near = || texts.iter().rfind(|(_, item, _)| i32::from(item.top) <= middle);
            let of = on.or_else(near).or(texts.first())?.0;
            Some((of, icon, [down, across.into()]))
        })
        .collect();
    icons.sort_by_key(|icon| icon.2[1]);
    icons
}
