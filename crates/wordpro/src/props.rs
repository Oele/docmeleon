//! What the file says of how paragraphs stand: in their styles and in themselves.
//!
//! A property begins with which parts of it hold; a part that does not is as in the style, or in the style that that is based on. In
//! the older kind of file properties stand in the object that they are of, and in the newer one mostly in objects of their own, which
//! begin with two references and go on in the same way.

use docmeleon_core::{Color, Length, Rgb};
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, LineSpacing, Lines, ParaProps, Sides, TabKind, TabLeader, TabStop,
};

use crate::objects::{Id, Objects, Reading, Said, tag};

/// Lengths are in points of 65,536 parts. No page is longer than this.
const LONGEST: i32 = 0x2000 << 16;
/// How many tab stops are read. The program has fewer.
const MOST_TABS: u16 = 256;

/// A length of the file.
pub(crate) fn length(points: i32) -> Length {
    Length::points(1).scaled(points.clamp(-LONGEST, LONGEST).into(), 0x1_0000)
}

/// A colour: red, green and blue of 16 bits, of which the upper ones hold.
pub(crate) fn color(bytes: &[u8]) -> Option<Color> {
    let &[_, red, _, green, _, blue] = bytes.first_chunk::<6>()?;
    Some(Color::Rgb(Rgb::from_bytes([red, green, blue])))
}

/// A number of a property, and whether it holds. One that does not only counts where no style says anything else.
#[derive(Clone, Copy, Debug, Default)]
struct Own(Option<(i32, bool)>);

impl Own {
    fn over(self, base: Own) -> Own {
        match (self.0, base.0) {
            (Some((_, false)), Some((_, true))) | (None, _) => base,
            _ => self,
        }
    }

    fn get(self) -> Option<i32> {
        self.0.map(|(value, _)| value)
    }
}

/// Room between lines or paragraphs: how it is measured, its length, and how many lines of 65,536 parts it is.
#[derive(Clone, Copy, Debug, Default)]
struct Room([Own; 3]);

impl Room {
    /// So many lines.
    const LINES: i32 = 0;
    /// So much beyond a line.
    const LEADING: i32 = 1;
    const EXACTLY: i32 = 2;
    /// What is usual: nothing between paragraphs, and between lines as many lines as it says.
    const USUAL: i32 = 3;

    fn over(self, base: Room) -> Room {
        let [kind, amount, lines] = self.0;
        Room([kind.over(base.0[0]), amount.over(base.0[1]), lines.over(base.0[2])])
    }

    fn numbers(self) -> (i32, i32, i32) {
        let [kind, amount, lines] = self.0.map(Own::get);
        (kind.unwrap_or(Room::USUAL), amount.unwrap_or(0), lines.unwrap_or(0))
    }

    /// In a paragraph of which a line is so high.
    fn of_lines(self, line: Length) -> LineSpacing {
        match self.numbers() {
            (Room::LINES | Room::USUAL, _, lines) if lines > 0 => {
                LineSpacing::Multiple(Lines::new(lines.unsigned_abs(), 0x1_0000))
            }
            (Room::LEADING, amount, _) if amount > 0 => {
                let parts = (line + length(amount)).scaled(1000, line.smallest()).smallest();
                LineSpacing::Multiple(Lines::new(u32::try_from(parts).unwrap_or(1000), 1000))
            }
            (Room::EXACTLY, amount, _) if amount > 0 => LineSpacing::Exactly(length(amount)),
            _ => LineSpacing::default(),
        }
    }

    /// Above or below a paragraph of which a line is so high.
    fn between(self, line: Length) -> Length {
        match self.numbers() {
            (Room::LINES, _, lines) => line.scaled(lines.clamp(0, 0x10 << 16).into(), 0x1_0000),
            (Room::LEADING | Room::EXACTLY, amount, _) => length(amount.max(0)),
            _ => Length::ZERO,
        }
    }
}

/// How a paragraph stands, as far as it is said.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stand<'a> {
    pub(crate) alignment: Option<Alignment>,
    /// From the edges of the text: of all lines, and beyond that of the first line and of the others; and of the right edge.
    indents: [Own; 4],
    line: Room,
    above: Room,
    below: Room,
    keep_together: Option<bool>,
    keep_with_next: Option<bool>,
    page_before: Option<bool>,
    /// The name of the style after it.
    pub(crate) next: Option<&'a [u8]>,
    pub(crate) tabs: Option<Id>,
    borders: Option<Borders>,
    background: Option<Color>,
    /// It is a heading or not.
    is_heading: Option<bool>,
    /// The level of the heading, and that of its number.
    levels: [Option<u16>; 2],
    /// What stands before it, or nothing.
    bullet: Option<Option<Id>>,
    /// That is not shown.
    hides_bullet: Option<bool>,
    /// The room between its lines, or what is behind it, is not all as the document has it.
    pub(crate) is_near: bool,
}

