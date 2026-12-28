//! What paragraphs have, as a file has it.

use super::*;
use crate::read;

/// The furthest that something can be.
const FAR: i64 = 31_000;

fn twips(at: Length) -> i16 {
    at.in_units(Unit::TWIP).clamp(-FAR, FAR) as i16
}

impl Writer<'_> {
    /// The ruler of a paragraph of which the biggest letters have this size, in half points.
    pub(super) fn ruler(&mut self, p: &Paragraph, biggest: u8) -> Ruler {
        let id = p.style.map(|id| id.0 as usize);
        let of_style = id.and_then(|id| self.full.get(id)).map(|full| &full.1);
        let number = id.and_then(|id| self.style_numbers.get(id).copied().flatten());
        let number = number.unwrap_or(names::PLAIN_PARAS);
        // What the reader gives for a paragraph that is all in its style.
        let edges = |from: Length| (from != Length::ZERO).then_some(Length::ZERO - from);
        let margins = &self.page.margins;
        let said = |[left, right]: [Option<Length>; 2]| ParaProps {
            left,
            right,
            line_spacing: read::spacing(read::LINE, biggest),
            page_break_before: p.props.page_break_before,
            ..ParaProps::default()
        };
        let is_words = self.is_usual
            && of_style.is_none_or(|paras| *paras == names::looks(number).1)
            && (p.style.is_none() || number != names::PLAIN_PARAS);
        let from_paper = [edges(margins.left), edges(margins.right)];
        let from_margin = p.props == said([None; 2]);
        if is_words && (from_margin || self.band.is_some() && p.props == said(from_paper)) {
            return Ruler {
                style: if number == names::PLAIN_PARAS { Ruler::default().style } else { number },
                char_style: number,
                from_margin: self.band.is_some() && from_margin,
                ..Ruler::default()
            };
        }
        let props = match of_style {
            Some(style) => p.props.over(style),
            None => p.props.clone(),
        };
        let props = props.over(&self.document.default_paras);
        let level = props.outline_level.unwrap_or(0).min(9);
        let ruler = Ruler {
            char_style: number,
            level: if names::heading(number) == Some(level) { 0 } else { level },
            ..self.ruler_of(&props, biggest)
        };
        if (Ruler { is_styled: true, ..ruler.clone() }) == Ruler::default() {
            Ruler::default()
        } else {
            ruler
        }
    }

    /// The ruler for what a paragraph says itself.
    pub(super) fn ruler_of(&mut self, props: &ParaProps, biggest: u8) -> Ruler {
        let (shade, shade_color) = self.shade(props.background);
        for is_lost in [props.right_to_left == Some(true), props.none_between_same == Some(true)] {
            if is_lost {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
        }
        if props.widow_control.unwrap_or(false) != self.out.widow_control {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        Ruler {
            is_styled: false,
            alignment: match props.alignment.unwrap_or_default() {
                Along::Left => Alignment::Left,
                Along::Center => Alignment::Center,
                Along::Right => Alignment::Right,
                Along::Justify => Alignment::Justify,
            },
            keep_together: props.keep_together == Some(true),
            keep_with_next: props.keep_with_next == Some(true),
            from_margin: self.band.is_some(),
            left: twips(props.left.unwrap_or_default()),
            right: twips(props.right.unwrap_or_default()),
            first: twips(props.first_line.unwrap_or_default()),
            spacing: self.spacing(props.line_spacing.unwrap_or_default(), biggest),
            above: twips(props.above.unwrap_or_default()).max(0),
            below: twips(props.below.unwrap_or_default()).max(0),
            stops: self.stops(props.tabs.as_deref().unwrap_or_default()),
            frame: self.frame(props.borders.unwrap_or_default()),
            shade,
            shade_color,
            ..Ruler::default()
        }
    }

    fn stops(&mut self, tabs: &[TabStop]) -> Vec<Stop> {
        let mut stops: Vec<Stop> = Vec::new();
        for tab in tabs {
            let (leader, is_leader) = match tab.leader {
                TabLeader::None => (0, true),
                TabLeader::Dots => (1, true),
                TabLeader::Hyphens => (2, true),
                TabLeader::Line => (3, true),
                TabLeader::MiddleDots => (1, false),
                TabLeader::Equals => (2, false),
                _ => (3, false),
            };
            let kind = match tab.kind {
                TabKind::Left => 0,
                TabKind::Center => 1,
                TabKind::Right => 2,
                TabKind::Decimal => 3,
                TabKind::Bar => 4,
            };
            match stop(tab.position).filter(|_| stops.len() < Ruler::MOST_STOPS) {
                Some(at) => stops.push(Stop { at, kind, leader }),
                None => self.lose(What::ParagraphFormat, How::Dropped),
            }
            if !is_leader {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
        }
        stops.sort_by_key(|stop| stop.at);
        stops
    }

    /// The lines around a paragraph, which are all the same in Word.
    fn frame(&mut self, borders: Borders) -> Frame {
        let Sides { top, right, bottom, left } = borders.sides;
        let sides = [left, right, top, bottom];
        let Some(first) = sides.into_iter().flatten().next() else {
            return Frame::default();
        };
        let line = match (first.kind, first.width.in_units(Unit::QUARTER_POINT)) {
            (BorderKind::Double, _) => 2,
            (_, ..=4) => 0,
            (_, 5..=8) => 1,
            _ => 3,
        };
        let (color, is_that_color) = match first.color {
            Color::Rgb(color) => names::color_number(color),
            Color::Auto => (0, true),
        };
        let is_nearly = !is_that_color
            || sides.into_iter().flatten().any(|side| side != first)
            || !matches!(first.kind, BorderKind::Single | BorderKind::Double)
            || first.width != read::line(line).width
            || borders.between.is_some()
            || borders.room != Sides::default();
        if is_nearly {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        let sides = sides.map(|side| side.is_some());
        Frame {
            sides: if sides == [true; 4] { FrameSides::Box } else { FrameSides::Lines(sides) },
            line,
            color,
        }
    }

    /// How dark it is behind a paragraph, in percents, and the number of the colour of that.
    fn shade(&mut self, color: Option<Color>) -> (u8, u8) {
        let Some(Color::Rgb(wanted)) = color.filter(|&color| color != Color::Rgb(Rgb::WHITE)) else {
            return (0, 0);
        };
        // What a colour lacks of white, and so many percents of each of the seven that is nearest to that.
        let missing =
            |color: Rgb| [color.red, color.green, color.blue].map(|part| f64::from(u16::MAX - part));
        let is_far = |color: Rgb| {
            let parts = missing(color).into_iter().zip(missing(wanted));
            parts.map(|(a, b)| (a - b).powi(2)).sum::<f64>()
        };
        let times = |a: [f64; 3], b: [f64; 3]| a.into_iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let shades = (0..7).map(|number| {
            let whole = missing(names::color(number));
            let percents = (100.0 * times(whole, missing(wanted)) / times(whole, whole)).round();
            ((percents as u8).clamp(1, 100), number)
        });
        let nearest =
            shades.min_by(|a, b| is_far(read::shade(a.0, a.1)).total_cmp(&is_far(read::shade(b.0, b.1))));
        let (percents, number) = nearest.unwrap_or((1, 0));
        if read::shade(percents, number) != wanted {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        (percents, number)
    }

    /// From line to line, for letters of this size at most.
    fn spacing(&mut self, spacing: LineSpacing, biggest: u8) -> i16 {
        let letters = i64::from(biggest) * 10;
        let line = |length: Length| length.in_units(Unit::TWIP).clamp(1, FAR);
        match spacing {
            LineSpacing::Exactly(length) if length > Length::ZERO => line(length) as i16,
            // Letters that are as high as the line are no higher than that.
            LineSpacing::AtLeast(length) if line(length) > letters && length > Length::ZERO => {
                line(length) as i16
            }
            LineSpacing::Multiple(lines) if lines != docmeleon_text::Lines::ONE => {
                self.lose(What::ParagraphFormat, How::Approximated);
                // Programs of today have a fifth of the letters between lines.
                let high = letters.max(20) * i64::from(lines.in_parts(100)) * 6 / 500;
                if high < letters { Ruler::AUTO } else { high.min(FAR) as i16 }
            }
            _ => Ruler::AUTO,
        }
    }
}

/// A tab stop, if it can be one there.
pub(super) fn stop(at: Length) -> Option<u16> {
    u16::try_from(at.in_units(Unit::TWIP)).ok().filter(|&at| at > 0 && at < 0x7fff)
}
