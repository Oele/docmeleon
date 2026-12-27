//! How characters and paragraphs look: from the model's properties to WriteNow's records.

use docmeleon_core::Color as Shade;
use docmeleon_packing::mac_font::{self, Code};
use docmeleon_text::{
    Alignment as Along, Capitals, LineSpacing, Lines, Position, Strike, Style, StyleId, StyleKind, TabKind,
    Underline,
};

use super::*;
use crate::file::{Says, says};
use crate::items::{Alignment, Tab, TabKind as Kinds};
use crate::read::{KEY, NO_TABS};
use crate::style::{STYLES, TAKES_ALL, from_body};

/// The room between a cell's edge and its text, and what a cell's line takes of it at the right.
pub(super) const PADDING: Length = Length::points(3);
pub(super) const LINE: Length = Length::points(1);

/// How many tab stops a ruler gets for what other programs have without saying it.
const MOST_TABS: usize = 60;

impl<'a> Writer<'a> {
    /// The place of a font in the file's list.
    pub(super) fn font(&mut self, name: Option<&Arc<str>>) -> u16 {
        let geneva = || Arc::from("Geneva");
        let name = name.cloned().unwrap_or_else(geneva);
        if let Some(&at) = self.font_places.get(&name) {
            return at;
        }
        let Ok(at) = u16::try_from(self.fonts.len()) else {
            self.lose(What::Font, How::Replaced);
            return 0;
        };
        let known = mac_font::number(&name);
        let kind = known.map_or(mac_font::GENEVA, |known| known.0);
        self.font_kinds.push(kind);
        let own = known.filter(|known| known.1).map(|known| known.0);
        let (number, letters) = if self.is_old {
            // A font is its number there, so one without is another.
            if own.is_none() {
                self.lose_all(What::Font, How::Replaced);
            }
            (kind, mac_font::name(kind).unwrap_or_default().to_owned())
        } else {
            // One without a number of Apple's goes by its name.
            (own.unwrap_or(0), self.name(&name))
        };
        self.fonts.push(Font { number, name: letters });
        self.font_places.insert(name, at);
        at
    }

    /// Apple's number for a font of the file, or for one that is like it.
    pub(super) fn font_number(&self, at: u16) -> u16 {
        self.font_kinds.get(usize::from(at)).copied().unwrap_or(mac_font::GENEVA)
    }

    /// A name that is not too long, and counts what WriteNow does not show of it.
    fn name(&mut self, name: &str) -> String {
        if name.chars().nth(255).is_some() {
            self.lose_all(What::Character, How::Dropped);
        }
        let name: String = name.chars().take(255).collect();
        for c in name.chars().filter(|&c| !c.is_ascii()) {
            match mac_font::code(c, mac_font::GENEVA) {
                Code::Byte(_) => {}
                Code::Nearly(EURO) => self.lose_all(What::Character, How::Approximated),
                _ => self.lose_all(What::Character, How::Replaced),
            }
        }
        name
    }

    /// The place of a colour in the file's list, and whether it is there.
    fn color(&mut self, rgb: Rgb) -> (u8, bool) {
        let at = self.colors.iter().position(|color| color.rgb == rgb);
        match at.or_else(|| (self.colors.len() < 256).then_some(self.colors.len())) {
            Some(at) => {
                if at == self.colors.len() {
                    self.colors.push(Color { rgb, name: String::new() });
                }
                (at as u8, true)
            }
            None => (0, false),
        }
    }

