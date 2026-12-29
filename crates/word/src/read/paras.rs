//! What a file says of paragraphs.

use docmeleon_core::Length;
use docmeleon_text::{Alignment, Border, Borders, Own, ParaProps, Sides, TabStop};

use crate::mirrored;

/// A line around something, with the room before it, as a file says it: also that there is none.
pub type Side = (Option<Border>, Length);

/// Tab stops that a paragraph adds, or takes away from what is below it: in order, and one in each place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tabs(Vec<(Length, Option<TabStop>)>);

impl Tabs {
    /// Adds more. Of what is said of one place the last holds, as it does for LibreOffice.
    pub fn add(&mut self, more: impl IntoIterator<Item = (Length, Option<TabStop>)>) {
        self.0.extend(more);
        // The newest first, which stay so within a place.
        self.0.reverse();
        self.0.sort_by_key(|(place, _)| *place);
        self.0.dedup_by_key(|(place, _)| *place);
    }
}

/// What is said of a paragraph. Left is where lines start, also in a text that goes from right to left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paras {
    /// Without tab stops and lines, and with an alignment for text that goes from left to right.
    pub props: ParaProps,
    /// Tab stops that it adds or takes away.
    pub tabs: Tabs,
    /// The lines above, at the right, below, at the left and between.
    pub borders: [Option<Side>; 5],
    /// Whether the room above and below is up to Word, whatever is said of it.
    pub automatic: [Option<bool>; 2],
    /// The frame that it is in.
    pub frame: Frame,
}

/// What is said of a frame that text stands in, beside the rest or above and below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    /// Whether it stands at the left, in the middle or at the right on the paper. A place in numbers is as good as the left.
    pub at: Option<Alignment>,
    /// It has a width of its own, and is not as wide as its text.
    pub has_width: Option<bool>,
}

impl Frame {
    /// None, whatever is below it.
    pub const NONE: Frame = Frame { at: Some(Alignment::Left), has_width: Some(false) };

    fn over(self, base: Frame) -> Frame {
        Frame { at: self.at.or(base.at), has_width: self.has_width.or(base.has_width) }
    }

    /// Where lines in it stand that start at the left of it: a frame that is as wide as its text has no room beside them, so they are
    /// where the frame is. That is how Word puts the number of a page in the middle or at the right.
    pub fn alignment(self) -> Option<Alignment> {
        self.at
            .filter(|at| matches!(at, Alignment::Center | Alignment::Right) && self.has_width != Some(true))
    }
}

impl Paras {
    /// With all that it does not say as `base` has it.
    pub fn over(&self, base: &Paras) -> Paras {
        let mut tabs = base.tabs.clone();
        tabs.add(self.tabs.0.iter().copied());
        let mut borders = self.borders;
        borders.iter_mut().zip(base.borders).for_each(|(own, base)| *own = own.or(base));
        let automatic = [0, 1].map(|side| self.automatic[side].or(base.automatic[side]));
        let frame = self.frame.over(base.frame);
        Paras { props: self.props.over(&base.props), tabs, borders, automatic, frame }
    }

    /// How many tab stops it says something of.
    pub fn tab_count(&self) -> usize {
        self.tabs.0.len()
    }

