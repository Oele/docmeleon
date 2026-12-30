//! How letters and paragraphs look: what styles, texts, paragraphs and cells say of it.

use std::collections::HashMap;

use docmeleon_core::{Budget, Color, Error, Length, Rgb, Unit};
use docmeleon_packing::windows_font;
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position,
    Sides, Strike, StyleId, TabKind, TabLeader, TabStop, Underline,
};

use crate::syntax::{Item, Kind, Statement, number};

/// Nearly all lengths are in thousandths of an inch.
pub(crate) const MILS: Unit = Unit::per_inch(1000);
/// The number of the shading that is none.
const NO_SHADING: &str = "18";
/// No line is thicker, and no letter larger: that is damage.
const THICKEST: i32 = 200;
const LARGEST: f64 = 1000.0;

pub(crate) fn mils(count: i32) -> Length {
    Length::new(count.into(), MILS)
}

/// Whether the letters of a font are signs.
pub(crate) fn has_signs(font: &str) -> bool {
    windows_font::has_signs(font) || font.contains("Dingbats")
}

/// The colours of a document by their names.
#[derive(Default)]
pub(crate) struct Colors(HashMap<String, Color>);

impl Colors {
    /// Takes a colour: its name with cyan, magenta, yellow and black behind it, each from 0 to 255.
    pub(crate) fn take(&mut self, statement: &Statement, budget: &mut Budget) -> Result<(), Error> {
        let Some(item) = statement.items.iter().find(|item| item.is_text) else { return Ok(()) };
        let part = |at: usize| {
            let part = item.values.get(at).and_then(|value| number(value)).unwrap_or(0);
            255 - part.clamp(0, 255)
        };
        let black = part(3);
        let color = Rgb::from_bytes([0, 1, 2].map(|at| ((part(at) * black + 127) / 255) as u8));
        budget.memory(size_of::<(String, Color)>() + item.word.len())?;
        self.0.insert(item.word.clone(), if color == Rgb::BLACK { Color::Auto } else { Color::Rgb(color) });
        Ok(())
    }

    /// The colour with this name. Those that each document has are known if the file does not say them.
    fn get(&self, name: &str) -> Option<Color> {
        const USUAL: [(&str, [u8; 3]); 7] = [
            ("White", [255, 255, 255]),
            ("Red", [255, 0, 0]),
            ("Green", [0, 255, 0]),
            ("Blue", [0, 0, 255]),
            ("Yellow", [255, 255, 0]),
            ("Magenta", [255, 0, 255]),
            ("Cyan", [0, 255, 255]),
        ];
        if name.is_empty() || name == "Black" && !self.0.contains_key(name) {
            return Some(Color::Auto);
        }
        let usual = || USUAL.iter().find(|usual| usual.0 == name);
        self.0.get(name).copied().or_else(|| usual().map(|usual| Color::Rgb(Rgb::from_bytes(usual.1))))
    }
}

/// What of a statement the document has in another way, or not at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) letters: bool,
    pub(crate) paragraph: bool,
    pub(crate) table: bool,
    pub(crate) change: bool,
}

/// All that holds for a paragraph, or for the paragraphs of a style.
#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    pub(crate) chars: CharProps,
    pub(crate) paras: ParaProps,
    /// Where the first line and the others begin, and the level, which can move both.
    first: i32,
    left: i32,
    level: i32,
    is_moved_by_level: bool,
    /// How much lines are further apart than they would be.
    lead: i32,
    /// It stands in a frame.
    pub(crate) is_framed: bool,
}

