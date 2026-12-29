//! What control words say of characters, paragraphs, rows and pages.

use std::collections::BTreeMap;
use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, Unit, What};
use docmeleon_packing::language;
use docmeleon_text::{
    Alignment, Border, BorderKind, Capitals, CellJoin, CharProps, Column, Columns, LineSpacing, Lines,
    NumberKind, Own, Page, ParaProps, Position, RowHeight, Section, SectionStart, Sides, Strike, TabKind,
    TabLeader, TabStop, Underline, VerticalAlign,
};
use docmeleon_word::read::room;

use super::story::RowProps;
use super::{Dest, Reader};
use crate::kept::{self, Kept};
use crate::numbers;

/// How characters look, as far as the file has said it since the last `\plain`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Chars {
    pub(super) props: CharProps,
    /// The number of the font, which says what bytes mean.
    pub(super) font: Option<i32>,
    pub(super) style: Option<i32>,
    /// It was taken out of the text while changes were tracked.
    pub(super) is_deleted: bool,
    /// Superscript or subscript, or neither.
    script: Option<Position>,
    /// How far it is raised. RTF says it beside the other, and what says one leaves the other as it is.
    raised: Option<Length>,
}

/// Which font holds for which letters, as far as the file has said it since the last `\plain`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Fonts {
    /// The one for the letters of ASCII.
    low: Option<i32>,
    /// The text counts as that of East Asia, and has its font from an `\f` that is only for that.
    is_double: bool,
    /// What the font is for that is named next.
    next: Letters,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Letters {
    #[default]
    All,
    Low,
    High,
    Double,
}

/// What stands before a paragraph, as files without lists say it to who can make it.
#[derive(Clone, Debug, Default)]
pub(super) struct OldNumber {
    /// What it has of its own looks.
    pub(super) chars: CharProps,
    pub(super) font: Option<i32>,
    /// The sign, or what stands before a number and behind it.
    pub(super) text: String,
    pub(super) has_number: bool,
    /// The paragraph goes on in the list, without anything before it.
    pub(super) is_nothing: bool,
}

impl OldNumber {
    pub(super) fn word(&mut self, name: &str, n: Option<i32>) {
        let on = Some(n != Some(0));
        match name {
            "pnf" => self.font = n,
            "pnfs" => {
                let size = n.filter(|n| *n > 0);
                self.chars.size = size.map(|n| Length::new(n.into(), Unit::HALF_POINT));
            }
            "pnb" => self.chars.bold = on,
            "pni" => self.chars.italic = on,
            "pnlvlcont" => self.is_nothing = true,
            "pncard" | "pndec" | "pnucltr" | "pnucrm" | "pnlcltr" | "pnlcrm" | "pnord" | "pnordt" => {
                self.has_number = true;
            }
            _ => {}
        }
    }
}

/// How paragraphs stand, as far as the file has said it since the last `\pard`.
#[derive(Clone, Debug, Default)]
pub(super) struct Para {
    said: ParaProps,
    /// Groups in each other have the same until one says more.
    tabs: Arc<Vec<TabStop>>,
    /// What is said of the next tab stop.
    tab: TabStop,
    spacing: Option<i32>,
    is_multiple: bool,
    pub(super) style: Option<i32>,
    /// Which list it is an item of, and of which level.
    pub(super) list: Option<i32>,
    pub(super) level: Option<i32>,
    /// What stands before it in a file without lists.
    pub(super) number: Option<Arc<OldNumber>>,
    pub(super) in_table: bool,
    pub(super) nesting: usize,
    /// Where it stands, if that is not in the flow of the text.
    frame: Kept,
    /// The lines around it.
    borders: Kept,
    /// What is behind it.
    shading: Kept,
    /// The room above and below it is up to the program.
    auto: [Option<bool>; 2],
}

impl Para {
    /// Whether it says something of what is kept by this key, be it that there is none.
    pub(super) fn says(&self, key: &str) -> bool {
        (key == kept::FRAME.key && !self.frame.is_empty())
            || (key == kept::BORDERS.key && !self.borders.is_empty())
            || (key == kept::SHADING.key && !self.shading.is_empty())
            || (key == room::KEY && self.auto != [None; 2])
    }

