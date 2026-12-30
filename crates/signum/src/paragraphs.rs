//! From lines to paragraphs. A file marks the line that a paragraph begins with, and one without the mark goes on in the paragraph of the
//! line above, or the writer began it with a key that does not mark it. So it only goes on if its first word had no room above.

use docmeleon_core::{Budget, Error};
use docmeleon_text::Alignment;

use crate::letters::PARTED;
use crate::lines::{Cell, TextLine};
use crate::pages::{PageText, Picture};
use crate::widths::BLANK;

/// Two places are the same if they are not farther apart, in 1/90 inch: the widths of letters are not exact.
const SAME: i32 = 3;

/// What holds for all of a text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rule {
    /// How far lines are apart, in 1/54 inch.
    pub pitch: i32,
    /// Where the margins of the page are.
    pub left: i32,
    pub right: i32,
}

/// The lines of a paragraph, or the pictures of one that has only those, from the left.
#[derive(Clone, Debug, Default)]
pub(crate) struct Group {
    pub lines: Vec<TextLine>,
    pub pictures: Vec<Picture>,
    /// On which of the pages it begins.
    page: usize,
    /// The room above it, beyond that of its first line, in 1/54 inch.
    pub above: i32,
    /// It begins a page, and the one before is not full.
    pub starts_page: bool,
    pub shape: Shape,
}

/// How a paragraph stands. Places are from the left edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    pub alignment: Alignment,
    pub first: i32,
    pub left: i32,
    pub right: i32,
}

/// The room in a line that is more than a blank: there letters stand at places of their own, as after a tab. In a line that is
/// stretched all blanks are wide.
pub(crate) fn tab_room(line: &TextLine) -> i32 {
    /// The least that it can be.
    const TAB: i32 = 18;
    let mut gaps: Vec<i32> =
        line.cells.windows(2).map(|two| two[0].room(&two[1])).filter(|&gap| gap >= BLANK).collect();
    gaps.sort_unstable();
    let usual = if gaps.len() > 1 { gaps[(gaps.len() - 1) / 2] } else { 0 };
    TAB.max(2 * usual)
}

/// Whether a line begins with a mark and a blank: then it is an item of a list.
fn is_item(line: &TextLine) -> bool {
    let mut parts = line.parts(BLANK);
    let is_mark = |cell: &Cell| matches!(cell.letter, '-' | '–' | '*' | '•' | '·' | '°');
    matches!((parts.next(), parts.next()), (Some([mark]), Some(_)) if is_mark(mark))
}

/// Whether there is a letter or a digit in a line, and not just signs.
fn has_words(line: &TextLine) -> bool {
    line.cells.iter().any(|cell| cell.letter.is_alphanumeric())
}

/// Adds a picture. If it stands beside the last one, it is in the same paragraph.
fn add(all: &mut Vec<Group>, mut next: Group) {
    let Some(last) = all.last_mut().filter(|last| last.page == next.page && !next.starts_page) else {
        all.push(next);
        return;
    };
    let picture = next.pictures[0];
    if let Some(before) = last.pictures.last() {
        let common = before.bottom.min(picture.bottom) - picture.top;
        let least = (before.bottom - before.top).min(picture.bottom - picture.top);
        let end = i32::from(before.placed.x) + i32::from(before.placed.width);
        if common > least / 2 && end <= i32::from(picture.placed.x) + SAME {
            last.pictures.push(picture);
            return;
        }
        next.above = next.above.min(picture.top - before.bottom).max(0);
    }
    all.push(next);
}

/// Puts the lines of some pages together to paragraphs.
pub(crate) struct Grouper {
    rule: Rule,
    last: Option<Last>,
}

/// Where the lines of the last paragraph that has more than one stand.
#[derive(Clone, Copy, Debug)]
struct Last {
    start: i32,
    end: i32,
    /// All of them end there.
    is_even: bool,
}

impl Grouper {
    pub(crate) fn new(rule: Rule) -> Grouper {
        Grouper { rule, last: None }
    }

