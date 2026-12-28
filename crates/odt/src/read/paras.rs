//! How paragraphs stand, and the lines around things.

use docmeleon_core::{Color, Length};
use docmeleon_packing::xml::Node;
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Break, LineSpacing, Lines, ParaProps, Sides, TabKind, TabLeader,
    TabStop,
};

use super::chars::Look;
use crate::names::Of;
use crate::thickness;
use crate::units::{self, HUNDRED};

/// Along which edge lines are, as the file says it: some of it depends on where the text begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Align {
    Fixed(Alignment),
    Start,
    End,
}

/// How a paragraph stands at a place, put together from the bottom up.
#[derive(Clone, Debug, Default)]
pub(super) struct Stand {
    /// What it comes to.
    pub(super) paras: ParaProps,
    /// On a new page or in a new column.
    pub(super) before: Option<Break>,
    /// What comes after it is.
    pub(super) after: Option<Break>,
    /// The number of the page that it starts.
    pub(super) page_number: Option<u32>,
    align: Option<Align>,
    above: Option<Length>,
    below: Option<Length>,
    left: Option<Length>,
    right: Option<Length>,
    tabs: Option<Vec<TabStop>>,
    lines: Sides<Option<Option<Border>>>,
    room: Sides<Option<Length>>,
    stays_apart: Option<bool>,
    /// It says how much room is between its lines.
    has_leading: bool,
    /// Whether its first letters are large ones, or it has a picture behind it: a document has no place for these.
    has_initial: Option<bool>,
    has_backdrop: Option<bool>,
}

/// The names of properties that each side has.
type SideNames = Sides<&'static str>;
const BORDERS: SideNames =
    Sides { top: "border-top", right: "border-right", bottom: "border-bottom", left: "border-left" };
const WIDTHS: SideNames = Sides {
    top: "border-line-width-top",
    right: "border-line-width-right",
    bottom: "border-line-width-bottom",
    left: "border-line-width-left",
};
const PADDING: SideNames =
    Sides { top: "padding-top", right: "padding-right", bottom: "padding-bottom", left: "padding-left" };

/// Something for each side.
pub(super) fn each<A: Copy, T>(names: Sides<A>, mut get: impl FnMut(A) -> T) -> Sides<T> {
    Sides { top: get(names.top), right: get(names.right), bottom: get(names.bottom), left: get(names.left) }
}

