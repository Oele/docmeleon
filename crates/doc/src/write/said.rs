//! How characters and paragraphs look, as rows of changes ([MS-DOC] 2.6.1 and 2.6.2). What Word 97 has another code for than later
//! versions is said twice, the new one last.

use docmeleon_core::{Color, How, Length, Rgb, Unit, What};
use docmeleon_packing::language;
use docmeleon_text::{
    Alignment, Border, Borders, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position, Sides, Strike,
    TabStop,
};

use super::Fonts;
use crate::names::{byte_of_tab, number_of, number_of_border, number_of_underline};
use crate::prls;

/// What of a property is not in the file as it was.
pub(super) type Lost = Vec<(What, How)>;

/// The farthest that Word's own measures go, 22 inches in twips.
const FARTHEST: i64 = 31_680;
/// So many tab stops are said at once.
const TABS_AT_ONCE: usize = 40;

/// A row of changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Said(pub(super) Vec<u8>);

impl Said {
    fn code(&mut self, code: u16) {
        self.0.extend(code.to_le_bytes());
    }

    pub(super) fn byte(&mut self, code: u16, n: u8) {
        self.code(code);
        self.0.push(n);
    }

    pub(super) fn switch(&mut self, code: u16, on: Option<bool>) {
        if let Some(on) = on {
            self.byte(code, on.into());
        }
    }

    pub(super) fn word(&mut self, code: u16, n: u16) {
        self.code(code);
        self.0.extend(n.to_le_bytes());
    }

    /// Twips, which may be less than none.
    pub(super) fn twips(&mut self, code: u16, n: i64) {
        self.word(code, n as i16 as u16);
    }

    pub(super) fn long(&mut self, code: u16, n: u32) {
        self.code(code);
        self.0.extend(n.to_le_bytes());
    }

    /// One that has its length before it.
    pub(super) fn list(&mut self, code: u16, bytes: &[u8]) {
        self.code(code);
        self.0.push(bytes.len().min(255) as u8);
        self.0.extend(&bytes[..bytes.len().min(255)]);
    }
}

/// Twips, as far as Word has them.
pub(super) fn twips(length: Length) -> i64 {
    length.in_units(Unit::TWIP).clamp(-FARTHEST, FARTHEST)
}

/// The same of what cannot be less than nothing.
pub(super) fn room(length: Length) -> i64 {
    twips(length).max(0)
}

/// A colour in four bytes, of which the last says whether it is what the program takes.
pub(super) fn color(color: Color, what: What, lost: &mut Lost) -> [u8; 4] {
    match color {
        Color::Auto => [0, 0, 0, 0xff],
        Color::Rgb(rgb) => {
            let bytes = rgb.to_bytes();
            if Rgb::from_bytes(bytes) != rgb {
                lost.push((what, How::Approximated));
            }
            [bytes[0], bytes[1], bytes[2], 0]
        }
    }
}

/// The colour behind something, in two bytes for Word 97.
pub(super) fn old_shade(fill: Color) -> u16 {
    u16::from(number_of(fill)) << 5
}

/// The same in ten bytes.
pub(super) fn shade(fill: Color, what: What, lost: &mut Lost) -> [u8; 10] {
    let [red, green, blue, auto] = color(fill, what, lost);
    [0, 0, 0, 0xff, red, green, blue, auto, 0, 0]
}

/// A line, in four bytes for Word 97 and in eight. `room` is what is between it and the text, in points.
pub(super) fn line(border: Option<Border>, room: u8, what: What, lost: &mut Lost) -> ([u8; 4], [u8; 8]) {
    let Some(border) = border else {
        return ([0xff; 4], [0, 0, 0, 0xff, 0, 0, 0, 0]);
    };
    let (kind, is_same) = number_of_border(border.kind);
    // In eighths of a point, from a quarter to twelve points.
    let width = border.width.in_units(Unit::per_inch(8 * 72));
    if width > 96 || !is_same {
        lost.push((what, How::Approximated));
    }
    let width = width.clamp(2, 96) as u8;
    let [red, green, blue, auto] = color(border.color, what, lost);
    ([width, kind, number_of(border.color), room], [red, green, blue, auto, width, kind, room, 0])
}