    pub(crate) fn groups(
        &mut self,
        pages: impl Iterator<Item = PageText>,
        budget: &mut Budget,
    ) -> Result<Vec<Group>, Error> {
        /// So many empty lines at the end of a page are there because the writer ended it.
        const FREE: i32 = 4;
        let pitch = self.rule.pitch;
        // Lines that may be of one paragraph.
        let mut chain: Vec<Group> = Vec::new();
        let mut groups = Vec::new();
        let mut free = 0;
        // The empty lines at the end of the page before.
        let mut empty = 0;
        let mut pictures = Vec::new();
        for (at, page) in pages.enumerate() {
            let [height, header, footer] =
                [page.page.height, page.page.header, page.page.footer].map(i32::from);
            let starts_page = at > 0 && free >= FREE * pitch;
            let end = page.body.last().map_or(0, |line| line.y);
            let lowest = page.pictures.iter().map(|picture| picture.bottom).max().unwrap_or(end);
            free = (height - footer).saturating_sub(end.max(lowest));
            for picture in page.pictures {
                budget.memory(size_of::<Group>())?;
                let is_over = |line: &&TextLine| line.y <= picture.top + pitch / 2;
                let last = page.body.iter().take_while(is_over).last().map_or(header, |line| line.y);
                let above = (picture.top - last).max(0);
                pictures.push(Group { pictures: vec![picture], page: at, above, ..Group::default() });
            }
            let over = if at == 0 || starts_page { 0 } else { empty };
            empty = page.end.saturating_sub(end).clamp(0, FREE * pitch);
            if page.body.is_empty() {
                self.end(&mut chain, &mut groups);
                budget.memory(size_of::<Group>())?;
                let shape = self.shape(&[]);
                groups.push(Group { page: at, starts_page: at > 0, shape, ..Group::default() });
                free = i32::MAX;
                continue;
            }
            let mut last = header + 1 - pitch - over;
            for (line_at, line) in page.body.into_iter().enumerate() {
                budget.memory(size_of::<Group>())?;
                let above = line.y.saturating_sub(last).saturating_sub(pitch).clamp(0, 10_000);
                last = line.y;
                let next = Group {
                    above,
                    page: at,
                    starts_page: starts_page && line_at == 0,
                    lines: vec![line],
                    ..Group::default()
                };
                if !chain.last().is_some_and(|last| self.may_go_on(last, &next)) {
                    self.end(&mut chain, &mut groups);
                }
                chain.push(next);
            }
        }
        self.end(&mut chain, &mut groups);
        Ok(if pictures.is_empty() { groups } else { self.put_between(groups, pictures) })
    }

    /// Puts pictures between paragraphs, each above the first one that begins lower than it.
    fn put_between(&self, groups: Vec<Group>, pictures: Vec<Group>) -> Vec<Group> {
        let pitch = self.rule.pitch;
        let mut all: Vec<Group> = Vec::with_capacity(groups.len() + pictures.len());
        let mut pictures = pictures.into_iter().peekable();
        for mut group in groups {
            let y = group.lines.first().map(|line| line.y);
            let is_before = |picture: &Group| {
                let is_higher = |y: i32| picture.pictures[0].top + pitch / 2 < y;
                picture.page < group.page || picture.page == group.page && y.is_none_or(is_higher)
            };
            let mut bottom = None;
            while let Some(mut picture) = pictures.next_if(is_before) {
                if picture.page == group.page {
                    picture.starts_page |= std::mem::take(&mut group.starts_page);
                    bottom = bottom.max(Some(picture.pictures[0].bottom));
                }
                add(&mut all, picture);
            }
            if let (Some(y), Some(bottom)) = (y, bottom) {
                group.above = group.above.min(y - pitch - bottom).max(0);
            }
            // A page with nothing but pictures is not empty.
            if bottom.is_none() || y.is_some() {
                all.push(group);
            }
        }
        pictures.for_each(|picture| add(&mut all, picture));
        all
    }

    /// A line that is a paragraph of its own.
    pub(crate) fn alone(&mut self, line: TextLine) -> Group {
        let lines = vec![line];
        Group { shape: self.shape(&lines), lines, ..Group::default() }
    }

    fn may_go_on(&self, last: &Group, next: &Group) -> bool {
        let ([last], [line]) = (last.lines.as_slice(), next.lines.as_slice()) else { return false };
        !line.is_first
            && !next.starts_page
            && line.is_main == last.is_main
            && next.above <= self.rule.pitch / 2
    }

    /// Joins the lines of a chain that go on in each other.
    fn end(&mut self, chain: &mut Vec<Group>, groups: &mut Vec<Group>) {
        let mut goes_on = self.joints(chain).into_iter();
        let mut is_joined = false;
        let from = groups.len();
        for next in chain.drain(..) {
            // Of a paragraph all lines but the first begin at the same place.
            let is_below = |last: &Group| match (last.lines.as_slice(), next.lines.as_slice()) {
                ([_, second, ..], [line]) => (line.start() - second.start()).abs() <= SAME,
                _ => true,
            };
            match groups.last_mut().filter(|last| is_joined && is_below(last)) {
                Some(last) => last.lines.extend(next.lines),
                None => groups.push(next),
            }
            is_joined = goes_on.next().unwrap_or_default();
        }
        for group in &mut groups[from..] {
            group.shape = self.shape(&group.lines);
            if let [_, .., last] = group.lines.as_slice() {
                let end = group.lines.iter().map(TextLine::end).max().unwrap_or_default();
                self.last = Some(Last {
                    start: last.start(),
                    end,
                    is_even: group.shape.alignment == Alignment::Justify,
                });
            }
        }
    }

