//! What a file says of paragraphs.

use docmeleon_core::Length;
use docmeleon_text::{Border, Borders, ParaProps, Sides, TabStop};

use crate::mirrored;

/// A line around something, with the room before it, as a file says it: also that there is none.
pub type Side = (Option<Border>, Length);

/// What is said of a paragraph. Left is where lines start, also in a text that goes from right to left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paras {
    /// Without tab stops and lines, and with an alignment for text that goes from left to right.
    pub props: ParaProps,
    /// Tab stops that it adds or takes away.
    pub tabs: Vec<(Length, Option<TabStop>)>,
    /// The lines above, at the right, below, at the left and between.
    pub borders: [Option<Side>; 5],
}

impl Paras {
    /// With all that it does not say as `base` has it.
    pub fn over(&self, base: &Paras) -> Paras {
        let mut tabs = base.tabs.clone();
        tabs.retain(|(place, _)| !self.tabs.iter().any(|(own, _)| own == place));
        tabs.extend(self.tabs.iter().cloned());
        let mut borders = self.borders;
        borders.iter_mut().zip(base.borders).for_each(|(own, base)| *own = own.or(base));
        Paras { props: self.props.over(&base.props), tabs, borders }
    }

    /// How many tab stops it says something of.
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// What it says, in the model's terms, over what is `below` it: `full` is both together.
    pub fn beyond(&self, below: &Paras, full: &Paras) -> ParaProps {
        let mut props = self.props.clone();
        if !self.tabs.is_empty() {
            props.tabs = Some(full.tab_stops());
        }
        if self.borders != [None; 5] {
            props.borders = Some(full.lines());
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
        props
    }

    fn tab_stops(&self) -> Vec<TabStop> {
        let mut stops: Vec<TabStop> = self.tabs.iter().filter_map(|(_, stop)| *stop).collect();
        stops.sort_by_key(|stop| stop.position);
        stops.dedup_by_key(|stop| stop.position);
        stops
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
