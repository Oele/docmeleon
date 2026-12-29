//! A text on its way to paragraphs.

use std::rc::Rc;

use docmeleon_core::{How, Length, What};
use docmeleon_text::*;

use super::numbers::Number;
use super::state::{State, length, tab_stop, without_usual};
use super::table::Frame;

/// What kind of text it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The text of the document itself.
    Main,
    /// A footnote or endnote.
    Note,
    /// A header or a footer, a box, a caption.
    Other,
}

/// Where a text stands between: its left and its right edge, both from the left edge of the paper.
pub(crate) type Edges = [i32; 2];

/// Columns, as a code defines them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Columns {
    pub(crate) edges: Vec<Edges>,
    /// Each stretch with columns is as a row of a table.
    pub(crate) is_parallel: bool,
    /// All of such a stretch is on one page.
    pub(crate) is_kept: bool,
}

/// Something that jumps to a place in the line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Jump {
    /// Which of the paragraph's inlines it is.
    pub(crate) at: usize,
    pub(crate) kind: TabKind,
    pub(crate) target: i32,
    pub(crate) leader: TabLeader,
    /// The place is not a tab stop, but the middle between the margins, or the right margin.
    pub(crate) is_between: bool,
}

/// A line that is drawn from left to right, on the line that the text is in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rule {
    pub(crate) look: Border,
    pub(crate) along: Along,
}

/// From where to where such a line is.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Along {
    /// From margin to margin.
    All,
    /// So long, along one of the margins or in the middle between them.
    Part(Alignment, i32),
    /// From a place to another one, both from the left edge of the paper.
    Places(Edges),
}

impl Along {
    /// Its ends, between these margins.
    fn ends(self, [left, right]: Edges) -> Edges {
        match self {
            Along::Part(Alignment::Left, wide) => [left, left + wide],
            Along::Part(Alignment::Right, wide) => [right - wide, right],
            Along::Part(Alignment::Center, wide) => {
                let from = (left + right - wide) / 2;
                [from, from + wide]
            }
            Along::Places(places) => places,
            Along::All | Along::Part(Alignment::Justify, _) => [left, right],
        }
    }
}

/// A paragraph of which the end is still to come.
#[derive(Default)]
pub(crate) struct Open {
    pub(crate) inlines: Vec<Inline>,
    /// Its style.
    pub(crate) style: Option<StyleId>,
    /// The number that it starts with.
    pub(crate) number: Option<Number>,
    /// The next letters are apart from those before them.
    pub(crate) is_cut: bool,
    /// What held where it starts.
    pub(crate) state: Option<State>,
    pub(crate) jumps: Vec<Jump>,
    /// Which of the inlines is a link that has not ended yet.
    pub(crate) link: Option<usize>,
    /// And which is a date whose text has not ended yet.
    pub(crate) date: Option<usize>,
    /// Where the text starts, if codes for an indent come before it.
    pub(crate) start: Option<i32>,
    /// The left edge that such a code gives.
    pub(crate) left: Option<i32>,
    /// How much more room it gives at the right.
    pub(crate) right: i32,
    /// There is more in it than tabs.
    pub(crate) has_text: bool,
    /// How many lines of it are done.
    pub(crate) lines: u32,
    pub(crate) starts_page: bool,
    /// There is a box with text in it that stands in the line like a letter.
    pub(crate) is_box: bool,
    /// How much further down its text is than it would be, and what comes below it.
    pub(crate) above: i32,
    pub(crate) below: i32,
    /// The line that is drawn in it, and what held there.
    pub(crate) rule: Option<(Rule, State)>,
}