/// What is said of characters: for the letters of all scripts, which Word keeps apart.
pub(super) fn chars(props: &CharProps, fonts: &mut Fonts, lost: &mut Lost) -> Said {
    let mut out = Said::default();
    let half_points = |length: Length| length.in_units(Unit::HALF_POINT);
    if let Some(font) = &props.font {
        let number = fonts.number(font, lost);
        for code in [0x4a4f, 0x4a50, 0x4a51, 0x4a5e] {
            out.word(code, number);
        }
    }
    for (code, on) in [(0x0835, props.bold), (0x085c, props.bold), (0x0836, props.italic)] {
        out.switch(code, on);
    }
    out.switch(0x085d, props.italic);
    // Each says also that it is not the other one, which a style may have.
    if let Some(capitals) = props.capitals {
        // What it is comes last: for LibreOffice both are one thing.
        let mut both = [(0x083b, Capitals::All), (0x083a, Capitals::Small)];
        both.sort_by_key(|(_, own)| *own == capitals);
        both.into_iter().for_each(|(code, own)| out.switch(code, Some(own == capitals)));
    }
    if let Some(strike) = props.strike {
        let mut both = [(0x0837, Strike::Single), (0x2a53, Strike::Double)];
        both.sort_by_key(|(_, own)| *own == strike);
        both.into_iter().for_each(|(code, own)| out.switch(code, Some(own == strike)));
    }
    for (code, on) in [(0x0838, props.outline), (0x0839, props.shadow), (0x083c, props.hidden)] {
        out.switch(code, on);
    }
    if let Some(kind) = props.underline {
        let number = number_of_underline(kind).unwrap_or_else(|| {
            lost.push((What::CharacterFormat, How::Approximated));
            1
        });
        out.byte(0x2a3e, number);
    }
    if let Some(own) = props.color {
        out.byte(0x2a42, number_of(own));
        // The older one can say this as well, and LibreOffice takes the newer one for black.
        if own != Color::Auto {
            out.long(0x6870, u32::from_le_bytes(color(own, What::CharacterFormat, lost)));
        }
    }
    if let Some(spacing) = props.spacing {
        out.twips(0x8840, twips(spacing));
    }
    // Of these two only the one that says it: with both, LibreOffice takes the last.
    match props.position {
        Some(Position::Raised(by)) => out.twips(0x4845, half_points(by).clamp(-3168, 3168)),
        Some(Position::Super) => out.byte(0x2a48, 1),
        Some(Position::Sub) => out.byte(0x2a48, 2),
        Some(Position::Normal) => {
            out.twips(0x4845, 0);
            out.byte(0x2a48, 0);
        }
        None => {}
    }
    if let Some(size) = props.size {
        // From 1 to 1638 points.
        let size = half_points(size);
        if size < 2 {
            lost.push((What::CharacterFormat, How::Approximated));
        }
        out.word(0x4a43, size.clamp(2, 3276) as u16);
        out.word(0x4a61, size.clamp(2, 3276) as u16);
    }
    if let Some(background) = props.background {
        out.word(0x4866, old_shade(background));
        out.list(0xca71, &shade(background, What::CharacterFormat, lost));
    }
    if let Some(name) = &props.language {
        match language::number(name) {
            Some(number) => {
                for code in [0x486d, 0x486e, 0x4873, 0x4874, 0x485f] {
                    out.word(code, number);
                }
            }
            None => lost.push((What::Language, How::Dropped)),
        }
    }
    out
}

fn alignment(alignment: Alignment) -> u8 {
    match alignment {
        Alignment::Left => 0,
        Alignment::Center => 1,
        Alignment::Right => 2,
        Alignment::Justify => 3,
    }
}