    /// For each line but the last one of a chain whether it goes on in the next.
    fn joints(&self, chain: &[Group]) -> Vec<bool> {
        let Rule { left, right, .. } = self.rule;
        let lines: Vec<&TextLine> = chain.iter().flat_map(|group| &group.lines).collect();
        let Some(widest) = lines.iter().map(|line| line.end()).max() else { return Vec::new() };
        let is_full = |line: &TextLine, next: &TextLine, limit: i32| {
            let word = next.parts(BLANK).next().and_then(|word| Some(word.last()?.end - word.first()?.x));
            line.end().saturating_add(BLANK).saturating_add(word.unwrap_or_default()) > limit
        };
        let count = |limit: i32| lines.windows(2).filter(|two| is_full(two[0], two[1], limit)).count();
        // Lines end at the margin of the page, or at that of the paragraph before, or at one of their own if most of them do.
        let limit = match self.last {
            _ if widest - left >= (right - left) * 17 / 20 => Some(widest.min(right)),
            Some(last)
                if widest <= last.end + SAME && lines.iter().any(|line| line.start() == last.start) =>
            {
                Some(last.end)
            }
            _ => Some(widest).filter(|&widest| {
                let full = count(widest);
                let is_even = lines[1..].iter().all(|line| (line.start() - lines[1].start()).abs() <= SAME);
                is_even && full >= 2 && full * 10 >= (lines.len() - 1) * 6
            }),
        };
        let tabs: Vec<Vec<i32>> = lines
            .iter()
            .map(|line| line.parts(tab_room(line)).take(3).filter_map(|part| Some(part.first()?.x)).collect())
            .collect();
        (1..lines.len())
            .map(|at| {
                let (line, next) = (lines[at - 1], lines[at]);
                // What stands at places of its own does not go on, but a number may be before a paragraph.
                let is_one = match tabs[at - 1].as_slice() {
                    [_] => true,
                    [_, start] => (next.start() - start).abs() <= SAME,
                    _ => false,
                };
                let is_parted = line.cells.last().is_some_and(|cell| cell.letter == PARTED);
                is_one
                    && tabs[at].len() == 1
                    && [line, next].iter().all(|line| has_words(line))
                    && !is_item(next)
                    && (is_parted || limit.is_some_and(|limit| is_full(line, next, limit)))
            })
            .collect()
    }

    /// Along which edges the lines of a paragraph stand.
    fn shape(&self, lines: &[TextLine]) -> Shape {
        let Rule { left, right, .. } = self.rule;
        let width = right - left;
        let [Some(first), Some(last)] = [lines.first(), lines.last()] else {
            return Shape { left, right, first: left, alignment: Alignment::Left };
        };
        let is_near = |one: i32, other: i32| (one - other).abs() <= SAME;
        let is_centred = |line: &TextLine| {
            is_near((line.start() + line.end()) / 2, (left + right) / 2) && line.start() > left + 2 * SAME
        };
        let widest = lines.iter().map(TextLine::end).max().unwrap_or(right);
        let is_alone = first.parts(tab_room(first)).nth(1).is_none();
        if lines.iter().all(is_centred) && is_alone {
            let alignment = Alignment::Center;
            return Shape { alignment, first: left, left, right: right.max(widest) };
        }
        if let [line] = lines {
            let is_right = is_near(line.end(), right) && line.start() - left > width / 3 && is_alone;
            if is_right {
                return Shape { alignment: Alignment::Right, first: left, left, right: line.end() };
            }
            let start = line.start();
            return Shape { alignment: Alignment::Left, first: start, left: start, right: right.max(widest) };
        }
        // Two lines alone do not tell a margin of their own.
        let ends_at = |end: i32| lines[..lines.len() - 1].iter().all(|line| is_near(line.end(), end));
        let is_known = |end: i32| {
            is_near(end, right) || self.last.is_some_and(|last| last.is_even && is_near(end, last.end))
        };
        let is_even = ends_at(widest) && (lines.len() > 2 || is_known(widest));
        let has_own = is_even || lines.len() > 2 && right - widest > width * 3 / 20 || widest > right;
        Shape {
            alignment: if is_even { Alignment::Justify } else { Alignment::Left },
            first: first.start(),
            left: last.start(),
            right: if has_own && !is_near(widest, right) { widest } else { right },
        }
    }
}