pub(crate) struct Story {
    pub(crate) kind: Kind,
    pub(crate) state: State,
    pub(crate) blocks: Vec<Block>,
    pub(crate) open: Open,
    /// Between what it stands where no margins count, as in a box.
    pub(crate) edges: Option<Edges>,
    /// Tables and parallel columns that it is in now.
    pub(crate) frames: Vec<Frame>,
    /// The last columns that were defined.
    pub(crate) columns: Option<Rc<Columns>>,
    /// The next text starts a new column.
    pub(crate) is_new_column: bool,
    /// A line has started at the end of the last paragraph, and nothing is in it yet.
    pub(crate) is_new_line: bool,
    /// The paragraph ends with its text, a cell or a header.
    pub(crate) is_last: bool,
    /// Boxes whose text comes after the paragraph.
    pub(crate) after: Vec<Block>,
    /// The next paragraph stays with the one after it.
    pub(crate) is_held: bool,
    /// Where the link goes to that has not ended yet.
    pub(crate) link: Option<String>,
    /// How characters look here, if that is worked out already.
    pub(crate) dress: Option<CharProps>,
    /// The style of characters that holds in each one that is open here, the innermost last.
    pub(crate) styles: Vec<Option<StyleId>>,
    /// The style that holds for paragraphs.
    pub(crate) paragraph_style: Option<StyleId>,
}

impl Story {
    /// The style of characters here.
    pub(crate) fn style(&self) -> Option<StyleId> {
        self.styles.last().copied().flatten()
    }

    /// A style of characters starts; none for one that cannot be read, in which the one around it holds.
    pub(crate) fn start_style(&mut self, style: Option<StyleId>) {
        self.styles.push(style.or(self.style()));
    }

    /// Whether there is a line where the text is. Below a table there is one too if that is further down.
    pub(crate) fn has_line(&self) -> bool {
        self.open.is_there() || self.open.above != 0 && matches!(self.blocks.last(), Some(Block::Table(_)))
    }

    pub(crate) fn new(kind: Kind, state: State, edges: Option<Edges>) -> Story {
        Story {
            kind,
            state,
            blocks: Vec::new(),
            open: Open::default(),
            edges,
            frames: Vec::new(),
            columns: None,
            is_new_column: false,
            is_new_line: false,
            is_last: false,
            after: Vec::new(),
            is_held: false,
            link: None,
            dress: None,
            styles: Vec::new(),
            paragraph_style: None,
        }
    }
}

impl Open {
    /// Whether anything of it is there yet.
    pub(crate) fn is_there(&self) -> bool {
        self.state.is_some() || self.rule.is_some()
    }

    /// Whether nothing has come yet that has a place in the line.
    pub(crate) fn is_bare(&self) -> bool {
        let is_nothing = |inline: &Inline| match &inline.kind {
            InlineKind::Bookmark(_) | InlineKind::Break(_) => true,
            InlineKind::Field(Field { kind: FieldKind::Link(_), result }) => result.is_empty(),
            _ => false,
        };
        let has_indent = self.start.is_some() || self.left.is_some() || self.right != 0;
        let has_place = self.has_text || self.is_box || has_indent || !self.jumps.is_empty();
        self.lines == 0 && !has_place && self.inlines.iter().all(is_nothing)
    }

    /// Whether the line that is drawn in it is all there is to see.
    pub(crate) fn is_rule(&self) -> bool {
        let is_nothing =
            |inline: &Inline| matches!(inline.kind, InlineKind::Bookmark(_) | InlineKind::Break(_));
        self.rule.is_some() && !self.is_box && self.jumps.is_empty() && self.inlines.iter().all(is_nothing)
    }

    /// Takes the tabs away that come before an indent: the indent says where the text starts.
    pub(crate) fn clear_start(&mut self) {
        if self.has_text {
            return;
        }
        // What has no place of its own stays: a link or a bookmark that starts here.
        let is_tab = |inline: &&Inline| inline.kind == InlineKind::Tab;
        for place in [&mut self.link, &mut self.date].into_iter().flatten() {
            *place -= self.inlines.iter().take(*place).filter(is_tab).count();
        }
        self.inlines.retain(|inline| !is_tab(&inline));
        self.jumps.clear();
    }

    /// Puts all that came after the start of a date in the date.
    pub(crate) fn close_date(&mut self) {
        let Some(at) = self.date.take().filter(|&at| at < self.inlines.len()) else { return };
        let shown = self.inlines.split_off(at + 1);
        if let InlineKind::Field(field) = &mut self.inlines[at].kind {
            field.result = shown;
        }
    }