/// What is said of a paragraph, in Word's sense: left is where its lines start. `tabs` are the stops that it has without a word,
/// `is_right` whether its lines go from right to left.
pub(super) fn paras(out: &mut Said, props: &ParaProps, tabs: &[TabStop], is_right: bool, lost: &mut Lost) {
    out.switch(0x2441, props.right_to_left);
    out.switch(0x2405, props.keep_together);
    out.switch(0x2406, props.keep_with_next);
    out.switch(0x2407, props.page_break_before);
    out.switch(0x2431, props.widow_control);
    out.switch(0x242a, props.hyphenation.map(|on| !on));
    if let Some(own) = props.alignment {
        // The older one says left and right as they are on the paper.
        let on_paper = match own {
            Alignment::Left if is_right => Alignment::Right,
            Alignment::Right if is_right => Alignment::Left,
            own => own,
        };
        out.byte(0x2403, alignment(on_paper));
        out.byte(0x2461, alignment(own));
    }
    let sides = if is_right { [0x840e, 0x840f] } else { [0x840f, 0x840e] };
    // The older ones come first, as they mean something else where lines go from right to left.
    let old = [(sides[0], props.left), (sides[1], props.right), (0x8411, props.first_line)];
    let new = [(0x845e, props.left), (0x845d, props.right), (0x8460, props.first_line)];
    for (code, length) in old.into_iter().chain(new) {
        if let Some(length) = length {
            out.twips(code, twips(length));
        }
    }
    if let Some(above) = props.above {
        out.twips(0xa413, room(above));
    }
    if let Some(below) = props.below {
        out.twips(0xa414, room(below));
    }
    out.switch(0x246d, props.none_between_same);
    if let Some(spacing) = props.line_spacing {
        // Below nothing is just as much; 0 would be one line.
        let (line, is_multiple) = match spacing {
            LineSpacing::Multiple(lines) => (i64::from(lines.in_parts(240)).clamp(1, FARTHEST), 1_u16),
            LineSpacing::AtLeast(length) => (twips(length).max(1), 0),
            LineSpacing::Exactly(length) => (-twips(length).max(1), 0),
        };
        let line = u32::from(line as i16 as u16);
        out.long(0x6412, line | u32::from(is_multiple) << 16);
    }
    if let Some(level) = props.outline_level {
        if level > 9 {
            lost.push((What::ParagraphFormat, How::Dropped));
        }
        out.byte(0x2640, if (1..=9).contains(&level) { level - 1 } else { 9 });
    }
    if let Some(all) = &props.borders {
        borders(out, all, is_right, lost);
    }
    if let Some(background) = props.background {
        out.word(0x442d, old_shade(background));
        out.list(0xc64d, &shade(background, What::ParagraphFormat, lost));
    }
    if let Some(own) = &props.tabs {
        say_tabs(out, own, tabs, lost);
    }
}

/// The tab stops of a level of a list. A list has its own code for them, and its own kind for the one behind the number;
/// LibreOffice knows no other.
pub(super) fn tabs_of_level(out: &mut Said, tabs: &[TabStop], lost: &mut Lost) {
    let mut said = Said::default();
    say_tabs(&mut said, tabs, &[], lost);
    for prl in prls(&said.0) {
        let mut all = prl.operand.to_vec();
        if let ([_], Some(kind @ 0)) = (tabs, all.last_mut()) {
            *kind = 6;
        }
        out.list(0xc615, &all);
    }
}

/// All sides are said, as each that is not would be as the style has it.
fn borders(out: &mut Said, borders: &Borders, is_right: bool, lost: &mut Lost) {
    let Borders { sides, between, room } = borders;
    // The older ones are where they are on the paper, and the newer ones where lines start or end.
    let (start, end) = if is_right { (3, 1) } else { (1, 3) };
    let mut newer = Said::default();
    for (old, new, side, room) in [
        (0, 0, sides.top, room.top),
        (start, 1, sides.left, room.left),
        (2, 2, sides.bottom, room.bottom),
        (end, 3, sides.right, room.right),
        (4, 4, *between, Length::ZERO),
    ] {
        let room = room.in_units(Unit::POINT);
        if side.is_some() && room > 31 {
            lost.push((What::ParagraphFormat, How::Approximated));
        }
        let (in_four, in_eight) = line(side, room.clamp(0, 31) as u8, What::ParagraphFormat, lost);
        out.long(0x6424 + old, u32::from_le_bytes(in_four));
        newer.list(0xc64e + new, &in_eight);
    }
    out.0.extend(newer.0);
}

