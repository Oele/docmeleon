//! The control words for how characters and paragraphs look.

use docmeleon_core::{How, Length, Unit, What};
use docmeleon_packing::language;
use docmeleon_text::{
    Alignment, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position, Strike, TabKind, TabLeader,
    Underline,
};

use super::{Writer, twips};

/// A length in units that a control word has 32 bits for.
fn in_units(length: Length, unit: Unit) -> i32 {
    length.in_units(unit).clamp(i64::from(-i32::MAX), i64::from(i32::MAX)) as i32
}

impl Writer<'_> {
    /// Something that is on or off. Off is said only where something else may have it on.
    fn switch(&mut self, word: &str, on: Option<bool>, all: bool) {
        match on {
            Some(true) => self.out.word(word),
            Some(false) if all => self.out.number(word, 0),
            _ => {}
        }
    }

    /// What is said of characters, after a `\plain`; with `all` also what is as it is after that.
    pub(super) fn chars(&mut self, chars: &CharProps, all: bool) {
        if let Some(name) = &chars.font
            && let Some(&number) = self.font_numbers.get(&(name.clone(), false))
        {
            self.out.number("f", number);
        }
        if let Some(size) = chars.size {
            self.out.number("fs", in_units(size, Unit::HALF_POINT).max(1));
        }
        self.switch("b", chars.bold, all);
        self.switch("i", chars.italic, all);
        self.switch("outl", chars.outline, all);
        self.switch("shad", chars.shadow, all);
        self.switch("v", chars.hidden, all);
        match chars.underline {
            None => {}
            Some(Underline::None) if !all => {}
            Some(kind) => self.out.word(match kind {
                Underline::None => "ulnone",
                Underline::Words => "ulw",
                Underline::Double => "uldb",
                Underline::Thick => "ulth",
                Underline::Dotted => "uld",
                Underline::Dashed => "uldash",
                Underline::DashDot => "uldashd",
                Underline::DashDotDot => "uldashdd",
                Underline::Wave => "ulwave",
                _ => "ul",
            }),
        }
        match chars.strike {
            Some(Strike::Single) => self.out.word("strike"),
            Some(Strike::Double) => self.out.number("striked", 1),
            Some(Strike::None) if all => self.out.number("strike", 0),
            _ => {}
        }
        match chars.capitals {
            Some(Capitals::All) => self.out.word("caps"),
            Some(Capitals::Small) => self.out.word("scaps"),
            Some(Capitals::None) if all => self.out.number("caps", 0),
            _ => {}
        }
        if let Some(color) = chars.color {
            let number = self.color(color);
            if number != 0 || all {
                self.out.number("cf", number);
            }
        }
        if let Some(color) = chars.background {
            let number = self.color(color);
            if number != 0 || all {
                self.out.number("chcbpat", number);
            }
        }
        match chars.position {
            Some(Position::Super) => self.out.word("super"),
            Some(Position::Sub) => self.out.word("sub"),
            Some(Position::Raised(by)) => {
                let n = in_units(by, Unit::HALF_POINT);
                self.out.number(if n < 0 { "dn" } else { "up" }, n.abs());
            }
            Some(Position::Normal) if all => self.out.word("nosupersub"),
            _ => {}
        }
        if let Some(spacing) = chars.spacing.filter(|&spacing| spacing != Length::ZERO || all) {
            // Old programs know only the first.
            self.out.number("expnd", in_units(spacing, Unit::QUARTER_POINT));
            self.out.number("expndtw", twips(spacing));
        }
        if let Some(name) = &chars.language {
            match language::number(name) {
                Some(number) => self.out.number("lang", number.into()),
                None => self.lose(What::Language, How::Dropped),
            }
        }
    }

    /// What is said of a paragraph, after a `\pard`; with `all` also what is as it is after that.
    pub(super) fn paras(&mut self, paras: &ParaProps, all: bool) {
        match paras.alignment {
            Some(Alignment::Left) if !all => {}
            Some(alignment) => self.out.word(match alignment {
                Alignment::Left => "ql",
                Alignment::Center => "qc",
                Alignment::Right => "qr",
                Alignment::Justify => "qj",
            }),
            None => {}
        }
        for (word, length) in [
            ("li", paras.left),
            ("ri", paras.right),
            ("fi", paras.first_line),
            ("sb", paras.above),
            ("sa", paras.below),
        ] {
            if let Some(length) = length.filter(|&length| length != Length::ZERO || all) {
                self.out.number(word, twips(length));
            }
        }
        self.switch("contextualspace", paras.none_between_same, all);
        if let Some(spacing) = paras.line_spacing.filter(|&spacing| spacing != LineSpacing::default() || all)
        {
            let (n, is_multiple) = match spacing {
                LineSpacing::Multiple(Lines::ONE) => (0, true),
                // 0 would be one line.
                LineSpacing::Multiple(lines) => (lines.in_parts(240).clamp(1, i32::MAX as u32) as i32, true),
                LineSpacing::AtLeast(length) => (twips(length).max(1), false),
                LineSpacing::Exactly(length) => (-twips(length).max(1), false),
            };
            self.out.number("sl", n);
            self.out.number("slmult", is_multiple.into());
        }
        self.switch("keep", paras.keep_together, all);
        self.switch("keepn", paras.keep_with_next, all);
        self.switch("pagebb", paras.page_break_before, all);
        match paras.widow_control {
            Some(true) => self.out.word("widctlpar"),
            Some(false) => self.out.word("nowidctlpar"),
            None => {}
        }
        match paras.outline_level {
            Some(level @ 1..=9) => self.out.number("outlinelevel", i32::from(level) - 1),
            Some(0) if all => self.out.number("outlinelevel", 9),
            Some(0) | None => {}
            Some(_) => self.lose(What::ParagraphFormat, How::Dropped),
        }
        match paras.right_to_left {
            Some(true) => self.out.word("rtlpar"),
            Some(false) if all => self.out.word("ltrpar"),
            _ => {}
        }
        for tab in paras.tabs.iter().flatten() {
            match tab.kind {
                TabKind::Left | TabKind::Bar => {}
                TabKind::Center => self.out.word("tqc"),
                TabKind::Right => self.out.word("tqr"),
                TabKind::Decimal => self.out.word("tqdec"),
            }
            match tab.leader {
                TabLeader::None => {}
                TabLeader::Dots => self.out.word("tldot"),
                TabLeader::MiddleDots => self.out.word("tlmdot"),
                TabLeader::Hyphens => self.out.word("tlhyph"),
                TabLeader::Line => self.out.word("tlul"),
                TabLeader::ThickLine => self.out.word("tlth"),
                TabLeader::Equals => self.out.word("tleq"),
                _ => self.lose(What::ParagraphFormat, How::Dropped),
            }
            self.out.number(if tab.kind == TabKind::Bar { "tb" } else { "tx" }, twips(tab.position));
        }
    }
}