    /// What it says, in the model's terms, over what is `below` it: `full` is both together.
    pub fn beyond(&self, below: &Paras, full: &Paras) -> ParaProps {
        let mut props = self.props.clone();
        if !self.tabs.0.is_empty() {
            props.tabs = Some(full.tab_stops());
        }
        if self.borders != [None; 5] {
            props.borders = Some(full.lines());
        }
        let own = [&mut props.above, &mut props.below];
        for (side, (own, there)) in own.into_iter().zip([full.props.above, full.props.below]).enumerate() {
            let is_said = own.is_some() || self.automatic[side].is_some();
            if is_said && full.automatic[side] == Some(true) {
                *own = Some(super::room::SHARED);
            } else if is_said {
                // The length that was said before it was up to Word.
                *own = own.or(there.filter(|_| below.automatic[side] == Some(true)));
            }
        }
        let [is_right, was_right] = [full, below].map(|paras| paras.props.right_to_left == Some(true));
        if is_right != was_right {
            // What is below it holds for the other side.
            let ParaProps { left, right, alignment, .. } = full.props.clone();
            props.left = Some(left.unwrap_or_default());
            props.right = Some(right.unwrap_or_default());
            props.alignment = Some(alignment.unwrap_or_default());
        }
        if is_right {
            std::mem::swap(&mut props.left, &mut props.right);
            props.alignment = props.alignment.map(mirrored);
        }
        let [framed, was_framed] = [full, below].map(Paras::alignment_of_frame);
        if framed != was_framed || (framed.is_some() && props.alignment.is_some()) {
            let own = full.props.alignment.unwrap_or_default();
            props.alignment = framed.or(Some(if is_right { mirrored(own) } else { own }));
        }
        props
    }

    /// Where its lines are because its frame is there, on the paper.
    pub fn alignment_of_frame(&self) -> Option<Alignment> {
        let is_at_start = matches!(self.props.alignment, None | Some(Alignment::Left | Alignment::Justify));
        self.frame.alignment().filter(|_| is_at_start)
    }

    /// Marks a paragraph or a style that comes to this, if its room is up to Word.
    pub fn mark_room(&self, own: &mut Vec<Own>) {
        super::room::mark(own, self.automatic.map(|is_so| is_so == Some(true)));
    }

    fn tab_stops(&self) -> Vec<TabStop> {
        self.tabs.0.iter().filter_map(|(_, stop)| *stop).collect()
    }

    fn lines(&self) -> Borders {
        let [top, right, bottom, left, between] = self.borders.map(Option::unwrap_or_default);
        Borders {
            sides: Sides { top: top.0, right: right.0, bottom: bottom.0, left: left.0 },
            between: between.0,
            room: Sides { top: top.1, right: right.1, bottom: bottom.1, left: left.1 },
        }
    }
}

/// What a paragraph says of its sides that is in no list, though its style is: it stands as if the style were in none. `with` is what
/// the style comes to, `bare` the same without what the list says, and `all` what is said of all text.
pub fn without_list(bare: &Paras, with: &Paras, all: &Paras) -> ParaProps {
    let of = |paras: &Paras| {
        let ParaProps { left, right, first_line, .. } = paras.over(all).props;
        let [left, right, first_line] = [left, right, first_line].map(|n| Some(n.unwrap_or_default()));
        ParaProps { left, right, first_line, ..ParaProps::default() }
    };
    of(bare).without(&of(with))
}

#[cfg(test)]
mod tests {
    use docmeleon_text::TabKind;

    use super::*;

    /// Of what is said of one place the last holds, and what a paragraph says goes before what is below it.
    #[test]
    fn the_last_tab_stop_in_a_place_holds() {
        let at = |n: i64, kind| TabStop { position: Length::twips(n), kind, ..TabStop::default() };
        let add = |all: &[(i64, Option<TabKind>)]| {
            let mut paras = Paras::default();
            paras.tabs.add(all.iter().map(|&(n, kind)| (Length::twips(n), kind.map(|kind| at(n, kind)))));
            paras
        };
        let (left, right) = (Some(TabKind::Left), Some(TabKind::Right));
        let below = add(&[(3, left), (1, left), (1, right), (2, left), (2, None), (4, left)]);
        assert_eq!(below.tab_stops(), [at(1, TabKind::Right), at(3, TabKind::Left), at(4, TabKind::Left)]);
        let all = add(&[(4, None), (3, None), (3, right)]).over(&below);
        assert_eq!(all.tab_stops(), [at(1, TabKind::Right), at(3, TabKind::Right)]);
    }
}