/// The tab stops that differ from those that are there `already`: a paragraph adds its own to these, and takes away what it does not
/// want.
fn say_tabs(out: &mut Said, own: &[TabStop], already: &[TabStop], lost: &mut Lost) {
    let place = |tab: &TabStop| twips(tab.position) as i16;
    let mut new: Vec<&TabStop> = own.iter().filter(|tab| !already.contains(tab)).collect();
    new.sort_by_key(|tab| place(tab));
    new.dedup_by_key(|tab| place(tab));
    let mut gone: Vec<i16> =
        already.iter().map(place).filter(|at| !own.iter().any(|tab| place(tab) == *at)).collect();
    gone.sort_unstable();
    gone.dedup();
    // All in one where it fits, as in LibreOffice a second one takes the place of the first.
    let fits = gone.len() <= TABS_AT_ONCE && new.len() <= TABS_AT_ONCE;
    let mut say = |gone: &[i16], new: &[&TabStop]| {
        let mut bytes = vec![gone.len() as u8];
        bytes.extend(gone.iter().flat_map(|at| at.to_le_bytes()));
        bytes.push(new.len() as u8);
        bytes.extend(new.iter().flat_map(|tab| place(tab).to_le_bytes()));
        for tab in new {
            let (byte, is_all) = byte_of_tab(tab.kind, tab.leader);
            if !is_all {
                lost.push((What::ParagraphFormat, How::Approximated));
            }
            bytes.push(byte);
        }
        out.list(0xc60d, &bytes);
    };
    if fits {
        if !gone.is_empty() || !new.is_empty() {
            say(&gone, &new);
        }
        return;
    }
    gone.chunks(TABS_AT_ONCE).for_each(|gone| say(gone, &[]));
    new.chunks(TABS_AT_ONCE).for_each(|new| say(&[], new));
}

// What Word makes of it.

/// How a paragraph stands in Word where nothing is said.
fn plain_paras() -> ParaProps {
    let zero = Some(Length::ZERO);
    ParaProps {
        alignment: Some(Alignment::Left),
        left: zero,
        right: zero,
        first_line: zero,
        above: zero,
        below: zero,
        none_between_same: Some(false),
        line_spacing: Some(LineSpacing::Multiple(Lines::ONE)),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        widow_control: Some(true),
        outline_level: Some(0),
        right_to_left: Some(false),
        borders: Some(Borders { sides: Sides::default(), between: None, room: Sides::default() }),
        background: Some(Color::Auto),
        hyphenation: Some(false),
    }
}

/// The other side, where lines go from right to left: left is where they start in the file.
fn turned(mut props: ParaProps) -> ParaProps {
    std::mem::swap(&mut props.left, &mut props.right);
    props.alignment = props.alignment.map(|alignment| match alignment {
        Alignment::Left => Alignment::Right,
        Alignment::Right => Alignment::Left,
        other => other,
    });
    props
}

/// What a paragraph or a style has to say to stand as it does in the document, and how it stands then in Word.
///
/// `own` is what it says in the document over what is `below` it there. In the file it has `there`, in Word's sense, before it says
/// anything, with what a `level` of a list says.
pub(super) fn to_say(
    own: &ParaProps,
    below: &ParaProps,
    there: &ParaProps,
    level: &ParaProps,
) -> (ParaProps, ParaProps) {
    let mut wanted = own.over(below);
    let mut own = own.clone();
    if wanted.right_to_left == Some(true) {
        // Without a word lines start at the left in the document, and at the right in the file.
        wanted.alignment.get_or_insert(Alignment::Left);
        (wanted, own) = (turned(wanted), turned(own));
    }
    let there = with_level(level, there);
    let says = wanted.beyond(&there, &plain_paras()).over(&own.without(level));
    let then = says.over(&there);
    (says, then)
}

/// What a level of a list says, over what a style does: tab stops of both are there.
fn with_level(level: &ParaProps, there: &ParaProps) -> ParaProps {
    let mut all = level.over(there);
    if let (Some(own), Some(below)) = (&level.tabs, &there.tabs) {
        let mut tabs = own.clone();
        tabs.extend(below.iter().filter(|tab| !own.iter().any(|own| own.position == tab.position)));
        tabs.sort_by_key(|tab| tab.position);
        all.tabs = Some(tabs);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_that_differ() {
        let at = |n: i64| TabStop { position: Length::points(n), ..TabStop::default() };
        let mut out = Said::default();
        say_tabs(&mut out, &[at(1), at(3)], &[at(1), at(2)], &mut Lost::new());
        let all: Vec<Vec<u8>> = prls(&out.0).map(|prl| prl.operand.to_vec()).collect();
        assert_eq!(all, [vec![1, 40, 0, 1, 60, 0, 0]]);
        let mut out = Said::default();
        say_tabs(&mut out, &[at(1)], &[at(1)], &mut Lost::new());
        assert!(out.0.is_empty());
    }
}
