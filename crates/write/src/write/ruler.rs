//! What paragraphs have, as a file has it.

use super::*;

impl<'a> Writer<'a> {
    /// Counts what paragraphs do not have in Write.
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

    /// How far a place of the section is from the left margin of all of the file.
    fn past_left(&self, at: Length) -> Length {
        self.page.margins.left + self.page.gutter - self.first_left + at
    }

    /// A tab stop, if it can be one there.
    pub(super) fn stop(&self, at: Length) -> Option<u16> {
        let at = self.past_left(at).in_units(Unit::TWIP);
        u16::try_from(at).ok().filter(|&at| at > 0 && at < 0x7fff)
    }

    /// The ruler of a paragraph, but for its line spacing. If it has so many tabs, the stops that they go to where it has no own
    /// ones are in it.
    pub(super) fn ruler_of(&mut self, props: &ParaProps, tabs: usize) -> Ruler {
        let left = props.left.unwrap_or_default();
        let first = props.first_line.unwrap_or_default();
        let mut stops: Vec<Stop> = Vec::new();
        for tab in props.tabs.iter().flatten() {
            if tab.leader != TabLeader::None {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
            // Text that ends at a decimal tab where it has no point: numbers do as at a right one.
            let (is_decimal, how) = match tab.kind {
                TabKind::Left => (Some(false), None),
                TabKind::Center => (Some(false), Some(How::Approximated)),
                TabKind::Right => (Some(true), Some(How::Approximated)),
                TabKind::Decimal => (Some(true), None),
                TabKind::Bar => (None, Some(How::Dropped)),
            };
            let at = self.stop(tab.position).filter(|_| stops.len() < MOST_STOPS);
            let stop = at.zip(is_decimal).map(|(at, is_decimal)| Stop { at, is_decimal });
            if let Some(how) = if stop.is_none() { Some(How::Dropped) } else { how } {
                self.lose(What::ParagraphFormat, how);
            }
            stops.extend(stop);
        }
        if tabs > 0 {
            let last = stops.iter().map(|stop| stop.at).max();
            let each = self
                .document
                .default_tab
                .filter(|&each| each > Length::ZERO && each != Length::twips(EACH_STOP.into()));
            // For a first line that hangs out other programs have a stop at the left edge. One that is nearly there will do, and so
            // will those that Write has by itself after the last one.
            let edge = if first < Length::ZERO { self.stop(left) } else { None };
            let is_near = |edge: u16| stops.iter().any(|stop| stop.at.abs_diff(edge) < 72);
            let is_there = |edge: u16| {
                each.is_none() && edge.is_multiple_of(EACH_STOP) && last.is_none_or(|last| last < edge)
            };
            let mut more: Vec<u16> =
                edge.into_iter().filter(|&edge| !is_near(edge) && !is_there(edge)).collect();
            if let Some(each) = each {
                let last = props.tabs.iter().flatten().map(|tab| tab.position).max();
                let last = last.unwrap_or(left + first).max(left + first);
                let next = (last.smallest().max(0) / each.smallest() + 1) * each.smallest();
                let right = self.page.width - self.page.margins.right - self.page.margins.left;
                let next = (0..tabs as i64).map(|n| Length::from_smallest(next + n * each.smallest()));
                more.extend(next.filter(|&at| at < right).filter_map(|at| self.stop(at)));
            }
            more.truncate(tabs.min(MOST_STOPS - stops.len()));
            stops.extend(more.into_iter().map(|at| Stop { at, is_decimal: false }));
        }
        stops.sort_by_key(|stop| stop.at);
        stops.dedup_by_key(|stop| stop.at);
        let twips = |at: Length| at.in_units(Unit::TWIP).clamp(-31_000, 31_000) as i16;
        // A header's edges are those of the paper, and the text's those of the first section.
        let [left, right] = if self.band.is_some() {
            [self.first_left + left, self.first_right + props.right.unwrap_or_default()]
        } else {
            let right = self.page.margins.right - self.first_right + props.right.unwrap_or_default();
            [self.past_left(left), right]
        };
        Ruler {
            alignment: match props.alignment.unwrap_or_default() {
                Along::Left => Alignment::Left,
                Along::Center => Alignment::Center,
                Along::Right => Alignment::Right,
                Along::Justify => Alignment::Justify,
            },
            left: twips(left),
            right: twips(right),
            first: twips(first),
            band: self.band,
            stops,
            ..Ruler::default()
        }
    }

    /// The nearest of the three line spacings that Write has, for letters of this size.
    pub(super) fn spacing(&mut self, spacing: LineSpacing, size: u8) -> i16 {
        let half_lines = |length: Length| {
            let line = (Length::new(size.into(), Unit::HALF_POINT).smallest() * 6 / 5).max(1);
            (length.smallest().max(0) * 2 + line / 2) / line
        };
        let (halves, is_exact) = match spacing {
            LineSpacing::Multiple(lines) => {
                let halves = lines.in_parts(2);
                (halves.into(), docmeleon_text::Lines::new(halves, 2) == lines)
            }
            LineSpacing::AtLeast(length) => {
                let halves = half_lines(length);
                (halves, halves <= 2)
            }
            LineSpacing::Exactly(length) => (half_lines(length), false),
        };
        if !is_exact || !(2..=4).contains(&halves) && matches!(spacing, LineSpacing::Multiple(_)) {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        120 * halves.clamp(2, 4) as i16
    }
}
