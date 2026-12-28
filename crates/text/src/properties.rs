//! What can be said of characters and of paragraphs.

use std::sync::Arc;

use docmeleon_core::{Color, Length, divide};

use crate::Borders;

/// Makes a struct of properties that each may be said or not.
macro_rules! properties {
    ($(#[$about:meta])* $name:ident { $($(#[$field_about:meta])* $field:ident: $type:ty,)* }) => {
        $(#[$about])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
        pub struct $name {
            $($(#[$field_about])* pub $field: Option<$type>,)*
        }

        impl $name {
            /// Whether nothing is said.
            pub fn is_empty(&self) -> bool {
                $(self.$field.is_none())&&*
            }

            /// What is said here, and where nothing is, what `base` says.
            #[must_use]
            pub fn over(&self, base: &$name) -> $name {
                $name { $($field: self.$field.clone().or_else(|| base.$field.clone()),)* }
            }

            /// What has to be said over `base` to get the same as this. What neither says is as in `unsaid`, and
            /// where this says nothing it means that too.
            #[must_use]
            pub fn beyond(&self, base: &$name, unsaid: &$name) -> $name {
                $name { $($field: {
                    let own = self.$field.as_ref().or(unsaid.$field.as_ref());
                    let below = base.$field.as_ref().or(unsaid.$field.as_ref());
                    if own == below { None } else { own.cloned() }
                },)* }
            }

            /// What is said here and is not what `base` says already.
            #[must_use]
            pub fn without(&self, base: &$name) -> $name {
                $name { $($field: self.$field.clone().filter(|own| base.$field.as_ref() != Some(own)),)* }
            }

            /// The properties that `by` says anything of as they are here, and the others as in `otherwise`.
            #[must_use]
            pub fn where_said(&self, by: &$name, otherwise: &$name) -> $name {
                $name { $($field: {
                    if by.$field.is_some() { self.$field.clone() } else { otherwise.$field.clone() }
                },)* }
            }
        }
    };
}

properties! {
    /// How characters look.
    CharProps {
        /// The font's name.
        font: Arc<str>,
        /// The size of the letters.
        size: Length,
        /// Bold.
        bold: bool,
        /// Italic.
        italic: bool,
        /// Lines below.
        underline: Underline,
        /// Lines through.
        strike: Strike,
        /// Only the outline of the letters.
        outline: bool,
        /// A shadow.
        shadow: bool,
        /// Small letters shown as capitals.
        capitals: Capitals,
        /// Not shown.
        hidden: bool,
        /// The letters' colour.
        color: Color,
        /// The colour behind them.
        background: Color,
        /// On the line, or above or below it.
        position: Position,
        /// Room between letters beyond their own, or less if negative.
        spacing: Length,
        /// Letters that fit stand closer together (kerning), from this size on. Zero: at no size.
        kerning: Length,
        /// The language, by its name of today: "nl-NL".
        language: Arc<str>,
    }
}

properties! {
    /// How a paragraph stands. Lengths count from the edges of the text, not of the paper.
    ParaProps {
        /// Along which edges its lines are.
        alignment: Alignment,
        /// Its left edge.
        left: Length,
        /// Its right edge, from that of the text to the left.
        right: Length,
        /// Where the first line starts, from the paragraph's own left edge; negative for one that hangs out.
        first_line: Length,
        /// Room above.
        above: Length,
        /// Room below.
        below: Length,
        /// No room above and below between it and a paragraph of the same style.
        none_between_same: bool,
        /// From line to line.
        line_spacing: LineSpacing,
        /// Its own tab stops, by position from the edge of the text.
        tabs: Vec<TabStop>,
        /// All lines on one page.
        keep_together: bool,
        /// On one page with the next paragraph.
        keep_with_next: bool,
        /// It starts a page.
        page_break_before: bool,
        /// No single line of it alone on a page.
        widow_control: bool,
        /// The level of a heading, counted from 1; 0 for text.
        outline_level: u8,
        /// It goes from right to left.
        right_to_left: bool,
        /// The lines around it.
        borders: Borders,
        /// The colour behind it.
        background: Color,
        /// Words may be parted at the end of a line, if the program does that.
        hyphenation: bool,
    }
}

/// Lines below text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Underline {
    /// None.
    #[default]
    None,
    /// One line.
    Single,
    /// One line below words, not below the spaces between them.
    Words,
    /// Two lines.
    Double,
    /// One thick line.
    Thick,
    /// Dots.
    Dotted,
    /// Dashes.
    Dashed,
    /// Dashes and dots.
    DashDot,
    /// Dashes, each with two dots.
    DashDotDot,
    /// A wave.
    Wave,
}

/// Lines through text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Strike {
    /// None.
    #[default]
    None,
    /// One.
    Single,
    /// Two.
    Double,
}

/// Small letters shown as capitals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Capitals {
    /// As they are.
    #[default]
    None,
    /// As capitals.
    All,
    /// As smaller capitals.
    Small,
}

/// Where letters stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Position {
    /// On the line.
    #[default]
    Normal,
    /// Superscript: higher and smaller, as the program does it.
    Super,
    /// Subscript.
    Sub,
    /// So much higher in their own size, or lower if negative.
    Raised(Length),
}