impl Look {
    /// Takes what a statement says of letters and paragraphs.
    pub(crate) fn take(&mut self, statement: &Statement, colors: &Colors, level: i32) -> Told {
        let mut told = Told::default();
        // Tab stops are all its own, or all those of the style.
        let mut tabs = Vec::new();
        let mut has_tabs = false;
        let mut edges = Edges::default();
        let mut frame = None;
        for item in statement.items.iter().filter(|item| !item.is_text) {
            if self.letters(item, colors, &mut told) || edges.take(item, colors, &mut told.paragraph) {
                continue;
            }
            let value = item.number();
            match item.word.as_str() {
                "firstIndent" => self.first = value.unwrap_or(self.first),
                "leftIndent" => self.left = value.unwrap_or(self.left),
                "rightIndent" => self.paras.right = value.map(mils),
                "level" => self.level = value.unwrap_or(0).clamp(0, 10),
                "indentToLevel" => self.is_moved_by_level = true,
                "no-indentToLevel" => self.is_moved_by_level = false,
                "justifyLeft" => self.paras.alignment = Some(Alignment::Left),
                "justifyRight" => self.paras.alignment = Some(Alignment::Right),
                "justifyCenter" => self.paras.alignment = Some(Alignment::Center),
                "justifyFull" => self.paras.alignment = Some(Alignment::Justify),
                "preParaSpacing" => self.paras.above = value.map(|value| mils(value.max(0))),
                "postParaSpacing" => self.paras.below = value.map(|value| mils(value.max(0))),
                "lineSpacing" => self.lead = value.unwrap_or(0),
                // Release 4.4.1 has other ways to say it; files with them were not found.
                "lineSpacingMode" => told.paragraph |= value.is_some_and(|mode| mode != 0),
                "keepWith" => self.paras.keep_with_next = Some(true),
                "no-keepWith" => self.paras.keep_with_next = Some(false),
                "block" => self.paras.keep_together = Some(true),
                "no-block" => self.paras.keep_together = Some(false),
                "pageBreak" => self.paras.page_break_before = Some(true),
                "no-pageBreak" => self.paras.page_break_before = Some(false),
                "hyphenate" => self.paras.hyphenation = Some(true),
                "no-hyphenate" => self.paras.hyphenation = Some(false),
                "localTabs" => has_tabs = true,
                "noFrame" => frame = Some(false),
                "xpos" | "ypos" | "width" | "height" | "minHeight" | "maxHeight" | "jumpOver"
                | "background" => {
                    frame = frame.or(Some(true));
                }
                word => {
                    if let Some(stop) = tab(word, &item.values) {
                        tabs.push(stop);
                    }
                }
            }
        }
        if has_tabs || !tabs.is_empty() {
            tabs.sort_by_key(|stop: &TabStop| stop.position);
            tabs.dedup_by_key(|stop| stop.position);
            self.paras.tabs = Some(tabs);
        }
        if let Some((borders, fill)) = edges.whole() {
            self.paras.borders = Some(borders);
            self.paras.background = Some(fill);
        }
        self.is_framed = frame.unwrap_or(self.is_framed);
        self.settle(level);
        told
    }

    /// Works out what goes together: where lines begin, and how far they are apart.
    fn settle(&mut self, level: i32) {
        let moved = if self.is_moved_by_level { self.level * level } else { 0 };
        self.paras.left = Some(mils(self.left.saturating_add(moved)));
        self.paras.first_line = Some(mils(self.first.saturating_sub(self.left)));
        // A line is as high as its font says, some six fifths of the size.
        let height = self.chars.size.unwrap_or(Length::points(12)).scaled(6, 5).in_units(MILS).max(1);
        self.paras.line_spacing = Some(LineSpacing::Multiple(match self.lead {
            0 => Lines::ONE,
            lead => {
                let whole = (height + i64::from(lead)).clamp(height / 2, 10 * height);
                Lines::new((whole * 100 / height) as u32, 100)
            }
        }));
    }