    /// Puts all that came after the start of a link in the link.
    pub(crate) fn close_link(&mut self) {
        self.close_date();
        let Some(at) = self.link.take().filter(|&at| at < self.inlines.len()) else { return };
        let shown = self.inlines.split_off(at + 1);
        match &mut self.inlines[at].kind {
            InlineKind::Field(field) if !shown.is_empty() => field.result = shown,
            // Without anything that shows it is none.
            _ => {
                self.inlines.truncate(at);
                self.inlines.extend(shown);
            }
        }
    }

    /// How long the text is that has come since this one of the inlines.
    pub(crate) fn len_from(&self, from: usize) -> usize {
        let of = |inline: &Inline| if let InlineKind::Text(text) = &inline.kind { text.len() } else { 0 };
        self.inlines.get(from..).unwrap_or_default().iter().map(of).sum()
    }

    /// Whether it is one line, as in a table of contents, of which the text before the first tab is so short that the tab would go
    /// so much further than where the line starts, and no further: programs have a stop where the lines below the first one start.
    fn has_short_start(&self, hang: i32, size: u16) -> bool {
        fn letters(inlines: &[Inline]) -> usize {
            let of = |inline: &Inline| match &inline.kind {
                InlineKind::Text(text) => text.chars().count(),
                InlineKind::Field(field) => letters(&field.result),
                _ => 0,
            };
            inlines.iter().map(of).sum()
        }
        // Text that is longer has more lines, even if the file does not say where they end.
        const ONE_LINE: usize = 100;
        let Some(jump) = self.jumps.first().filter(|_| self.lines == 0) else { return false };
        let before = letters(self.inlines.get(..jump.at).unwrap_or_default());
        // The size is in 3600ths of an inch, and letters are about half as wide.
        let em = i32::from(size) / 3;
        letters(&self.inlines) <= ONE_LINE && before as i32 * em / 2 <= hang + em
    }

    /// Ends a line, if there is something in it.
    pub(crate) fn end_line(&mut self) {
        self.lines += u32::from(self.has_text);
    }

    /// Where the next tab starts from, if no text says otherwise.
    pub(crate) fn place(&self, margin: i32) -> i32 {
        self.jumps.last().map(|jump| jump.target).or(self.start).or(self.left).unwrap_or(margin)
    }
}

/// What a paragraph stands between.
pub(crate) struct Room {
    /// The edges of the text, that the document counts from.
    pub(crate) edges: Edges,
    /// The margins that hold for the paragraph.
    pub(crate) margins: Edges,
    /// The columns next to each other that it may be in. The document counts from those of the first.
    pub(crate) columns: Vec<Edges>,
    /// The edges may still become others, and until then the tab stops stay as they are in the file.
    pub(crate) may_move: bool,
}

/// Moves a table to the right, if it does not stand in the middle or at the right edge.
pub(crate) fn move_table(table: &mut Table, by: Length) {
    for row in table.rows.iter_mut().filter(|row| row.alignment == Alignment::Left) {
        row.left = row.left + by;
    }
}

/// How many of its tab stops a paragraph has to say also if they are usual ones, by where its first line and its others start. To many
/// programs the last is a stop of its own, and then they have none before it of themselves.
pub(super) fn needed(tabs: &[TabStop], [start, left]: [Length; 2], inlines: &[Inline]) -> usize {
    let is_before = |tab: &TabStop| tab.position > start && tab.position < left;
    let has_tab = inlines.iter().any(|inline| inline.kind == InlineKind::Tab);
    if has_tab && tabs.iter().any(is_before) { tabs.partition_point(|tab| tab.position <= left) } else { 0 }
}