impl Stand {
    /// Puts what an element with properties of paragraphs says over what there is.
    pub(super) fn apply(&mut self, said: &Node<Of>, look: &Look, has_loose_tabs: bool) {
        let fo = |name: &str| said.get_in(Of::Fo, name);
        let of_below = |text: &str, below: Option<Length>| {
            let part = || units::percent(text).map(|part| below.unwrap_or_default().scaled(part, HUNDRED));
            units::length(text).or_else(part)
        };
        let margin = |name: &str, below: Option<Length>| {
            let text = fo(name).or_else(|| fo("margin"));
            text.and_then(|text| of_below(text, below)).or(below)
        };
        self.left = margin("margin-left", self.left);
        self.right = margin("margin-right", self.right);
        self.above = margin("margin-top", self.above);
        self.below = margin("margin-bottom", self.below);
        if let Some(text) = fo("text-indent") {
            self.paras.first_line = of_below(text, self.paras.first_line).or(self.paras.first_line);
        }
        if said.get("auto-text-indent").is_some_and(units::is_true) {
            // The standard says no more than that it goes by the size; so much it is in LibreOffice.
            self.paras.first_line = Some(look.size().scaled(2, 1));
        }
        self.align = match fo("text-align") {
            Some("start") => Some(Align::Start),
            Some("end") => Some(Align::End),
            Some("left") => Some(Align::Fixed(Alignment::Left)),
            Some("right") => Some(Align::Fixed(Alignment::Right)),
            Some("center") => Some(Align::Fixed(Alignment::Center)),
            Some("justify") => Some(Align::Fixed(Alignment::Justify)),
            _ => self.align,
        };
        let paras = &mut self.paras;
        let set = |to: &mut Option<bool>, now: Option<bool>| *to = now.or(*to);
        let contextual = said.get("contextual-spacing");
        let contextual = contextual.or_else(|| said.get_in(Of::LibreOffice, "contextual-spacing"));
        set(&mut paras.none_between_same, contextual.map(units::is_true));
        set(&mut paras.keep_together, fo("keep-together").map(|text| text == "always"));
        set(&mut paras.keep_with_next, fo("keep-with-next").map(|text| text == "always"));
        // One of the two is enough: a program that has only one switch for both would rather keep lines together.
        let lines = [fo("orphans"), fo("widows")].into_iter().flatten().filter_map(units::whole).max();
        set(&mut paras.widow_control, lines.map(|lines| lines > 1));
        let direction = said.get("writing-mode").map(|text| matches!(text, "rl-tb" | "rl"));
        set(&mut paras.right_to_left, direction);
        match (fo("line-height"), said.get("line-height-at-least")) {
            (Some("normal"), None) => paras.line_spacing = Some(LineSpacing::default()),
            (Some(text), _) if units::percent(text).is_some_and(|part| part > 0) => {
                let part = units::percent(text).unwrap_or(HUNDRED);
                let lines = match u32::try_from(part) {
                    Ok(part) => Lines::new(part, HUNDRED as u32),
                    Err(_) => {
                        Lines::new(u32::try_from(part / 1000).unwrap_or(u32::MAX), HUNDRED as u32 / 1000)
                    }
                };
                paras.line_spacing = Some(LineSpacing::Multiple(lines));
            }
            (height, least) => {
                let height = height.and_then(units::length).map(LineSpacing::Exactly);
                let least = least.and_then(units::length).map(LineSpacing::AtLeast);
                // Room between the lines, whatever their height: here for lines of the usual height.
                let between = said.get("line-spacing").and_then(units::length);
                let between = between.filter(|between| *between > Length::ZERO);
                let line =
                    between.map(|between| LineSpacing::AtLeast(look.size().scaled(115, 100) + between));
                self.has_leading |= line.is_some();
                paras.line_spacing = height.or(least).or(line).or(paras.line_spacing);
            }
        }
        if let Some(color) = fo("background-color").and_then(units::color) {
            paras.background = Some(color);
        }
        let to_break = |text: &str| match text {
            "page" => Some(Break::Page),
            "column" => Some(Break::Column),
            _ => None,
        };
        if let Some(text) = fo("break-before") {
            self.before = to_break(text);
            paras.page_break_before = Some(self.before == Some(Break::Page));
        }
        if let Some(text) = fo("break-after") {
            self.after = to_break(text);
        }
        if let Some(text) = said.get("page-number") {
            self.page_number = units::whole(text);
        }
        if let Some(tabs) = said.child("tab-stops") {
            let stops = tabs.children.iter().filter(|tab| tab.is(Of::Style, "tab-stop"));
            self.tabs = Some(stops.filter_map(|tab| tab_stop(tab)).collect());
        }
        if let Some(initial) = said.child("drop-cap") {
            self.has_initial = Some(initial.get("lines").and_then(units::whole).unwrap_or(1) > 1);
        }
        if let Some(backdrop) = said.child("background-image") {
            self.has_backdrop = Some(backdrop.get_in(Of::Xlink, "href").is_some());
        }
        if let Some(text) = said.get("join-border") {
            self.stays_apart = Some(!units::is_true(text));
        }
        let lines = borders(said);
        self.lines = Sides {
            top: lines.top.or(self.lines.top),
            right: lines.right.or(self.lines.right),
            bottom: lines.bottom.or(self.lines.bottom),
            left: lines.left.or(self.lines.left),
        };
        let room = padding(said);
        self.room = Sides {
            top: room.top.or(self.room.top),
            right: room.right.or(self.room.right),
            bottom: room.bottom.or(self.room.bottom),
            left: room.left.or(self.room.left),
        };
        self.settle(look, has_loose_tabs);
    }