    /// What it says that only RTF has.
    pub(super) fn own(&self) -> Vec<Own> {
        // The model has what it can say.
        let (borders, shading) = (self.borders.lines().colored(), self.shading.colored());
        let rest = |kept: Kept, is_all: bool| if is_all { Kept::default() } else { kept };
        let all = [
            (&self.frame, &kept::FRAME),
            (&rest(borders, self.borders.borders().1), &kept::BORDERS),
            (&rest(shading, self.shading.background().1), &kept::SHADING),
        ];
        let mut own: Vec<Own> =
            all.into_iter().filter(|(kept, _)| !kept.is_empty()).map(|(kept, list)| kept.own(list)).collect();
        room::mark(&mut own, self.auto.map(|is_so| is_so == Some(true)));
        own
    }

    /// Where its lines are because its frame is there: one that is as wide as its text has no room beside them. In a table it is
    /// all of that which is in the frame.
    fn alignment_of_frame(&self) -> Option<Alignment> {
        let has = |name| self.frame.has(name);
        let has_width = self.frame.iter().any(|(name, n)| name == "absw" && n.is_some_and(|n| n != 0));
        let start = if self.said.right_to_left == Some(true) { Alignment::Right } else { Alignment::Left };
        let is_at_start = self.said.alignment.is_none_or(|own| own == start || own == Alignment::Justify);
        if self.frame.is_empty() || self.in_table || has_width || !is_at_start || has("dropcapli") {
            return None;
        }
        // The first page is a right one.
        let is_right = has("posxr") || has("posxo");
        if has("posxc") { Some(Alignment::Center) } else { is_right.then_some(Alignment::Right) }
    }

    pub(super) fn props(&self) -> ParaProps {
        let mut tabs = self.tabs.to_vec();
        tabs.sort_by_key(|tab| tab.position);
        tabs.dedup_by_key(|tab| tab.position);
        let line_spacing = self.spacing.map(|n| match n {
            0 => LineSpacing::default(),
            // A number that is too large for it would come back as another. This is some 200,000 lines.
            n if self.is_multiple => LineSpacing::Multiple(Lines::new(n.unsigned_abs().min(50_000_000), 240)),
            1.. => LineSpacing::AtLeast(Length::twips(n.into())),
            n => LineSpacing::Exactly(-Length::twips(n.into())),
        });
        let room = |side: usize, said| if self.auto[side] == Some(true) { Some(room::SHARED) } else { said };
        ParaProps {
            alignment: self.alignment_of_frame().or(self.said.alignment),
            above: room(0, self.said.above),
            below: room(1, self.said.below),
            tabs: (!tabs.is_empty()).then_some(tabs),
            line_spacing,
            borders: (!self.borders.is_empty()).then(|| self.borders.borders().0),
            background: (!self.shading.is_empty()).then(|| self.shading.background().0),
            ..self.said.clone()
        }
    }
}

/// Which line the words about lines are of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edge {
    None,
    /// Of the paragraph, which keeps for itself which one.
    Paragraph,
    Top,
    Right,
    Bottom,
    Left,
}

/// What a file says of pages.
#[derive(Clone, Debug, Default)]
pub(super) struct SectionProps {
    start: Option<SectionStart>,
    width: Option<Length>,
    height: Option<Length>,
    top: Option<Length>,
    right: Option<Length>,
    bottom: Option<Length>,
    left: Option<Length>,
    gutter: Option<Length>,
    header: Option<Length>,
    footer: Option<Length>,
    columns: Option<u16>,
    gap: Option<Length>,
    line: bool,
    align: VerticalAlign,
    page_numbers: NumberKind,
    is_titled: bool,
    first_page: Option<u32>,
    pub(super) restart: Option<()>,
    /// What the model has no place for.
    pub(super) kept: Kept,
    /// What is said of its columns by their numbers: how wide each is, and the room after it.
    widths: BTreeMap<i32, [Option<i32>; 2]>,
    /// The column that is spoken of.
    column: Option<i32>,
}