    pub(super) fn text_color(&mut self, color: Shade) -> u8 {
        let Shade::Rgb(rgb) = color else { return 0 };
        let (at, is_there) = self.color(rgb);
        if !is_there {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        at
    }

    pub(super) fn fill(&mut self, color: Shade) -> u8 {
        let Shade::Rgb(rgb) = color else { return WHITE };
        match self.color(rgb) {
            (at, true) => at,
            _ => {
                self.lose(What::Table, How::Approximated);
                WHITE
            }
        }
    }

    /// The look of characters in a paragraph whose style has this number. What WriteNow does not have is counted if `is_shown`.
    pub(super) fn look(
        &mut self,
        own: &CharProps,
        style: Option<StyleId>,
        paragraph: Option<StyleId>,
        number: u8,
        is_shown: bool,
    ) -> Look {
        let props = self.chars_of(own, style, paragraph);
        let [note_style, char_style] = self.char_styles(style);
        let look = Look { note_style, char_style, para_style: number, ..self.look_of(&props) };
        if is_shown {
            self.count_chars(&props, &look);
        }
        look
    }

    pub(super) fn look_of(&mut self, props: &CharProps) -> Look {
        let on = |is_on: Option<bool>, bit: u8| if is_on == Some(true) { bit } else { 0 };
        let mut style = on(props.bold, 1) | on(props.italic, 2) | on(props.outline, 8) | on(props.shadow, 16);
        // From a quarter of a point on: letters are one point closer or further apart.
        let spacing = props.spacing.unwrap_or_default().in_units(Unit::QUARTER_POINT);
        style |= match spacing {
            1.. => 0x40,
            0 => 0,
            _ => 0x20,
        };
        let underline = match props.underline.unwrap_or_default() {
            Underline::None => 0,
            Underline::Double => 2,
            Underline::Thick => 4,
            Underline::Dashed | Underline::DashDot | Underline::DashDotDot => 32,
            Underline::Dotted => 64,
            _ => {
                style |= 4;
                0
            }
        };
        let (strike, color, most, most_raised);
        let mut underline = underline;
        if self.is_old {
            // Of all these there is one line below the text, and the numbers are bytes.
            style |= if underline == 0 { 0 } else { 4 };
            (underline, strike, color, most, most_raised) = (0, false, 0, 255, 127);
        } else {
            strike = props.strike.unwrap_or_default() != Strike::None;
            color = self.text_color(props.color.unwrap_or_default());
            (most, most_raised) = (473, 1000);
        }
        let shift = match props.position.unwrap_or_default() {
            Position::Normal => 0,
            Position::Super => 4,
            Position::Sub => -4,
            Position::Raised(by) => points(by).clamp(-most_raised, most_raised) as i16,
        };
        Look {
            font: self.font(props.font.as_ref()),
            size: props.size.map_or(12, |size| points(size).clamp(1, most) as u16),
            style,
            strike: if strike { 0x80 } else { 0 },
            underline,
            color,
            shift,
            ..Look::default()
        }
    }

    fn count_chars(&mut self, props: &CharProps, look: &Look) {
        let underline = props.underline.unwrap_or_default();
        let same = [
            Underline::None,
            Underline::Single,
            Underline::Double,
            Underline::Thick,
            Underline::Dashed,
            Underline::Dotted,
        ];
        let spacing = props.spacing.unwrap_or_default();
        let same = if self.is_old { &same[..2] } else { &same[..] };
        let is_nearly = [
            props.size.is_some_and(|size| size != Length::points(look.size.into())),
            !same.contains(&underline),
            !self.is_old && props.strike == Some(Strike::Double),
            matches!(props.position, Some(Position::Super | Position::Sub)),
            matches!(props.position, Some(Position::Raised(by)) if by != Length::points(look.shift.into())),
            ![Length::ZERO, Length::points(1), Length::points(-1)].contains(&spacing),
        ];
        for _ in is_nearly.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        let is_gone = [
            props.capitals.is_some_and(|capitals| capitals != Capitals::None),
            props.hidden == Some(true),
            props.background.is_some_and(|color| color != Shade::Auto),
            self.is_old && props.strike.is_some_and(|strike| strike != Strike::None),
            self.is_old
                && props.color.is_some_and(|color| ![Shade::Auto, Shade::Rgb(Rgb::BLACK)].contains(&color)),
        ];
        for _ in is_gone.into_iter().filter(|&is| is) {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        if props.language.is_some() {
            self.lose(What::Language, How::Dropped);
        }
    }

    /// Counts what paragraphs do not have in WriteNow.
    pub(super) fn count_paras(&mut self, props: &ParaProps) {
        let is_length = |length: Option<Length>| length.is_some_and(|length| length != Length::ZERO);
        let has = [
            is_length(props.above),
            is_length(props.below),
            props.outline_level.is_some_and(|level| level > 0),
            props.right_to_left == Some(true),
        ];
        for _ in has.into_iter().filter(|&has| has) {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
    }

    /// The ruler of a paragraph with letters so high, and the leader of each of its tab stops. If it has so many tabs, the stops that they
    /// go to where it has no own ones are in it.
    pub(super) fn ruler_of(
        &mut self,
        props: &ParaProps,
        tabs: usize,
        size: u16,
        frame: Frame,
    ) -> (Ruler, Vec<Option<u8>>) {
        let left = props.left.unwrap_or_default();
        let first = left + props.first_line.unwrap_or_default();
        let edges = [frame.left + left, frame.right + props.right.unwrap_or_default(), frame.left + first];
        // Nothing stands outside the paper or the cell. That a cell has less room at its sides than in WriteNow is told of the table.
        let edges = edges.map(points);
        let least = points(frame.left.min(Length::ZERO)) - 1;
        if edges.iter().any(|&at| !(least..=16_000).contains(&at)) {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        let [left_edge, right_edge, first_edge] = edges.map(|at| at.clamp(0, 16_000) as i16);
        let mut stops: Vec<(Tab, Option<u8>)> = Vec::new();
        for tab in props.tabs.iter().flatten() {
            let kind = match tab.kind {
                TabKind::Left => Some(Kinds::Left),
                TabKind::Center => Some(Kinds::Center),
                TabKind::Right => Some(Kinds::Right),
                TabKind::Decimal => Some(Kinds::Decimal),
                TabKind::Bar => None,
            };
            let position = points(frame.left + tab.position);
            let Some(kind) = kind.filter(|_| (1..=16_000).contains(&position)) else {
                self.lose(What::ParagraphFormat, How::Dropped);
                continue;
            };
            let leader = places::letter(tab.leader);
            if leader.is_some_and(|leader| !leader.1) {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            stops.push((Tab { position: position as u16, kind }, leader.map(|leader| leader.0)));
        }
        // What we read has a place that no tab reaches: WriteNow has only the stops of the ruler.
        let each =
            self.document.default_tab.filter(|&each| each > Length::ZERO && each != NO_TABS && tabs > 0);
        if let Some(each) = each {
            let last = props.tabs.iter().flatten().map(|tab| tab.position).max().unwrap_or(first).max(first);
            // The left edge is a stop for a first line that hangs out, also before other stops.
            let edge = Some(left).filter(|&left| left > first);
            let next = (last.smallest().max(0) / each.smallest() + 1) * each.smallest();
            let more = (0..tabs as i64).map(|n| Length::from_smallest(next + n * each.smallest()));
            let more = edge.into_iter().chain(more.skip_while(|&at| edge.is_some_and(|edge| at <= edge)));
            let end = frame.width - i64::from(right_edge);
            let more = more.map(|at| points(frame.left + at)).filter(|&at| at > 0 && at < end.min(16_000));
            let more = more.take(MOST_TABS.saturating_sub(stops.len()));
            stops.extend(more.map(|at| (Tab { position: at as u16, kind: Kinds::Left }, None)));
        }
        stops.sort_by_key(|stop| stop.0.position);
        stops.dedup_by_key(|stop| stop.0.position);
        let (spacing, fixed) = match props.line_spacing.unwrap_or_default() {
            LineSpacing::Exactly(length) => (points(length), true),
            LineSpacing::AtLeast(length) => (points(length), false),
            LineSpacing::Multiple(lines) => {
                if lines != Lines::ONE {
                    self.lose(What::ParagraphFormat, How::Approximated);
                }
                // What most fonts have from line to line.
                let one = i64::from(size) * 115;
                ((one * i64::from(lines.in_parts(100).min(10_000)) / 100 + 50) / 100, false)
            }
        };
        let most = if self.is_old { 255 } else { 1000 };
        if self.is_old && spacing > most {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        let ruler = Ruler {
            style: 0,
            left: left_edge,
            right: right_edge,
            first: first_edge,
            spacing: spacing.clamp(1, most) as u16,
            fixed,
            alignment: match props.alignment.unwrap_or_default() {
                Along::Left => Alignment::Left,
                Along::Center => Alignment::Center,
                Along::Right => Alignment::Right,
                Along::Justify => Alignment::Justify,
            },
            tabs: stops.iter().map(|stop| stop.0).collect(),
        };
        (ruler, stops.into_iter().map(|stop| stop.1).collect())
    }

    /// The number that a style of this kind has in the file.
    pub(super) fn number_of(&self, style: Option<StyleId>, kind: StyleKind) -> Option<u8> {
        let at = style?.0 as usize;
        let is_so = self.document.styles.get(at).is_some_and(|style| style.kind == kind);
        self.numbers.get(at).copied().filter(|&number| is_so && number > 0)
    }

    /// Gives the styles their numbers, and writes them.
    pub(super) fn styles(&mut self) -> Result<Styles, Error> {
        let document = self.document;
        let own = usize::from(TABLE);
        let mut used = [false; 256];
        self.numbers = vec![0; document.styles.len()];
        // WriteNow's own go by their names.
        for (style, number) in document.styles.iter().zip(&mut self.numbers) {
            let of_chars = |at: usize| (4..6).contains(&at);
            let is = |at: usize| of_chars(at) == (style.kind == StyleKind::Character) && !used[at + 1];
            if let Some(at) = STYLES.iter().position(|&name| name == style.name).filter(|&at| is(at)) {
                used[at + 1] = true;
                *number = at as u8 + 1;
            }
        }
        let mut next = own + 1;
        for number in self.numbers.iter_mut().filter(|number| **number == 0) {
            if next > 255 {
                break;
            }
            *number = next as u8;
            next += 1;
        }
        for _ in self.numbers.iter().filter(|&&number| number == 0) {
            self.losses.add(What::Style, How::Dropped, Where::Document);
        }

        let plain = self.look_of(&document.default_chars);
        let (ruler, _) = self.ruler_of(&document.default_paras, 0, plain.size, self.frame);
        let mut out = vec![None; next];
        let mut body = (plain, ruler);
        for (at, style) in document.styles.iter().enumerate() {
            let number = usize::from(self.numbers[at]);
            if number > 0 {
                self.budget.work(document.styles.len().min(256))?;
                self.budget.memory(size_of::<file::Style>() + 512)?;
                out[number] = Some(self.style(at, style));
            }
            if number == usize::from(BODY)
                && let Some(file::Style { look, ruler: Some(ruler), .. }) = &out[number]
            {
                body = (*look, ruler.clone());
            }
        }
        for (own, new) in out[1..].iter_mut().zip(from_body(body.0, body.1.clone())) {
            if own.is_none() {
                *own = new;
            }
        }
        out.remove(0);
        body.0.para_style = BODY;
        body.1.style = BODY;
        self.body = body;
        Ok(out)
    }

    /// The style that another is based on, if WriteNow can have it so: of the same kind, and not on itself in the end.
    fn base(&self, at: usize) -> Option<usize> {
        let styles = &self.document.styles;
        let base =
            |at: usize| styles.get(at)?.based_on.map(|id| id.0 as usize).filter(|&at| at < styles.len());
        let below = base(at)?;
        let is_so = styles[below].kind == styles[at].kind && self.numbers[below] > 0;
        let ends = std::iter::successors(Some(below), |&at| base(at)).take(256).all(|other| other != at);
        (is_so && ends).then_some(below)
    }

    fn style(&mut self, at: usize, style: &Style) -> file::Style {
        let number = self.numbers[at];
        let base = self.base(at);
        let full = self.full.get(at).cloned().unwrap_or_default();
        let chars = full.0.over(&self.document.default_chars);
        let look = self.look_of(&chars);
        let mut sets = says_chars(&style.chars);
        let mut defines = says_chars(&full.0);
        let mut takes = [0; 3];
        let mut paras = 0;
        let (mut ruler, mut space) = (None, Space::default());
        if style.kind == StyleKind::Paragraph {
            let chain = std::iter::successors(Some(at), |&at| self.base(at)).take(256);
            let in_cell = chain.into_iter().any(|at| self.numbers[at] == TABLE);
            let frame =
                if in_cell { Frame { left: Length::ZERO, right: LINE, width: 0 } } else { self.frame };
            let props = full.1.over(&self.document.default_paras);
            ruler = Some(self.ruler_of(&props, 0, look.size, frame).0);
            space = space_of(&props);
            takes = TAKES_ALL;
            defines = says::ALL_CHARS;
            (sets, paras) = match base {
                Some(_) => (sets, says_paras(&style.paras)),
                None => (says::ALL_CHARS, says::ALL_PARAS),
            };
        } else {
            let off = |is_on: Option<bool>, bit: u8| if is_on == Some(false) { bit } else { 0 };
            let CharProps { bold, italic, outline, shadow, underline, strike, spacing, .. } = &full.0;
            let is_flat = *spacing == Some(Length::ZERO);
            let is_bare = *underline == Some(Underline::None);
            takes[0] = off(*bold, 1) | off(*italic, 2) | off(*outline, 8) | off(*shadow, 16);
            takes[0] |= if is_bare { 4 } else { 0 } | if is_flat { 0x60 } else { 0 };
            takes[1] = if *strike == Some(Strike::None) { 0x80 } else { 0 };
            takes[2] = if is_bare { 0x7e } else { 0 };
        }
        let name = (number >= TABLE).then(|| self.name(&style.name));
        let next = self.number_of(style.next, style.kind).unwrap_or(number);
        let key = style.own.iter().find(|own| own.format == crate::NAME && own.key == KEY);
        file::Style {
            name,
            key: key.and_then(|own| own.data.first().copied()).unwrap_or(0),
            base: base.map_or(0, |base| self.numbers[base]),
            next,
            sets: Says { chars: sets, paras },
            defines: Says { chars: defines, paras: if ruler.is_some() { says::ALL_PARAS } else { 0 } },
            look,
            takes,
            ruler,
            space,
        }
    }
}

/// The space around a paragraph, as WriteThen has it.
pub(super) fn space_of(props: &ParaProps) -> Space {
    let twips = |length: Option<Length>| {
        let twips = length.unwrap_or_default().in_units(Unit::TWIP);
        twips.clamp(0, Space::MOST.into()) as u16
    };
    let [above, below] = [props.above, props.below].map(twips);
    // Without any there is none to leave out.
    let none_between = props.none_between_same == Some(true) && (above, below) != (0, 0);
    Space { above, below, none_between }
}

/// Which of WriteNow's bits stand for what is said.
fn says_chars(props: &CharProps) -> u32 {
    let CharProps { bold, italic, underline, strike, outline, shadow, spacing, .. } = props;
    let is_look = [bold, italic, outline, shadow].iter().any(|is| is.is_some())
        || underline.is_some()
        || strike.is_some()
        || spacing.is_some();
    let all = [
        (props.font.is_some(), says::FONT),
        (props.size.is_some(), says::SIZE),
        (is_look, says::LOOK),
        (props.color.is_some(), says::COLOR),
        (props.position.is_some(), says::SHIFT),
    ];
    all.iter().filter(|(is, _)| *is).fold(0, |bits, (_, bit)| bits | bit)
}

fn says_paras(props: &ParaProps) -> u16 {
    // The start of the first line counts from the paper, so it moves with the left margin.
    let first = props.first_line.is_some() || props.left.is_some();
    let all = [
        (props.left.is_some(), says::LEFT),
        (props.right.is_some(), says::RIGHT),
        (first, says::FIRST),
        (props.alignment.is_some(), says::ALIGNMENT),
        (props.line_spacing.is_some(), says::SPACING),
        (props.tabs.is_some(), says::TABS),
    ];
    all.iter().filter(|(is, _)| *is).fold(0, |bits, (_, bit)| bits | bit)
}