/// Makes a paragraph, and says what of it is lost.
pub(crate) fn paragraph(
    mut open: Open,
    end: &State,
    room: &Room,
    default: &ParaProps,
    lose: &mut dyn FnMut(What, How),
) -> Paragraph {
    let state = open.state.take();
    let state = state.as_ref().unwrap_or(end);
    let Room { edges, margins, columns, may_move } = room;
    let places =
        [open.start, open.left].into_iter().flatten().chain(open.jumps.iter().map(|jump| jump.target));
    // Places in another column than the first are as far from the edge of theirs.
    let shift = places
        .filter_map(|place| columns.iter().find(|column| (column[0]..=column[1]).contains(&place)))
        .map(|column| column[0] - columns[0][0])
        .next()
        .unwrap_or(0);
    let place = |x: i32| x - shift;

    let indents = state.more.indents;
    let mut left = open.left.map_or(margins[0] + indents[0], place);
    let start = open.start.map_or(margins[0] + indents[0] + state.more.first_line, place);
    if start < left
        && open.jumps.first().is_some_and(|jump| jump.is_between && place(jump.target) > left)
        && open.has_short_start(left - start, state.font.size)
    {
        // There are no lines below the first one.
        left = start;
    }
    let mut props = state.paras();
    props.left = Some(length(left - edges[0]));
    props.right = Some(length(edges[1] - margins[1] + indents[1] + open.right));
    props.first_line = Some(length(start - left));
    props.page_break_before = open.starts_page.then_some(true);
    if let Some((Rule { look, along }, _)) = open.rule.take() {
        // It is the line below a paragraph without text.
        let [from, to] = along.ends(*margins).map(place);
        (props.left, props.right) = (Some(length(from - edges[0])), Some(length(edges[1] - to)));
        props.first_line = Some(Length::ZERO);
        props.borders.get_or_insert_default().sides.bottom = Some(look);
    }

    // A line that is in the middle or right as a whole is a paragraph that stands so.
    if let [Jump { at: 0, kind, leader: TabLeader::None, is_between: true, .. }] = open.jumps[..]
        && open.lines == 0
        && open.left.is_none()
        && open.start.is_none()
    {
        open.inlines.remove(0);
        open.jumps.clear();
        props.alignment = Some(if kind == TabKind::Center { Alignment::Center } else { Alignment::Right });
    }

    let width = edges[1] - edges[0];
    // Tabs say themselves what they are and where they go to. Mostly that is as the tab stops say.
    let of_ruler: Vec<TabStop> =
        state.ruler.stops(margins[0] + indents[0], edges[0], (!may_move).then_some(width));
    let is_plain = open.jumps.iter().all(|jump| {
        let stop = tab_stop(place(jump.target) - edges[0], jump.kind, jump.leader);
        jump.kind == TabKind::Left && jump.leader == TabLeader::None
            || of_ruler
                .binary_search_by_key(&stop.position, |tab| tab.position)
                .is_ok_and(|at| of_ruler[at] == stop)
    });
    let mut tabs: Vec<TabStop> = Vec::new();
    if is_plain {
        tabs = of_ruler;
    } else {
        for jump in &open.jumps {
            let stop = tab_stop(place(jump.target) - edges[0], jump.kind, jump.leader);
            match tabs.binary_search_by_key(&stop.position, |tab| tab.position) {
                Ok(at) if tabs[at] != stop => lose(What::ParagraphFormat, How::Approximated),
                Ok(_) => {}
                Err(_) if stop.position <= Length::ZERO && !may_move => {}
                Err(at) => tabs.insert(at, stop),
            }
        }
    }
    let hang = left - edges[0];
    if start < left
        && hang > 0
        && let Err(at) = tabs.binary_search_by_key(&length(hang), |tab| tab.position)
    {
        // The text goes on where the lines below it start, also in a program that has no tab stop there of itself.
        tabs.insert(at, tab_stop(hang, TabKind::Left, TabLeader::None));
    }
    if !may_move {
        let places = [start, left].map(|place| length(place - edges[0]));
        let kept = needed(&tabs, places, &open.inlines);
        without_usual(&mut tabs, kept);
    }
    props.tabs = Some(tabs);
    Paragraph { props: props.without(default), inlines: open.inlines, ..Paragraph::default() }
}