/// Word has at most 45 columns on a page.
const MOST_COLUMNS: i32 = 100;

impl SectionProps {
    /// The memory that this takes, and once more in the document.
    pub(super) fn size(&self) -> usize {
        2 * 64 * (self.widths.len() + self.kept.iter().count())
    }

    /// Whether some columns have widths of their own, but not all that there are. One column is as wide as the page.
    pub(super) fn has_lost_widths(&self) -> bool {
        self.count() > 1 && !self.widths.is_empty() && !self.has_widths()
    }

    fn has_widths(&self) -> bool {
        self.count() > 1
            && (1..=self.count()).all(|n| self.widths.get(&n).is_some_and(|column| column[0].is_some()))
    }

    /// The columns, if they are not all as wide.
    fn uneven(&self, gap: Length) -> Vec<Column> {
        if !self.has_widths() {
            return Vec::new();
        }
        let twips = |n: i32| Length::twips(n.into());
        let columns = self.widths.range(1..=self.count()).map(|(&n, [width, room])| Column {
            width: width.map_or(Length::ZERO, twips),
            gap: if n == self.count() { Length::ZERO } else { room.map_or(gap, twips) },
        });
        columns.collect()
    }

    fn count(&self) -> i32 {
        self.columns.unwrap_or(1).max(1).into()
    }

    /// The section, where `document` holds for what is not said.
    pub(super) fn section(&self, document: &SectionProps) -> Section {
        let twips = |n| Length::twips(n);
        let page = Page {
            width: self.width.or(document.width).unwrap_or(twips(12_240)),
            height: self.height.or(document.height).unwrap_or(twips(15_840)),
            margins: Sides {
                top: self.top.or(document.top).unwrap_or(twips(1440)),
                right: self.right.or(document.right).unwrap_or(twips(1800)),
                bottom: self.bottom.or(document.bottom).unwrap_or(twips(1440)),
                left: self.left.or(document.left).unwrap_or(twips(1800)),
            },
            gutter: self.gutter.or(document.gutter).unwrap_or(Length::ZERO),
            header: self.header.unwrap_or(twips(720)),
            footer: self.footer.unwrap_or(twips(720)),
        };
        let gap = self.gap.unwrap_or(twips(720));
        let columns = Columns { count: self.count() as u16, gap, line: self.line, uneven: self.uneven(gap) };
        let mut kept = self.kept.clone();
        // Words that say nothing without another.
        let (has_lines, has_grid) =
            (kept.has("linemod"), kept.iter().any(|(word, _)| word.starts_with("sectspecify")));
        let has_heading = kept.has("pgnhn");
        kept.retain(|word| match word {
            "linex" | "linestarts" | "linerestart" | "lineppage" => has_lines,
            "sectexpand" | "sectlinegrid" => has_grid,
            _ => has_heading || !word.starts_with("pgnhns"),
        });
        Section {
            own: (!kept.is_empty()).then(|| kept.own(&kept::SECTION)).into_iter().collect(),
            align: self.align,
            page_numbers: self.page_numbers,
            start: self.start.unwrap_or_default(),
            page,
            columns,
            first_page: self.restart.map(|()| self.first_page.unwrap_or(1)),
            first_page_differs: self.is_titled,
            ..Section::default()
        }
    }
}

impl Reader {
    fn color_at(&mut self, n: Option<i32>) -> Color {
        let color = usize::try_from(n.unwrap_or(0)).ok().and_then(|n| self.colors.get(n)).copied();
        color.unwrap_or_default()
    }

    pub(super) fn font_name(&self, number: i32) -> Option<Arc<str>> {
        self.fonts.get(&number).map(|font| font.name.clone()).filter(|name| !name.is_empty())
    }

