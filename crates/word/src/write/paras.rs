//! What a paragraph has to say in a file, where it stands in Word as it does in the document.

use docmeleon_core::{Color, How, Length, Unit, What};
use docmeleon_text::{Alignment, Borders, LineSpacing, Lines, ParaProps, Sides, TabStop};

use crate::{Lost, mirrored};

/// The farthest that Word's own measures go, 22 inches in twips.
pub const FARTHEST: i64 = 31_680;
/// The largest letters that Word has, in half points: 1638 points.
pub const LARGEST: i64 = 3276;

/// Twips, as far as Word has them.
pub fn twips(length: Length) -> i64 {
    length.in_units(Unit::TWIP).clamp(-FARTHEST, FARTHEST)
}

/// Tells it if something of a paragraph is farther away than Word's measures go.
pub fn tell_too_far(props: &ParaProps, lost: &mut Lost) {
    let ParaProps { left, right, first_line, above, below, .. } = props;
    let line = props.line_spacing.and_then(|spacing| match spacing {
        LineSpacing::AtLeast(length) | LineSpacing::Exactly(length) => Some(length),
        LineSpacing::Multiple(_) => None,
    });
    let lengths = [*left, *right, *first_line, *above, *below, line].into_iter().flatten();
    let tabs = props.tabs.iter().flatten().map(|tab| tab.position);
    let is_too_far = |length: Length| length.in_units(Unit::TWIP).abs() > FARTHEST;
    if lengths.chain(tabs).any(is_too_far) {
        lost.push((What::ParagraphFormat, How::Approximated));
    }
}

/// The size of letters in half points, within what a format has, and whether they keep it. A twip more or less is nobody's choice, but
/// comes from the units of another program.
pub fn size(size: Length, [least, most]: [i64; 2]) -> (i64, bool) {
    let written = size.in_units(Unit::HALF_POINT).clamp(least, most);
    let off = size - Length::new(written, Unit::HALF_POINT);
    (written, off <= Length::twips(1) && off >= -Length::twips(1))
}

/// The same of what cannot be less than nothing.
pub fn room(length: Length) -> i64 {
    twips(length).max(0)
}

/// The tab stops of a paragraph that differ from those that it has `already`: the places where it takes one away, and its own
/// ones, both in order. Of two in one place the first stays, and the loss of the other is told.
pub fn tab_changes<'a>(
    own: &'a [TabStop],
    already: &[TabStop],
    lost: &mut Lost,
) -> (Vec<i64>, Vec<(i64, &'a TabStop)>) {
    let place = |tab: &TabStop| twips(tab.position);
    let mut new: Vec<(i64, &TabStop)> = own.iter().map(|tab| (place(tab), tab)).collect();
    new.sort_by_key(|(at, _)| *at);
    new.dedup_by(|next, first| {
        let is_same = next.0 == first.0;
        if is_same && next.1 != first.1 {
            lost.push((What::ParagraphFormat, How::Dropped));
        }
        is_same
    });
    // Of those that are there the first holds as well.
    let mut there: Vec<(i64, &TabStop)> = already.iter().map(|tab| (place(tab), tab)).collect();
    there.sort_by_key(|(at, _)| *at);
    there.dedup_by_key(|(at, _)| *at);
    let find = |all: &[(i64, &TabStop)], at: i64| all.binary_search_by_key(&at, |(at, _)| *at).ok();
    let gone = there.iter().map(|(at, _)| *at).filter(|&at| find(&new, at).is_none()).collect();
    new.retain(|(at, tab)| find(&there, *at).is_none_or(|k| there[k].1 != *tab));
    (gone, new)
}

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
    props.alignment = props.alignment.map(mirrored);
    props
}

/// What a paragraph or a style has to say to stand as it does in the document, and how it stands then in Word.
///
/// `own` is what it says in the document over what is `below` it there. In the file it has `there`, in Word's sense, before it says
/// anything, with what a `level` of a list says.
pub fn to_say(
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
    fn what_a_list_says_is_not_said_again() {
        let inch = Some(Length::points(72));
        let level = ParaProps { left: inch, first_line: Some(-Length::points(18)), ..ParaProps::default() };
        let nothing = ParaProps::default();
        let own = ParaProps { left: inch, ..ParaProps::default() };
        let (says, then) = to_say(&own, &nothing, &nothing, &level);
        // The document has no word on the first line, so that it starts where the others do.
        assert_eq!(says, ParaProps { first_line: Some(Length::ZERO), ..ParaProps::default() });
        assert_eq!((then.left, then.first_line), (inch, Some(Length::ZERO)));
    }

    #[test]
    fn from_right_to_left() {
        let own =
            ParaProps { right_to_left: Some(true), left: Some(Length::points(9)), ..ParaProps::default() };
        let nothing = ParaProps::default();
        let (says, _) = to_say(&own, &nothing, &nothing, &nothing);
        assert_eq!((says.left, says.right), (None, Some(Length::points(9))));
        assert_eq!(says.alignment, Some(Alignment::Right));
    }
}