    /// Takes an item that is of letters. Returns whether it was.
    fn letters(&mut self, item: &Item, colors: &Colors, told: &mut Told) -> bool {
        let chars = &mut self.chars;
        let underline = |line: Underline| Some(line);
        match item.word.as_str() {
            "bold" => chars.bold = Some(true),
            "no-bold" => chars.bold = Some(false),
            "italic" => chars.italic = Some(true),
            "no-italic" => chars.italic = Some(false),
            "strikethru" => chars.strike = Some(Strike::Single),
            "no-strikethru" => chars.strike = Some(Strike::None),
            "hidden" => chars.hidden = Some(true),
            "no-hidden" => chars.hidden = Some(false),
            "caps" => chars.capitals = Some(Capitals::All),
            "no-caps" => chars.capitals = Some(Capitals::None),
            "no-underline" => chars.underline = underline(Underline::None),
            "underline" | "underline-no-tabs" => chars.underline = underline(Underline::Single),
            "word-underline" => chars.underline = underline(Underline::Words),
            "double-underline" | "double-underline-no-tabs" | "double-word-underline" => {
                chars.underline = underline(Underline::Double);
            }
            "face" => {
                if let Some(face) = item.values.first().filter(|face| !face.is_empty()) {
                    chars.font = Some(face.as_str().into());
                }
            }
            "size" => {
                let size = item.values.first().and_then(|size| size.parse::<f64>().ok());
                if let Some(size) = size.filter(|size| (1.0..=LARGEST).contains(size)) {
                    chars.size = Some(Length::twips((size * 20.0).round() as i64));
                }
            }
            "position" => {
                chars.position = Some(match item.number() {
                    None | Some(0) => Position::Normal,
                    Some(points) => Position::Raised(Length::points(points.clamp(-500, 500).into())),
                });
            }
            "color" => match item.values.first().map(|name| colors.get(name)) {
                Some(Some(color)) => chars.color = Some(color),
                _ => told.letters = true,
            },
            word if word.eq_ignore_ascii_case("changes") => told.change = true,
            _ => return false,
        }
        true
    }

    /// The looks of a text: its own beyond those of its paragraph's style.
    pub(crate) fn text(&self, statement: &Statement, colors: &Colors) -> (CharProps, Told) {
        let mut own = Look { chars: self.chars.clone(), ..Look::default() };
        let mut told = Told::default();
        for item in statement.items.iter().filter(|item| !item.is_text) {
            own.letters(item, colors, &mut told);
        }
        (own.chars, told)
    }
}

/// The lines around something and what is behind it. They are all there or none.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Edges {
    is_said: bool,
    pub(crate) sides: Sides<Option<Border>>,
    between: Option<Border>,
    room: Sides<Length>,
    pub(crate) fill: Color,
}

impl Edges {
    /// Takes an item that is of lines and shades. Returns whether it was.
    pub(crate) fn take(&mut self, item: &Item, colors: &Colors, told: &mut bool) -> bool {
        let border = || {
            let width = item.number().filter(|&width| width > 0)?;
            let is_double = item.values.get(1).is_some_and(|value| value != "0");
            let color = item.values.get(2).and_then(|name| colors.get(name));
            Some(Border {
                kind: if is_double { BorderKind::Double } else { BorderKind::Single },
                width: mils(width.min(THICKEST)),
                color: color.unwrap_or_default(),
            })
        };
        let room = mils(item.number().unwrap_or(0).clamp(0, 1000));
        match item.word.as_str() {
            "lB" | "leftBorder" => self.sides.left = border(),
            "rB" | "rightBorder" => self.sides.right = border(),
            "tB" | "topBorder" => self.sides.top = border(),
            "bB" | "bottomBorder" => self.sides.bottom = border(),
            "hB" | "horizontal" | "horizontalBorder" => self.between = border(),
            // Between paragraphs beside each other, which there are only in frames.
            "vB" | "verticalBorder" => {}
            "horizontalMargin" => (self.room.left, self.room.right) = (room, room),
            "verticalMargin" => (self.room.top, self.room.bottom) = (room, room),
            "dropShadow" => {
                *told |= item.values.first().is_some_and(|value| value != "0" && value != NO_SHADING)
            }
            "shading" => {
                // Others than none are patterns, of which the numbers are not told: the colour behind them, or else that of the dots.
                if item.values.first().is_some_and(|value| value != NO_SHADING) {
                    let mut names = item.values.iter().skip(1).rev().filter(|name| !name.is_empty());
                    self.fill = names.find_map(|name| colors.get(name)).unwrap_or_default();
                    *told = true;
                }
            }
            _ => return false,
        }
        self.is_said = true;
        true
    }

    fn whole(&self) -> Option<(Borders, Color)> {
        self.is_said
            .then_some((Borders { sides: self.sides, between: self.between, room: self.room }, self.fill))
    }
}