/// A property as far as it holds.
type Read<T> = Option<Option<T>>;

impl<'a> Stand<'a> {
    /// What is said here, and where nothing is, what `base` says.
    pub(crate) fn over(self, base: &Stand<'a>) -> Stand<'a> {
        let mut indents = self.indents;
        for (own, base) in indents.iter_mut().zip(base.indents) {
            *own = own.over(base);
        }
        Stand {
            alignment: self.alignment.or(base.alignment),
            indents,
            line: self.line.over(base.line),
            above: self.above.over(base.above),
            below: self.below.over(base.below),
            keep_together: self.keep_together.or(base.keep_together),
            keep_with_next: self.keep_with_next.or(base.keep_with_next),
            page_before: self.page_before.or(base.page_before),
            next: self.next.or(base.next),
            tabs: self.tabs.or(base.tabs),
            borders: self.borders.or(base.borders),
            background: self.background.or(base.background),
            is_heading: self.is_heading.or(base.is_heading),
            levels: [self.levels[0].or(base.levels[0]), self.levels[1].or(base.levels[1])],
            bullet: self.bullet.or(base.bullet),
            hides_bullet: self.hides_bullet.or(base.hides_bullet),
            is_near: self.is_near || base.is_near,
        }
    }

    /// What stands before it.
    pub(crate) fn shown_bullet(&self) -> Option<Id> {
        self.bullet.flatten().filter(|_| self.hides_bullet != Some(true))
    }

    /// The level that its number is of, counted from 1.
    pub(crate) fn level(&self) -> u16 {
        self.levels[1].unwrap_or(1)
    }

    /// The level of a heading, or 0.
    pub(crate) fn outline_level(&self) -> u8 {
        match self.levels[0] {
            Some(level @ 1..=9) if self.is_heading == Some(true) => level as u8,
            _ => 0,
        }
    }

    /// Where the text of the first line begins behind what stands before it, if that has any room.
    pub(crate) fn text_start(&self) -> Option<Length> {
        let [all, first, rest, _] = self.indents.map(|indent| length(indent.get().unwrap_or(0)));
        let room = if first > Length::ZERO { first } else { rest };
        (room > Length::ZERO).then(|| all + room)
    }

    /// All of it but the tab stops, for letters of this size. Nothing is left open.
    pub(crate) fn props(&self, size: Option<Length>, has_label: bool) -> ParaProps {
        let [all, first, rest, right] = self.indents.map(|indent| length(indent.get().unwrap_or(0)));
        // What stands before a paragraph of a list does so in the room of its first line.
        let first = if has_label { Length::ZERO } else { first };
        // A line of the usual fonts is so much higher than its letters are large.
        let line = size.unwrap_or(Length::points(12)).scaled(117, 100);
        ParaProps {
            alignment: Some(self.alignment.unwrap_or_default()),
            left: Some(all + rest),
            right: Some(right),
            first_line: Some(first - rest),
            above: Some(self.above.between(line)),
            below: Some(self.below.between(line)),
            line_spacing: Some(self.line.of_lines(line)),
            keep_together: Some(self.keep_together.unwrap_or(false)),
            keep_with_next: Some(self.keep_with_next.unwrap_or(false)),
            page_break_before: Some(self.page_before.unwrap_or(false)),
            outline_level: Some(self.outline_level()),
            borders: Some(self.borders.unwrap_or_default()),
            background: Some(self.background.unwrap_or_default()),
            ..ParaProps::default()
        }
    }

    pub(crate) fn alignment(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        let read = property(numbers, |numbers, _| {
            let kind = numbers.u16()?;
            numbers.skip(6)?;
            Some(kind)
        })?;
        // There is a kind for tables that puts texts to the left as well.
        self.alignment = read.map(|kind| match kind {
            1 => Alignment::Right,
            2 => Alignment::Center,
            3 | 4 => Alignment::Justify,
            _ => Alignment::Left,
        });
        Some(())
    }

    pub(crate) fn indents(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        /// The first line has the indent that stands here.
        const FIRST_COUNTS: u16 = 0x400;
        let read = property(numbers, |numbers, said| {
            let mut indents = [Own::default(); 4];
            for (at, indent) in indents.iter_mut().enumerate() {
                *indent = Own(Some((numbers.i32()?, said.on & 1 << at != 0)));
            }
            let [_, first, rest, _] = &mut indents;
            if said.mask & !said.on & FIRST_COUNTS != 0 && first.get() != rest.get() {
                *first = Own(Some((0, true)));
            }
            Some(indents)
        })?;
        self.indents = read.unwrap_or_default();
        Some(())
    }

    /// The room between lines and between paragraphs.
    pub(crate) fn spacing(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        let is_new = numbers.is_new();
        let read = property(numbers, |numbers, _| {
            let line = room(numbers)?;
            if is_new {
                room(numbers)?;
            }
            Some([line, room(numbers)?, room(numbers)?])
        })?;
        if let Some([line, above, below]) = read {
            (self.line, self.above, self.below) = (line, above, below);
            // That is so much of the height of a line, which only a program that knows the font can say.
            self.is_near |= matches!(line.0[0], Own(Some((Room::LEADING, true))));
        }
        Some(())
    }

    pub(crate) fn breaks(&mut self, numbers: &mut Reading<'a>) -> Option<()> {
        const PAGE_BEFORE: u16 = 1;
        const TOGETHER: u16 = 4;
        const WITH_NEXT: u16 = 0x40;
        const NEXT_STYLE: u16 = 0x80;
        let Some(said) = numbers.said()? else { return numbers.additions() };
        let next = numbers.words()?;
        numbers.additions()?;
        let bit = |bit: u16| (said.mask & bit != 0).then_some(said.on & bit != 0);
        self.page_before = bit(PAGE_BEFORE);
        self.keep_together = bit(TOGETHER);
        self.keep_with_next = bit(WITH_NEXT);
        self.next = Some(next).filter(|next| said.on & NEXT_STYLE != 0 && !next.is_empty());
        Some(())
    }

    /// Whether it is a heading, and its levels.
    pub(crate) fn levels(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        const HEADING: u16 = 4;
        let Some(said) = numbers.said()? else { return numbers.additions() };
        let levels = [numbers.u16()?, numbers.u16()?];
        numbers.additions()?;
        self.is_heading = (said.mask & HEADING != 0).then_some(said.on & HEADING != 0);
        for (at, level) in levels.into_iter().enumerate() {
            self.levels[at] = (said.on & 1 << at != 0).then_some(level);
        }
        Some(())
    }

    pub(crate) fn bullet(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        const BULLET: u16 = 1;
        const HIDES: u16 = 0x10;
        let Some(said) = numbers.said()? else { return numbers.additions() };
        let bullet = numbers.id()?;
        numbers.additions()?;
        self.bullet = (said.mask & BULLET != 0).then_some(bullet.filter(|_| said.on & BULLET != 0));
        self.hides_bullet = (said.mask & HIDES != 0).then_some(said.on & HIDES != 0);
        Some(())
    }

    pub(crate) fn tabs(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        self.tabs = property(numbers, |numbers, _| numbers.id())?.flatten();
        Some(())
    }

    /// The lines around it.
    pub(crate) fn borders(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        let read = property(numbers, |numbers, _| {
            let lines = lines(numbers)?;
            // A shadow, and other things.
            numbers.skip(26)?;
            let mut room = [Length::ZERO; 4];
            for room in &mut room {
                *room = length(numbers.i32()?.max(0));
            }
            numbers.skip(16)?;
            Some((lines, room))
        })?;
        if let Some((sides, [left, right, top, bottom])) = read {
            let has = |side: Option<Border>, room: Length| side.map_or(Length::ZERO, |_| room);
            let room = Sides {
                left: has(sides.left, left),
                right: has(sides.right, right),
                top: has(sides.top, top),
                bottom: has(sides.bottom, bottom),
            };
            self.borders = Some(Borders { sides, between: None, room });
        }
        Some(())
    }

    /// The same in a style of the older kind of file: behind it can stand the name of a picture.
    pub(crate) fn background_of_style(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        if numbers.said()?.is_some() {
            let (color, is_near) = fill(numbers)?;
            self.background = Some(color);
            self.is_near |= is_near;
        }
        let mut ahead = *numbers;
        if ahead.u16()? != 0 {
            numbers.words()?;
        }
        numbers.additions()
    }

    /// What is behind it.
    pub(crate) fn background(&mut self, numbers: &mut Reading<'_>) -> Option<()> {
        if let Some((color, is_near)) = property(numbers, |numbers, _| fill(numbers))? {
            self.background = Some(color);
            self.is_near |= is_near;
        }
        Some(())
    }
}

/// Reads a property: which parts hold, what it says, and what later versions added.
fn property<'a, T>(
    numbers: &mut Reading<'a>,
    read: impl FnOnce(&mut Reading<'a>, Said) -> Option<T>,
) -> Read<T> {
    let value = match numbers.said()? {
        Some(said) => Some(read(numbers, said)?),
        None => None,
    };
    numbers.additions()?;
    Some(value)
}

fn room(numbers: &mut Reading<'_>) -> Option<Room> {
    let read = property(numbers, |numbers, said| {
        let values = [numbers.u16()?.into(), numbers.i32()?, numbers.i32()?];
        let mut own = [Own::default(); 3];
        for (at, own) in own.iter_mut().enumerate() {
            *own = Own(Some((values[at], said.on & 1 << at != 0)));
        }
        Some(Room(own))
    })?;
    Some(read.unwrap_or_default())
}

/// Up to four lines: which there are, and then those.
pub(crate) fn lines(numbers: &mut Reading<'_>) -> Option<Sides<Option<Border>>> {
    let sides = numbers.u16()?;
    if sides > 0xf {
        return None;
    }
    let mut lines = [None; 4];
    for (_, line) in lines.iter_mut().enumerate().filter(|(at, _)| sides & 1 << at != 0) {
        let (kind, width) = (numbers.u16()?, numbers.i32()?);
        let color = color(numbers.take(6)?)?;
        numbers.skip(if numbers.is_new() { 2 } else { 10 })?;
        const DOUBLE: std::ops::RangeInclusive<u16> = 0x15..=0x1b;
        let kind = if DOUBLE.contains(&kind) { BorderKind::Double } else { BorderKind::Single };
        *line = Some(Border { kind, width: length(width.max(0)), color });
    }
    let [left, right, top, bottom] = lines;
    Some(Sides { left, right, top, bottom })
}

/// The colour behind something, and whether that is only near: a pattern of two colours has no place in a document.
pub(crate) fn fill(numbers: &mut Reading<'_>) -> Option<(Color, bool)> {
    const PLAIN: u16 = 1;
    let pattern = numbers.u16()?;
    // Behind each colour stands whether it is one: 0 if it is, others if it is that of the window or none.
    let mut next = || {
        let own = color(numbers.take(6)?)?;
        Some(if numbers.u16()? == 0 { own } else { Color::Auto })
    };
    let [front, back] = [next()?, next()?];
    numbers.skip(2)?;
    Some(match pattern {
        0 => (Color::Auto, false),
        PLAIN => (front, false),
        _ => (back, true),
    })
}

/// The tab stops of an object. `width` is how wide the text is: some count from its right edge or its middle.
pub(crate) fn tab_stops(objects: &Objects<'_>, id: Id, width: Length) -> Option<Vec<TabStop>> {
    let mut numbers = objects.get(Some(id), tag::TABS)?;
    numbers.id()?;
    if numbers.is_early() {
        numbers.u16()?;
    }
    let count = numbers.u16()?.min(MOST_TABS);
    let mut tabs = Vec::with_capacity(count.into());
    for _ in 0..count {
        let position = length(numbers.i32()?);
        let [kind, leader, from] = [numbers.u8()?, numbers.u8()?, numbers.u8()?];
        numbers.skip(4)?;
        let position = match from {
            2 => width - position,
            3 => width.scaled(1, 2) + position,
            _ => position,
        };
        let kind = match kind {
            2 => TabKind::Center,
            3 => TabKind::Right,
            4 => TabKind::Decimal,
            _ => TabKind::Left,
        };
        let leader = match leader {
            0 => TabLeader::None,
            1 => TabLeader::Hyphens,
            2 => TabLeader::Dots,
            _ => TabLeader::Line,
        };
        tabs.push(TabStop { position, kind, leader });
    }
    tabs.sort_by_key(|tab| tab.position);
    tabs.dedup_by_key(|tab| tab.position);
    Some(tabs)
}

/// The properties of a paragraph by the letters before them.
pub(crate) fn read<'a>(
    objects: &'a Objects<'_>,
    numbers: &mut Reading<'a>,
    stand: &mut Stand<'a>,
) -> Option<()> {
    loop {
        let letters = numbers.take(4)?;
        if letters == b"SEnd" {
            return Some(());
        }
        let size = numbers.u16()?;
        let own = numbers.take(size.into())?;
        let mut own = numbers.of(own);
        // Only what stands before the paragraph is always here.
        if own.is_new() && letters != b"PBlt" {
            let Some((_, mut other)) = objects.any(own.id()?) else { continue };
            other.id()?;
            other.id()?;
            own = other;
        }
        let read = match letters {
            b"PAln" => stand.alignment(&mut own),
            b"PIdt" => stand.indents(&mut own),
            b"PSpc" => stand.spacing(&mut own),
            b"PBrk" => stand.breaks(&mut own),
            b"PNum" => stand.levels(&mut own),
            b"PTab" => stand.tabs(&mut own),
            b"PBrd" => stand.borders(&mut own),
            b"PBak" => stand.background(&mut own),
            b"PBlt" => stand.bullet(&mut own),
            _ => Some(()),
        };
        read?;
    }
}
