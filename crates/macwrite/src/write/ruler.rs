//! What paragraphs have, as a ruler has it.

use super::*;

impl<'a> Writer<'a> {
    /// Counts what paragraphs do not have in MacWrite.
    pub(super) fn count_paras(&mut self, props: &ParaProps) {
        let is_length = |length: Option<Length>| length.is_some_and(|length| length != Length::ZERO);
        let has = [
            is_length(props.above),
            is_length(props.below),
            props.keep_together == Some(true),
            props.keep_with_next == Some(true),
            props.outline_level.is_some_and(|level| level > 0),
            props.right_to_left == Some(true),
        ];
        for _ in has.into_iter().filter(|&has| has) {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
    }

    /// A place from the left edge of the section's text, as a ruler has it.
    pub(super) fn dots(&self, at: Length) -> i32 {
        let Page { margins, gutter, .. } = &self.page;
        (margins.left + *gutter + at - ORIGIN).in_units(self.across).clamp(-32_000, 32_000) as i32
    }

    /// The ruler of a paragraph, but for its line spacing. If it has so many tabs, the stops that they go to where it has no own
    /// ones are in it.
    pub(super) fn ruler_of(&mut self, props: &ParaProps, tabs: usize) -> Ruler {
        let left = props.left.unwrap_or_default();
        let first = left + props.first_line.unwrap_or_default();
        let Page { width, margins, gutter, .. } = self.page;
        let right = width - margins.right - margins.left - gutter - props.right.unwrap_or_default();
        let mut stops = Vec::new();
        for tab in props.tabs.iter().flatten() {
            if tab.leader != TabLeader::None {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
            // Text that ends at a decimal tab where it has no point: numbers do as at a right one. A place below 0 is
            // a decimal tab's, so there is none at 0 or before it.
            let at = self.dots(tab.position);
            let (stop, how) = match tab.kind {
                TabKind::Left => (Some(at), None),
                TabKind::Center => (Some(at), Some(How::Approximated)),
                TabKind::Right => (Some(-at), Some(How::Approximated)),
                TabKind::Decimal => (Some(-at), None),
                TabKind::Bar => (None, Some(How::Dropped)),
            };
            let stop = stop.filter(|_| at > 0 && stops.len() < MOST_TABS);
            if let Some(how) = if stop.is_none() { Some(How::Dropped) } else { how } {
                self.lose(What::ParagraphFormat, how);
            }
            stops.extend(stop);
        }
        if let Some(each) = self.document.default_tab.filter(|&each| each > Length::ZERO && tabs > 0) {
            let last = props.tabs.iter().flatten().map(|tab| tab.position).max().unwrap_or(first).max(first);
            // The left edge is a stop for a first line that hangs out, also before other stops.
            let edge = Some(left).filter(|&left| left > first);
            let next = (last.smallest().max(0) / each.smallest() + 1) * each.smallest();
            let more = (0..tabs as i64).map(|n| Length::from_smallest(next + n * each.smallest()));
            let more = edge.into_iter().chain(more.skip_while(|&at| edge.is_some_and(|edge| at <= edge)));
            let more = more.map(|at| self.dots(at)).filter(|&at| at > 0 && at < self.dots(right));
            stops.extend(more.take(tabs.min(MOST_TABS - stops.len())).collect::<Vec<_>>());
        }
        let dots = |at: Length| self.dots(at) as i16;
        Ruler {
            left: dots(left),
            first: dots(first),
            right: dots(right),
            alignment: match props.alignment.unwrap_or_default() {
                Along::Left => Alignment::Left,
                Along::Center => Alignment::Center,
                Along::Right => Alignment::Right,
                Along::Justify => Alignment::Justify,
            },
            spacing: 0,
            six_lines: false,
            tabs: stops.into_iter().map(|stop| stop as i16).collect(),
        }
    }

    /// Gives a ruler the line spacing that is nearest, for letters of this size.
    pub(super) fn spacing(&mut self, ruler: &mut Ruler, spacing: LineSpacing, size: u8) {
        let half_lines = |length: Length| {
            let line = (Length::points(size.into()).smallest() * 6 / 5).max(1);
            (length.smallest().max(0) * 2 + line / 2) / line
        };
        let (halves, is_exact) = match spacing {
            LineSpacing::Multiple(lines) => {
                let halves = lines.in_parts(2);
                (halves.into(), Lines::new(halves, 2) == lines)
            }
            LineSpacing::AtLeast(length) => {
                let halves = half_lines(length);
                (halves, halves <= 2)
            }
            LineSpacing::Exactly(length) => {
                let sixths = [12, 18, 24].map(Length::points);
                if let Some(n) = sixths.iter().position(|&sixth| sixth == length) {
                    (ruler.spacing, ruler.six_lines) = (n as u16, true);
                    return;
                }
                (half_lines(length), false)
            }
        };
        ruler.spacing = (halves - 2).clamp(0, 2) as u16;
        if !is_exact || !(2..=4).contains(&halves) && matches!(spacing, LineSpacing::Multiple(_)) {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
    }
}