/// A tab stop: where, for one at a sign that sign, and what stands before it.
fn tab(word: &str, values: &[String]) -> Option<TabStop> {
    let (kind, at) = match word {
        "lT" | "leftTab" => (TabKind::Left, 1),
        "cT" | "centerTab" => (TabKind::Center, 1),
        "rT" | "rightTab" => (TabKind::Right, 1),
        "dT" | "decimalTab" => (TabKind::Decimal, 2),
        _ => return None,
    };
    let leader = match values.get(at).and_then(|leader| leader.trim().chars().next()) {
        None => TabLeader::None,
        Some('-') => TabLeader::Hyphens,
        Some('_') => TabLeader::Line,
        Some('=') => TabLeader::Equals,
        Some('·') => TabLeader::MiddleDots,
        Some(_) => TabLeader::Dots,
    };
    Some(TabStop { position: mils(number(values.first()?)?), kind, leader })
}

/// A style, with all that it has from others.
pub(crate) struct Style {
    pub(crate) name: String,
    pub(crate) parent: Option<StyleId>,
    pub(crate) next: Option<StyleId>,
    pub(crate) look: Look,
    pub(crate) told: Told,
}

/// The styles of a document in the order of the file, and which has which name.
#[derive(Default)]
pub(crate) struct Styles {
    pub(crate) all: Vec<Style>,
    names: HashMap<String, StyleId>,
}

impl Styles {
    /// Reads all of them. A style can stand before the one that it is made from.
    pub(crate) fn new(
        statements: &[Statement],
        colors: &Colors,
        level: i32,
        budget: &mut Budget,
    ) -> Result<Styles, Error> {
        let own: Vec<&Statement> = statements.iter().filter(|one| one.kind == Kind::Style).collect();
        let mut names = HashMap::new();
        for (at, statement) in own.iter().enumerate() {
            let name = statement.text().unwrap_or_default();
            budget.memory(size_of::<Style>() + 3 * name.len() + size_of::<(String, StyleId)>())?;
            names.entry(name.to_owned()).or_insert(StyleId(at as u32));
        }
        let find = |name: Option<&str>| name.and_then(|name| names.get(name)).copied();
        let parents: Vec<Option<StyleId>> =
            own.iter().map(|style| find(style.text_after("parent"))).collect();
        let mut looks: Vec<Option<(Look, Told)>> = vec![None; own.len()];
        // Whether it is known that a style comes from itself.
        let mut is_cut = vec![false; own.len()];
        for at in 0..own.len() {
            let mut chain = vec![at];
            while let Some(parent) = parents[chain[chain.len() - 1]].map(|parent| parent.0 as usize) {
                if looks[parent].is_some() {
                    break;
                }
                if chain.contains(&parent) {
                    is_cut[chain[chain.len() - 1]] = true;
                    break;
                }
                budget.work(chain.len())?;
                chain.push(parent);
            }
            while let Some(at) = chain.pop() {
                if looks[at].is_some() {
                    continue;
                }
                let parent =
                    parents[at].filter(|_| !is_cut[at]).and_then(|parent| looks[parent.0 as usize].as_ref());
                let mut look = parent.map_or_else(Look::default, |parent| parent.0.clone());
                budget
                    .memory(look.paras.tabs.as_ref().map_or(0, |tabs| tabs.len() * size_of::<TabStop>()))?;
                let told = look.take(own[at], colors, level);
                looks[at] = Some((look, told));
            }
        }
        let all = own.iter().zip(looks).enumerate().map(|(at, (style, look))| {
            let (look, told) = look.unwrap_or_default();
            Style {
                name: style.text().unwrap_or_default().to_owned(),
                parent: parents[at].filter(|_| !is_cut[at]),
                next: find(style.text_after("nextStyle")),
                look,
                told,
            }
        });
        Ok(Styles { all: all.collect(), names })
    }

    pub(crate) fn find(&self, name: &str) -> Option<StyleId> {
        self.names.get(name).copied()
    }

    /// All that a style says, and nothing for none.
    pub(crate) fn look(&self, id: Option<StyleId>) -> Look {
        id.and_then(|id| self.all.get(id.0 as usize)).map_or_else(Look::default, |style| style.look.clone())
    }
}