    /// Says where it begins, for one that has this from its list.
    pub(super) fn indent(
        &mut self,
        left: Option<Length>,
        first_line: Option<Length>,
        look: &Look,
        loose: bool,
    ) {
        self.left = left.or(self.left);
        self.paras.first_line = first_line.or(self.paras.first_line);
        self.settle(look, loose);
    }

    /// Says where it stands in a list whose level has room before a label of some width. Unlike the newer way, that is beyond its own
    /// margin and first line.
    pub(super) fn indent_more(&mut self, text: Length, width: Option<Length>, look: &Look, loose: bool) {
        let start = self.left.unwrap_or_default() + text;
        let own = self.paras.first_line.unwrap_or_default();
        self.left = Some(start);
        self.paras.first_line = Some(width.map_or(Length::ZERO, |width| own - width));
        self.settle(look, loose);
        if width.is_some_and(|width| width > Length::ZERO) && own != Length::ZERO {
            // The text comes after the label, wherever the other lines begin.
            let tabs = self.paras.tabs.get_or_insert_default();
            tabs.push(TabStop { position: start + own, ..TabStop::default() });
            tabs.sort_by_key(|tab| tab.position);
            tabs.dedup_by_key(|tab| tab.position);
        }
    }

    /// Works out what depends on more than one property.
    fn settle(&mut self, look: &Look, has_loose_tabs: bool) {
        self.paras.hyphenation = look.hyphenation;
        let Sides { top, right, bottom, left } = self.lines;
        if [top, right, bottom, left].iter().any(Option::is_some) {
            let sides = each(self.lines, Option::flatten);
            let room = |line: Option<Border>, room: Option<Length>| {
                line.map_or(Length::ZERO, |_| room.unwrap_or_default())
            };
            let room = Sides {
                top: room(sides.top, self.room.top),
                right: room(sides.right, self.room.right),
                bottom: room(sides.bottom, self.room.bottom),
                left: room(sides.left, self.room.left),
            };
            // Each in lines of its own: then there are some between two.
            let between = if self.stays_apart == Some(true) { sides.bottom.or(sides.top) } else { None };
            self.paras.borders = Some(Borders { sides, between, room });
        }
        // The margin goes to the line, and the text is within it.
        let Borders { sides, room, .. } = self.paras.borders.unwrap_or_default();
        let to_text = |margin: Option<Length>, line: Option<Border>, room: Length| match line {
            Some(line) => Some(margin.unwrap_or_default() + thickness(&line) + room),
            None => margin,
        };
        // Room for a line that is not there is only more margin.
        let plain = |margin: Option<Length>, line: Option<Border>, room: Option<Length>| match (line, room) {
            (None, Some(room)) if room != Length::ZERO => Some(margin.unwrap_or_default() + room),
            _ => margin,
        };
        self.paras.left = to_text(plain(self.left, sides.left, self.room.left), sides.left, room.left);
        self.paras.right = to_text(plain(self.right, sides.right, self.room.right), sides.right, room.right);
        // That above and below is there once for paragraphs that are the same. Those with a line mostly stand alone.
        (self.paras.above, self.paras.below) = (self.above, self.below);
        if sides != Sides::default() {
            self.paras.above = plain(self.above, sides.top, self.room.top);
            self.paras.below = plain(self.below, sides.bottom, self.room.bottom);
        }
        // Tab stops count from the paragraph's own margin, unless the file has them from that of the page.
        let from = if has_loose_tabs { Length::ZERO } else { self.left.unwrap_or_default() };
        self.paras.tabs = self
            .tabs
            .as_ref()
            .map(|tabs| tabs.iter().map(|tab| TabStop { position: tab.position + from, ..*tab }).collect());
        let is_leftward = self.paras.right_to_left == Some(true);
        self.paras.alignment = self.align.map(|align| match align {
            Align::Fixed(alignment) => alignment,
            Align::Start if is_leftward => Alignment::Right,
            Align::End if !is_leftward => Alignment::Right,
            _ => Alignment::Left,
        });
    }

