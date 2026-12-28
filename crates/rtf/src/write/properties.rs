//! The control words for how characters and paragraphs look.

use docmeleon_core::{How, Length, Unit, What};
use docmeleon_packing::language;
use docmeleon_text::{
    Alignment, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position, Strike, TabKind, TabLeader,
    Underline,
};
use docmeleon_word::write::paras;

use super::{Writer, twips};

/// A length in units that a control word has 32 bits for.
fn in_units(length: Length, unit: Unit) -> i32 {
    length.in_units(unit).clamp(i64::from(-i32::MAX), i64::from(i32::MAX)) as i32
}

/// Whether to say that something is `off`, as it is after a `\plain` or a `\pard`: always if there is no `style`, and
/// else where that says otherwise. By the specification it goes without saying there too, but in LibreOffice 26.2 the
/// capitals of a style stay.
fn says<T, P: PartialEq>(style: Option<&T>, off: &P, of: impl Fn(&T) -> &Option<P>) -> bool {
    style.is_none_or(|style| of(style).as_ref().is_some_and(|own| own != off))
}

impl Writer<'_> {
    /// Something that is on or off.
    fn switch<T>(
        &mut self,
        word: &str,
        on: Option<bool>,
        style: Option<&T>,
        of: impl Fn(&T) -> &Option<bool>,
    ) {
        match on {
            Some(true) => self.out.word(word),
            Some(false) if says(style, &false, of) => self.out.number(word, 0),
            _ => {}
        }
    }

    /// What is said of characters, after a `\plain`.
    pub(super) fn chars(&mut self, chars: &CharProps, style: Option<&CharProps>) {
        if let Some(name) = &chars.font
            && let Some(&number) = self.font_numbers.get(&(name.clone(), false))
        {
            self.out.number("f", number);
        }
        if let Some(size) = chars.size {
            let (size, is_same) = paras::size(size, [1, i32::MAX.into()]);
            if !is_same {
                self.lose(What::CharacterFormat, How::Approximated);
            }
            self.out.number("fs", size as i32);
        }
        self.switch("b", chars.bold, style, |c| &c.bold);
        self.switch("i", chars.italic, style, |c| &c.italic);
        self.switch("outl", chars.outline, style, |c| &c.outline);
        self.switch("shad", chars.shadow, style, |c| &c.shadow);
        self.switch("v", chars.hidden, style, |c| &c.hidden);
        match chars.underline {
            None => {}
            Some(Underline::None) if !says(style, &Underline::None, |c| &c.underline) => {}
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
            Some(Strike::None) if says(style, &Strike::None, |c| &c.strike) => self.out.number("strike", 0),
            _ => {}
        }
        match chars.capitals {
            Some(Capitals::All) => self.out.word("caps"),
            Some(Capitals::Small) => self.out.word("scaps"),
            Some(Capitals::None) if says(style, &Capitals::None, |c| &c.capitals) => {
                self.out.number("caps", 0)
            }
            _ => {}
        }
        if let Some(color) = chars.color {
            let number = self.color(color);
            if number != 0 || says(style, &color, |c| &c.color) {
                self.out.number("cf", number);
            }
        }
        if let Some(color) = chars.background {
            let number = self.color(color);
            if number != 0 || says(style, &color, |c| &c.background) {
                self.out.number("chcbpat", number);
            }
        }
        // RTF has two things for it. What the style says of the one does not end with the other.
        let of_style = style.map(|style| style.position);
        let is_script = matches!(chars.position, Some(Position::Super | Position::Sub));
        let is_normal = chars.position == Some(Position::Normal);
        if matches!(of_style, Some(Some(Position::Raised(_)))) && (is_script || is_normal)
            || of_style.is_none() && is_normal
        {
            self.out.number("up", 0);
        }
        if matches!(of_style, Some(Some(Position::Super | Position::Sub)))
            && matches!(chars.position, Some(Position::Raised(_)))
        {
            self.out.word("nosupersub");
        }
        match chars.position {
            Some(Position::Super) => self.out.word("super"),
            Some(Position::Sub) => self.out.word("sub"),
            Some(Position::Raised(by)) => {
                let n = in_units(by, Unit::HALF_POINT);
                self.out.number(if n < 0 { "dn" } else { "up" }, n.abs());
            }
            Some(Position::Normal) if says(style, &Position::Normal, |c| &c.position) => {
                self.out.word("nosupersub")
            }
            _ => {}
        }
        let is_said = |spacing: &Length| *spacing != Length::ZERO || says(style, spacing, |c| &c.spacing);
        if let Some(spacing) = chars.spacing.filter(is_said) {
            // Old programs know only the first.
            self.out.number("expnd", in_units(spacing, Unit::QUARTER_POINT));
            self.out.number("expndtw", twips(spacing));
        }
        let is_said = |size: &Length| *size != Length::ZERO || says(style, size, |c| &c.kerning);
        if let Some(size) = chars.kerning.filter(is_said) {
            let least = i32::from(size > Length::ZERO);
            self.out.number("kerning", in_units(size, Unit::HALF_POINT).max(least));
        }
        if let Some(name) = &chars.language {
            match language::number(name) {
                Some(number) => self.out.number("lang", number.into()),
                None => self.lose(What::Language, How::Dropped),
            }
        }
    }

    /// What is said of a paragraph, after a `\pard`.
    pub(super) fn paras(&mut self, paras: &ParaProps, style: Option<&ParaProps>) {
        match paras.alignment {
            Some(Alignment::Left) if !says(style, &Alignment::Left, |p| &p.alignment) => {}
            Some(alignment) => self.out.word(match alignment {
                Alignment::Left => "ql",
                Alignment::Center => "qc",
                Alignment::Right => "qr",
                Alignment::Justify => "qj",
            }),
            None => {}
        }
        type Of = fn(&ParaProps) -> &Option<Length>;
        let lengths: [(&str, Of); 5] = [
            ("li", |p| &p.left),
            ("ri", |p| &p.right),
            ("fi", |p| &p.first_line),
            ("sb", |p| &p.above),
            ("sa", |p| &p.below),
        ];
        for (word, of) in lengths {
            if let Some(length) =
                of(paras).filter(|&length| length != Length::ZERO || says(style, &length, of))
            {
                self.out.number(word, twips(length));
            }
        }
        self.switch("contextualspace", paras.none_between_same, style, |p| &p.none_between_same);
        let is_said = |spacing: &LineSpacing| {
            *spacing != LineSpacing::default() || says(style, spacing, |p| &p.line_spacing)
        };
        if let Some(spacing) = paras.line_spacing.filter(is_said) {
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
        self.switch("keep", paras.keep_together, style, |p| &p.keep_together);
        self.switch("keepn", paras.keep_with_next, style, |p| &p.keep_with_next);
        self.switch("pagebb", paras.page_break_before, style, |p| &p.page_break_before);
        match paras.widow_control {
            Some(true) => self.out.word("widctlpar"),
            Some(false) => self.out.word("nowidctlpar"),
            None => {}
        }
        match paras.outline_level {
            Some(level @ 1..=9) => self.out.number("outlinelevel", i32::from(level) - 1),
            Some(0) if says(style, &0, |p| &p.outline_level) => self.out.number("outlinelevel", 9),
            Some(0) | None => {}
            Some(_) => self.lose(What::ParagraphFormat, How::Dropped),
        }
        match paras.right_to_left {
            Some(true) => self.out.word("rtlpar"),
            Some(false) if says(style, &false, |p| &p.right_to_left) => self.out.word("ltrpar"),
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