/// Along which edges lines are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// The left one.
    #[default]
    Left,
    /// In the middle.
    Center,
    /// The right one.
    Right,
    /// Both.
    Justify,
}

/// A number of lines, in 1/19,200 of one: whole for the 240ths of Word, the 256ths of WordPerfect, percents and halves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Lines(u32);

impl Lines {
    /// One line.
    pub const ONE: Lines = Lines(19_200);

    /// `n` parts of which `per_line` make a line.
    pub fn new(n: u32, per_line: u32) -> Lines {
        let parts = divide(i128::from(n) * i128::from(Lines::ONE.0), i128::from(per_line.max(1)));
        Lines(u32::try_from(parts).unwrap_or(u32::MAX))
    }

    /// How many parts it is of which `per_line` make a line.
    pub fn in_parts(self, per_line: u32) -> u32 {
        let parts = divide(i128::from(self.0) * i128::from(per_line), i128::from(Lines::ONE.0));
        u32::try_from(parts).unwrap_or(u32::MAX)
    }
}

/// From line to line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineSpacing {
    /// So many times the height of the line's own letters.
    Multiple(Lines),
    /// That height, but not less than this.
    AtLeast(Length),
    /// Exactly this, whatever the letters.
    Exactly(Length),
}

impl Default for LineSpacing {
    fn default() -> LineSpacing {
        LineSpacing::Multiple(Lines::ONE)
    }
}

/// A tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TabStop {
    /// Where, from the edge of the text.
    pub position: Length,
    /// What the text does there.
    pub kind: TabKind,
    /// What fills the room before it.
    pub leader: TabLeader,
}

/// What text does at a tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabKind {
    /// Starts there.
    #[default]
    Left,
    /// Has its middle there.
    Center,
    /// Ends there.
    Right,
    /// Has its decimal point there.
    Decimal,
    /// No stop, but an upright line.
    Bar,
}

/// What fills the room before a tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TabLeader {
    /// Nothing.
    #[default]
    None,
    /// Dots.
    Dots,
    /// Dots at half the height of the letters.
    MiddleDots,
    /// Hyphens.
    Hyphens,
    /// A line.
    Line,
    /// A thick line.
    ThickLine,
    /// Equals signs.
    Equals,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_said_and_what_is_not() {
        let style = CharProps { bold: Some(true), size: Some(Length::points(12)), ..CharProps::default() };
        let plain = CharProps { bold: Some(false), size: Some(Length::points(10)), ..CharProps::default() };
        // Text that says nothing means what is meant when nothing is said, whatever its style says.
        let text = CharProps { italic: Some(true), ..CharProps::default() };
        let beyond = text.beyond(&style, &plain);
        let expected = CharProps {
            bold: Some(false),
            italic: Some(true),
            size: Some(Length::points(10)),
            ..CharProps::default()
        };
        assert_eq!(beyond, expected);
        assert_eq!(beyond.over(&style).over(&plain), text.over(&plain));
        assert!(style.beyond(&style, &plain).is_empty());
        // And here it means that the style says it.
        assert_eq!(text.without(&style), text);
        assert!(style.without(&style).is_empty());
    }

    #[test]
    fn lines_are_exact() {
        for (n, per_line) in [(360, 240), (115, 100), (3, 2), (300, 256), (1, 240)] {
            assert_eq!(Lines::new(n, per_line).in_parts(per_line), n);
        }
        assert_eq!(Lines::new(3, 2), Lines::new(360, 240));
        assert_eq!(Lines::new(u32::MAX, 1), Lines(u32::MAX));
    }
}