    /// Whether it has room above, below or between its lines that the document has not, or in another way.
    pub(super) fn has_loose_room(&self) -> bool {
        let has_lines = self.paras.borders.is_some_and(|borders| borders.sides != Sides::default());
        let mut around = [self.room.top, self.room.bottom].into_iter().flatten();
        self.has_leading || (!has_lines && around.any(|room| room != Length::ZERO))
    }

    /// Whether it has something that a document has no place for.
    pub(super) fn has_more(&self) -> bool {
        self.has_initial == Some(true) || self.has_backdrop == Some(true)
    }

    /// Says that it is on a new page, or that it is not.
    pub(super) fn is_on_new_page(&mut self, is_so: bool) {
        self.paras.page_break_before = Some(is_so);
        self.before = is_so.then_some(Break::Page);
    }
}

fn tab_stop(tab: &Node<Of>) -> Option<TabStop> {
    let position = units::length(tab.get("position")?)?;
    let kind = match tab.get("type") {
        Some("center") => TabKind::Center,
        Some("right") => TabKind::Right,
        Some("char") => TabKind::Decimal,
        _ => TabKind::Left,
    };
    let sign = tab.get("leader-text").and_then(|text| text.chars().next());
    let leader = match (tab.get("leader-style"), sign) {
        (Some("none"), _) | (None, None | Some(' ')) => TabLeader::None,
        (_, Some('.')) => TabLeader::Dots,
        (_, Some('·' | '•')) => TabLeader::MiddleDots,
        (_, Some('-' | '‐' | '–')) => TabLeader::Hyphens,
        (_, Some('=')) => TabLeader::Equals,
        (_, Some('_')) if matches!(tab.get("leader-width"), Some("bold" | "thick")) => TabLeader::ThickLine,
        (_, Some('_')) => TabLeader::Line,
        (Some("dotted"), _) => TabLeader::Dots,
        (Some("dash" | "long-dash" | "dot-dash" | "dot-dot-dash"), _) => TabLeader::Hyphens,
        (Some(_), _) if tab.get("leader-type") == Some("double") => TabLeader::Equals,
        _ => TabLeader::Line,
    };
    Some(TabStop { position, kind, leader })
}

/// The lines that an element says there are, or are not.
pub(super) fn borders(said: &Node<Of>) -> Sides<Option<Option<Border>>> {
    let one = |name, widths| {
        let text = said.get_in(Of::Fo, name).or_else(|| said.get_in(Of::Fo, "border"));
        let widths = said.get(widths).or_else(|| said.get("border-line-width"));
        text.and_then(|text| border(text, widths))
    };
    Sides {
        top: one(BORDERS.top, WIDTHS.top),
        right: one(BORDERS.right, WIDTHS.right),
        bottom: one(BORDERS.bottom, WIDTHS.bottom),
        left: one(BORDERS.left, WIDTHS.left),
    }
}

/// The room that an element says there is between lines and text.
pub(super) fn padding(said: &Node<Of>) -> Sides<Option<Length>> {
    each(PADDING, |name| {
        let text = said.get_in(Of::Fo, name).or_else(|| said.get_in(Of::Fo, "padding"));
        text.and_then(units::length)
    })
}