    /// How this text looks. Latin letters may have a font of their own: in text that counts as that of East Asia, and
    /// where no font is said of all letters.
    pub(super) fn chars_of(&self, text: &str) -> Chars {
        let mut chars = self.state.chars.clone();
        let Fonts { low: Some(low), is_double, .. } = self.state.fonts else { return chars };
        if (is_double || chars.font.is_none())
            && !text.contains(|c| c >= '\u{2e80}')
            && let Some(name) = self.font_name(low)
        {
            (chars.font, chars.props.font) = (Some(low), Some(name));
        }
        chars
    }

    /// Takes what a word says of how high characters stand.
    fn place_chars(&mut self, script: Option<Position>, raised: Option<Length>) {
        let chars = &mut self.state.chars;
        (chars.script, chars.raised) = (script.or(chars.script), raised.or(chars.raised));
        let raised = chars.raised.filter(|&by| by != Length::ZERO).map(Position::Raised);
        let script = chars.script.filter(|&script| script != Position::Normal);
        chars.props.position = script.or(raised).or(Some(Position::Normal));
        if script.is_some() && raised.is_some() {
            // In Word both hold.
            self.lose(What::CharacterFormat, How::Approximated);
        }
    }

    /// A word about characters. Whether it was one.
    pub(super) fn char_word(&mut self, name: &str, n: Option<i32>) -> bool {
        let on = n != Some(0);
        let number = n.unwrap_or(0);
        let color = matches!(name, "cf" | "cb" | "chcbpat" | "highlight").then(|| self.color_at(n));
        let underlined = |kind| Some(if on { kind } else { Underline::None });
        let raised = |sign: i64| Some(Length::new(sign * i64::from(n.unwrap_or(6)), Unit::HALF_POINT));
        let props = &mut self.state.chars.props;
        match name {
            "plain" => {
                self.state.chars = Chars { is_deleted: self.state.chars.is_deleted, ..Chars::default() };
                self.state.fonts = Fonts::default();
                self.story().is_plain();
            }
            "loch" => self.state.fonts.next = Letters::Low,
            "hich" => self.state.fonts.next = Letters::High,
            "dbch" => self.state.fonts.next = Letters::Double,
            "af" => {
                let fonts = &mut self.state.fonts;
                if std::mem::take(&mut fonts.next) == Letters::Low {
                    fonts.low = n;
                }
            }
            "f" => {
                let fonts = &mut self.state.fonts;
                fonts.is_double = std::mem::take(&mut fonts.next) == Letters::Double;
                let font = self.font_name(number);
                self.state.chars.font = Some(number);
                if font.is_none() {
                    self.lose(What::Font, How::Dropped);
                }
                self.state.chars.props.font = font;
            }
            "fs" => props.size = n.filter(|&n| n > 0).map(|n| Length::new(n.into(), Unit::HALF_POINT)),
            "cs" => self.state.chars.style = n,
            "b" => props.bold = Some(on),
            "i" => props.italic = Some(on),
            "outl" => props.outline = Some(on),
            "shad" => props.shadow = Some(on),
            "v" => props.hidden = Some(on),
            "strike" => props.strike = Some(if on { Strike::Single } else { Strike::None }),
            "striked" => props.strike = Some(if on { Strike::Double } else { Strike::None }),
            "caps" => props.capitals = Some(if on { Capitals::All } else { Capitals::None }),
            "scaps" => props.capitals = Some(if on { Capitals::Small } else { Capitals::None }),
            "ul" => props.underline = underlined(Underline::Single),
            "ulnone" => props.underline = Some(Underline::None),
            "ulw" => props.underline = underlined(Underline::Words),
            "uldb" | "ululdbwave" => props.underline = underlined(Underline::Double),
            "ulth" => props.underline = underlined(Underline::Thick),
            "uld" | "ulthd" => props.underline = underlined(Underline::Dotted),
            "uldash" | "ulthdash" | "ulldash" | "ulthldash" => {
                props.underline = underlined(Underline::Dashed)
            }
            "uldashd" | "ulthdashd" => props.underline = underlined(Underline::DashDot),
            "uldashdd" | "ulthdashdd" => props.underline = underlined(Underline::DashDotDot),
            "ulwave" | "ulhwave" => props.underline = underlined(Underline::Wave),
            "cf" => props.color = color,
            "cb" | "chcbpat" | "highlight" => props.background = color,
            "super" => self.place_chars(Some(if on { Position::Super } else { Position::Normal }), None),
            "sub" => self.place_chars(Some(if on { Position::Sub } else { Position::Normal }), None),
            "nosupersub" => self.place_chars(Some(Position::Normal), None),
            "up" => self.place_chars(None, raised(1)),
            "dn" => self.place_chars(None, raised(-1)),
            // It is written in twips, five of which make one of these.
            "expnd" => {
                let number = number.clamp(-i32::MAX / 5, i32::MAX / 5);
                props.spacing = Some(Length::new(number.into(), Unit::QUARTER_POINT));
            }
            "kerning" => props.kerning = Some(Length::new(number.max(0).into(), Unit::HALF_POINT)),
            "expndtw" => props.spacing = Some(Length::twips(number.into())),
            // 1024 is text that is not checked, whatever its language.
            "lang" if number != 1024 => {
                props.language = u16::try_from(number).ok().and_then(language::name).map(Arc::from);
                if props.language.is_none() {
                    self.lose(What::Language, How::Dropped);
                }
            }
            "deleted" => self.state.chars.is_deleted = on,
            "embo" | "impr" | "animtext" | "charscalex" | "chshdng" | "chbrdr" | "fittext" | "ulc" if on => {
                self.edge = Edge::None;
                self.lose(What::CharacterFormat, How::Dropped);
            }
            _ => return false,
        }
        true
    }