/// A line, "0.5pt solid #000000", or that there is none. Nothing if it makes no sense.
fn border(text: &str, widths: Option<&str>) -> Option<Option<Border>> {
    let mut border = Border::default();
    let mut has_kind = false;
    for part in text.split_whitespace() {
        border.kind = match part {
            "none" | "hidden" => return Some(None),
            "solid" | "inset" | "outset" => BorderKind::Single,
            "double" | "double-thin" | "groove" | "ridge" => BorderKind::Double,
            "dotted" => BorderKind::Dotted,
            "dashed" | "fine-dashed" | "dash-dot" | "dash-dot-dot" => BorderKind::Dashed,
            "thin" | "medium" | "thick" => {
                border.width = Length::twips(match part {
                    "thin" => 15,
                    "medium" => 30,
                    _ => 60,
                });
                continue;
            }
            _ => {
                border.width = units::length(part).unwrap_or(border.width);
                if let Some(color @ Color::Rgb(_)) = units::color(part) {
                    border.color = color;
                }
                continue;
            }
        };
        has_kind = true;
    }
    if border.kind == BorderKind::Double {
        // The width is that of both lines and the room between them; a document has that of one.
        let one = widths.and_then(|widths| widths.split_whitespace().next()).and_then(units::length);
        border.width = one.unwrap_or(border.width.scaled(1, 3));
    }
    has_kind.then_some(Some(border))
}

#[cfg(test)]
mod tests {
    use docmeleon_packing::xml::{Event, Xml};

    use super::*;

    fn stand(all: &[&str], has_loose_tabs: bool) -> ParaProps {
        let mut stand = Stand::default();
        for said in all {
            let xml = format!("<style:paragraph-properties {said}</style:paragraph-properties>");
            let mut xml = Xml::<Of>::new(&xml);
            let Some(Event::Start(element)) = xml.next() else { panic!() };
            let node = xml.node(element);
            stand.apply(&node, &Look::default(), has_loose_tabs);
        }
        stand.paras
    }

    #[test]
    fn what_depends_on_more_than_one() {
        let points = |n| Some(Length::points(n));
        let tab = "fo:margin-left='10pt'><style:tab-stops><style:tab-stop style:position='20pt'/></style:tab-stops>";
        let at = |paras: ParaProps| paras.tabs.unwrap()[0].position;
        assert_eq!(at(stand(&[tab], false)), Length::points(30));
        assert_eq!(at(stand(&[tab], true)), Length::points(20));
        assert_eq!(at(stand(&[tab, "fo:margin-left='200%'>"], false)), Length::points(40));
        let line = "fo:margin-left='10pt' fo:border-left='3pt solid #000000' fo:padding='4pt'>";
        let paras = stand(&[line], false);
        // Where no line is, the room is there all the same.
        assert_eq!((paras.left, paras.right), (points(17), points(4)));
        assert_eq!((paras.above, paras.below), (points(4), points(4)));
        let Borders { sides, room, .. } = paras.borders.unwrap();
        assert_eq!((sides.top, room.top, room.left), (None, Length::ZERO, Length::points(4)));
        let paras = stand(&[line, "fo:border='none'>"], false);
        assert_eq!((paras.left, paras.above), (points(14), None));
        let end = "fo:text-align='end' style:writing-mode='rl-tb'>";
        assert_eq!(stand(&[end], false).alignment, Some(Alignment::Left));
        assert_eq!(stand(&[end, "style:writing-mode='lr-tb'>"], false).alignment, Some(Alignment::Right));
    }

    #[test]
    fn lines_as_text() {
        let line = |text| border(text, None).unwrap();
        assert_eq!(line("none"), None);
        let double = line("1.5pt double #ff0000").unwrap();
        assert_eq!((double.kind, double.width), (BorderKind::Double, Length::twips(10)));
        assert_eq!(border("0.06pt solid", None).unwrap().unwrap().color, Color::Auto);
        assert_eq!(border("4pt", None), None);
        let paras = stand(&["fo:line-height='115.416667%'>"], false);
        assert_eq!(paras.line_spacing, Some(LineSpacing::Multiple(Lines::new(277, 240))));
    }
}