    /// A word about paragraphs. Whether it was one.
    pub(super) fn para_word(&mut self, name: &str, n: Option<i32>) -> Result<bool, Error> {
        let on = n != Some(0);
        let length = Length::twips(n.unwrap_or(0).into());
        let color = self.color_at(n);
        let para = &mut self.state.para;
        let said = &mut para.said;
        match name {
            "pard" => {
                *para = Para::default();
                self.story().has_pard = true;
            }
            "s" => para.style = n,
            "ls" => para.list = n,
            "ilvl" => para.level = n,
            "intbl" => para.in_table = on,
            "itap" => para.nesting = usize::try_from(n.unwrap_or(1)).unwrap_or(0),
            "ql" => said.alignment = Some(Alignment::Left),
            "qc" => said.alignment = Some(Alignment::Center),
            "qr" => said.alignment = Some(Alignment::Right),
            "qj" => said.alignment = Some(Alignment::Justify),
            "qd" | "qt" | "qk" => {
                said.alignment = Some(Alignment::Justify);
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            "li" | "lin" => said.left = Some(length),
            "ri" | "rin" => said.right = Some(length),
            "fi" => said.first_line = Some(length),
            "sb" => said.above = Some(length),
            "sa" => said.below = Some(length),
            "sbauto" => para.auto[0] = Some(n == Some(1)),
            "saauto" => para.auto[1] = Some(n == Some(1)),
            // What it means is up to the document. See `settle_styles`.
            "hyphpar" => said.hyphenation = Some(on),
            "contextualspace" => said.none_between_same = Some(on),
            "sl" => (para.spacing, para.is_multiple) = (n, false),
            "slmult" => para.is_multiple = n == Some(1),
            "keep" => said.keep_together = Some(on),
            "keepn" => said.keep_with_next = Some(on),
            "pagebb" => said.page_break_before = Some(on),
            "widctlpar" => said.widow_control = Some(on),
            "nowidctlpar" => said.widow_control = Some(false),
            // Counted from 0 there; 9 is text.
            "outlinelevel" => {
                said.outline_level =
                    Some(n.and_then(|n| u8::try_from(n).ok()).filter(|&n| n < 9).map_or(0, |n| n + 1));
            }
            "rtlpar" => said.right_to_left = Some(true),
            "ltrpar" => said.right_to_left = Some(false),
            "tqc" => para.tab.kind = TabKind::Center,
            "tqr" => para.tab.kind = TabKind::Right,
            "tqdec" => para.tab.kind = TabKind::Decimal,
            "tldot" => para.tab.leader = TabLeader::Dots,
            "tlmdot" => para.tab.leader = TabLeader::MiddleDots,
            "tlhyph" => para.tab.leader = TabLeader::Hyphens,
            "tlul" => para.tab.leader = TabLeader::Line,
            "tlth" => para.tab.leader = TabLeader::ThickLine,
            "tleq" => para.tab.leader = TabLeader::Equals,
            "tx" | "tb" => {
                let tab = std::mem::take(&mut para.tab);
                let kind = if name == "tb" { TabKind::Bar } else { tab.kind };
                if Arc::strong_count(&para.tabs) > 1 {
                    // It becomes a copy.
                    self.budget.memory(size_of_val(&para.tabs[..]))?;
                    self.budget.work(para.tabs.len())?;
                }
                self.budget.memory(2 * size_of::<TabStop>())?;
                Arc::make_mut(&mut para.tabs).push(TabStop { position: length, kind, ..tab });
            }
            "brdrt" | "brdrb" | "brdrl" | "brdrr" | "box" | "brdrbtw" | "brdrbar" => {
                self.edge = Edge::Paragraph;
                para.borders.keep_line(name, None);
            }
            "pgbrdrt" | "pgbrdrb" | "pgbrdrl" | "pgbrdrr" => {
                self.edge = Edge::None;
                self.lose(What::Section, How::Dropped);
            }
            "brdrcf" | "cbpat" | "cfpat" => {
                let n = match color {
                    Color::Auto => None,
                    Color::Rgb(rgb) => {
                        let [red, green, blue] = rgb.to_bytes();
                        Some(i32::from_be_bytes([0, red, green, blue]))
                    }
                };
                if name != "brdrcf" {
                    para.shading.keep(&kept::SHADING, name, n);
                } else if self.edge == Edge::Paragraph {
                    para.borders.keep_line(name, n);
                }
            }
            _ if name.starts_with("brdr") || name == "brsp" => {
                return Ok(self.edge != Edge::Paragraph || para.borders.keep_line(name, n));
            }
            "shading" if !on => para.shading.retain(|word| word != name),
            _ if para.shading.keep(&kept::SHADING, name, n) => {}
            "abslock" | "absnoovrlp" if !on => {}
            _ => return Ok(para.frame.keep(&kept::FRAME, name, n)),
        }
        Ok(true)
    }

    fn row(&mut self) -> &mut RowProps {
        let is_nested = self.state.dest == Dest::RowProps;
        let story = self.story();
        if is_nested { &mut story.nested_row } else { &mut story.row }
    }

    /// A word about tables. Whether it was one.
    pub(super) fn table_word(&mut self, name: &str, n: Option<i32>) -> Result<bool, Error> {
        let number = n.unwrap_or(0);
        let length = Length::twips(number.into());
        let nesting = self.state.para.nesting.max(2);
        match name {
            "cell" => return self.end_cell(1).map(|()| true),
            "row" => return self.end_row(1).map(|()| true),
            "nestcell" => return self.end_cell(nesting).map(|()| true),
            "nestrow" => return self.end_row(nesting).map(|()| true),
            "cellx" => {
                self.budget.memory(2 * size_of::<super::story::CellProps>())?;
                let row = self.row();
                let cell = std::mem::take(&mut row.cell);
                row.cells.push(super::story::CellProps { right: length, ..cell });
                self.edge = Edge::None;
                return Ok(true);
            }
            "clcbpat" => {
                let color = self.color_at(n);
                self.row().cell.fill = color;
                return Ok(true);
            }
            _ if name.starts_with("clbrdr") => {
                self.is_thick = false;
                self.edge = match name {
                    "clbrdrt" => Edge::Top,
                    "clbrdrr" => Edge::Right,
                    "clbrdrb" => Edge::Bottom,
                    "clbrdrl" => Edge::Left,
                    _ => Edge::None,
                };
                return Ok(true);
            }
            "trbrdrt" | "trbrdrr" | "trbrdrb" | "trbrdrl" | "trbrdrh" | "trbrdrv" => {
                self.edge = Edge::None;
                self.row().has_borders = true;
            }
            _ if name.starts_with("brdr") => return Ok(self.border_word(name, n)),
            _ => {}
        }
        let row = self.row();
        match name {
            "trowd" => *row = RowProps::default(),
            "trql" => row.alignment = Alignment::Left,
            "trqc" => row.alignment = Alignment::Center,
            "trqr" => row.alignment = Alignment::Right,
            "trleft" => row.left = length,
            "trgaph" => row.gap = length,
            "trpaddt" => row.padding.by.top = length,
            "trpaddr" => row.padding.by.right = length,
            "trpaddb" => row.padding.by.bottom = length,
            "trpaddl" => row.padding.by.left = length,
            // Only then it is in twips, and holds.
            "trpaddft" => row.padding.holds.top = number == 3,
            "trpaddfr" => row.padding.holds.right = number == 3,
            "trpaddfb" => row.padding.holds.bottom = number == 3,
            "trpaddfl" => row.padding.holds.left = number == 3,
            // Of one cell. The specification has it the other way, but in the files of Word `t` is the left and `l` the top.
            "clpadl" => row.cell.padding.by.top = length,
            "clpadr" => row.cell.padding.by.right = length,
            "clpadb" => row.cell.padding.by.bottom = length,
            "clpadt" => row.cell.padding.by.left = length,
            "clpadfl" => row.cell.padding.holds.top = number == 3,
            "clpadfr" => row.cell.padding.holds.right = number == 3,
            "clpadfb" => row.cell.padding.holds.bottom = number == 3,
            "clpadft" => row.cell.padding.holds.left = number == 3,
            "trrh" => {
                row.height = match number {
                    0 => RowHeight::Auto,
                    1.. => RowHeight::AtLeast(length),
                    _ => RowHeight::Exactly(-length),
                }
            }
            "trhdr" => row.heading = true,
            "trkeep" => row.keep_together = true,
            "clmrg" => row.cell.goes_on = true,
            "clvmgf" => row.cell.join = CellJoin::First,
            "clvmrg" => row.cell.join = CellJoin::WithAbove,
            "clvertalt" => row.cell.align = VerticalAlign::Top,
            "clvertalc" => row.cell.align = VerticalAlign::Middle,
            "clvertalb" => row.cell.align = VerticalAlign::Bottom,
            _ if ["tpos", "tph", "tpv"].iter().any(|start| name.starts_with(start)) => row.has_place = true,
            _ => return Ok(name.starts_with("clbrdr") || name.starts_with("trbrdr")),
        }
        Ok(true)
    }

    /// A word about a line. Whether it was one.
    fn border_word(&mut self, name: &str, n: Option<i32>) -> bool {
        let edge = self.edge;
        let color = self.color_at(n);
        let was_thick = self.is_thick;
        let borders = &mut self.row().cell.borders;
        let border = match edge {
            // Lines of paragraphs and rows are counted as lost where they are named.
            Edge::None => {
                return !matches!(name, "brdrt" | "brdrb" | "brdrl" | "brdrr" | "brdrbtw" | "brdrbar");
            }
            Edge::Paragraph => return false,
            Edge::Top => &mut borders.top,
            Edge::Right => &mut borders.right,
            Edge::Bottom => &mut borders.bottom,
            Edge::Left => &mut borders.left,
        };
        let kind = match name {
            "brdrw" => {
                let width = Length::twips(n.unwrap_or(0).into());
                border.get_or_insert_default().width = if was_thick { width + width } else { width };
                return true;
            }
            "brdrcf" => {
                border.get_or_insert_default().color = color;
                return true;
            }
            "brdrnone" | "brdrnil" | "brdrtbl" => {
                *border = None;
                // What is still said of it is of no line.
                self.edge = Edge::None;
                return true;
            }
            "brdrsp" => return true,
            "brdrt" | "brdrb" | "brdrl" | "brdrr" | "brdrbtw" | "brdrbar" => {
                self.edge = Edge::None;
                return false;
            }
            "brdrs" | "brdrth" | "brdrhair" => Some(BorderKind::Single),
            "brdrdb" => Some(BorderKind::Double),
            "brdrdot" => Some(BorderKind::Dotted),
            "brdrdash" | "brdrdashsm" => Some(BorderKind::Dashed),
            _ => None,
        };
        // A thick line is twice as wide as is said.
        let is_thick = name == "brdrth";
        let before = border.unwrap_or_default();
        let width = if is_thick { before.width + before.width } else { before.width };
        *border = Some(Border { kind: kind.unwrap_or_default(), width, ..before });
        self.is_thick = is_thick;
        if kind.is_none() {
            self.lose(What::Table, How::Approximated);
        }
        true
    }

    /// A word about pages. Whether it was one.
    pub(super) fn page_word(&mut self, name: &str, n: Option<i32>) -> Result<bool, Error> {
        let number = n.unwrap_or(0);
        let length = Some(Length::twips(number.into()));
        let count = u32::try_from(number).ok();
        let (pages, section) = (&mut self.pages, &mut self.section);
        if let Some(kind) = numbers::of_pages(name) {
            section.kept.keep(&kept::SECTION, "pgndec", None);
            section.page_numbers = kind;
            return Ok(true);
        }
        match name {
            "paperw" => pages.width = length,
            "paperh" => pages.height = length,
            "margt" => pages.top = length,
            "margr" => pages.right = length,
            "margb" => pages.bottom = length,
            "margl" => pages.left = length,
            "gutter" => pages.gutter = length,
            // 1 is what all have.
            "pgnstart" => self.first_page = count.filter(|&n| n != 1),
            "sectd" => *section = SectionProps::default(),
            "sbknone" => section.start = Some(SectionStart::Continuous),
            "sbkcol" => section.start = Some(SectionStart::Column),
            "sbkpage" => section.start = Some(SectionStart::Page),
            "sbkeven" => section.start = Some(SectionStart::EvenPage),
            "sbkodd" => section.start = Some(SectionStart::OddPage),
            "pgwsxn" => section.width = length,
            "pghsxn" => section.height = length,
            "margtsxn" => section.top = length,
            "margrsxn" => section.right = length,
            "margbsxn" => section.bottom = length,
            "marglsxn" => section.left = length,
            "guttersxn" => section.gutter = length,
            "headery" => section.header = length,
            "footery" => section.footer = length,
            "cols" => section.columns = u16::try_from(number).ok(),
            "colsx" => section.gap = length,
            "linebetcol" => section.line = true,
            "titlepg" => section.is_titled = true,
            "pgnrestart" => section.restart = Some(()),
            "pgnstarts" => section.first_page = count,
            "colno" => {
                section.column = n.filter(|n| (1..=MOST_COLUMNS).contains(n));
                section.widths.extend(section.column.map(|n| (n, [None; 2])));
            }
            "colw" | "colsr" => {
                if let Some(column) = section.column.and_then(|n| section.widths.get_mut(&n)) {
                    column[usize::from(name == "colsr")] = Some(number);
                }
            }
            "linemod" | "pgnhn" if n == Some(0) => section.kept.retain(|word| word != name),
            "vertalt" | "vertalc" | "vertalb" | "vertal" => {
                section.kept.keep(&kept::SECTION, "vertalt", None);
                section.align = match name {
                    "vertalt" => VerticalAlign::Top,
                    "vertalc" => VerticalAlign::Middle,
                    _ => VerticalAlign::Bottom,
                };
            }
            _ => {
                self.has_own_numbers |= match name {
                    "sftnstart" => number != 1,
                    "sftnbj" | "sftntj" | "sftnrstcont" | "sftnnar" => false,
                    _ => name.starts_with("sftn"),
                };
                let is_known = section.kept.keep(&kept::SECTION, name, n);
                // What is kept is instead of what the model has.
                if section.kept.has("vertalj") {
                    section.align = VerticalAlign::Top;
                }
                if section.kept.has_page_numbers() {
                    section.page_numbers = NumberKind::Decimal;
                }
                return Ok(is_known);
            }
        }
        Ok(true)
    }
}
