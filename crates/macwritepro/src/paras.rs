//! How paragraphs stand.

use docmeleon_core::Length;
use docmeleon_text::{Alignment, LineSpacing, Lines, ParaProps, TabKind, TabLeader, TabStop};

use crate::file::{Room, Ruler, Tab};

/// Bits beside the alignment.
const ALIGNMENT: u8 = 0x03;
const WITH_NEXT: u8 = 0x40;
const TOGETHER: u8 = 0x80;

/// What a ruler comes to.
#[derive(Clone, Default)]
pub(crate) struct Paras {
    /// All that it says.
    pub(crate) props: ParaProps,
    /// The room above and below, where it is in lines.
    lines: [Option<i32>; 2],
    /// Not all of it can be said.
    pub(crate) loses: bool,
}

/// What a paragraph is where nothing is said of it.
pub(crate) fn plain() -> ParaProps {
    Paras::new(&Ruler::default()).props
}

impl Paras {
    pub(crate) fn new(ruler: &Ruler) -> Paras {
        let room = |room: Room| match room {
            Room::Length(length) => (length, None),
            Room::Lines(lines) => (Length::ZERO, Some(lines).filter(|&lines| lines != 0)),
        };
        let ((above, lines_above), (below, lines_below)) = (room(ruler.above), room(ruler.below));
        let mut loses = ruler.alignment & !(ALIGNMENT | WITH_NEXT | TOGETHER) != 0;
        let mut tabs: Vec<TabStop> = Vec::with_capacity(ruler.tabs.len());
        for tab in &ruler.tabs {
            if tabs.iter().all(|other| other.position != tab.position) {
                let (tab, is_whole) = tab_stop(tab);
                loses |= !is_whole;
                tabs.push(tab);
            }
        }
        tabs.sort_by_key(|tab| tab.position);
        let line_spacing = match ruler.spacing {
            // Higher letters get more.
            Room::Length(height) if height > Length::ZERO => LineSpacing::AtLeast(height),
            Room::Lines(more) if more != 0 && more > -(1 << 16) => {
                LineSpacing::Multiple(Lines::new(((1 << 16) + i64::from(more)) as u32, 1 << 16))
            }
            _ => LineSpacing::default(),
        };
        let props = ParaProps {
            alignment: Some(match ruler.alignment & ALIGNMENT {
                1 => Alignment::Center,
                2 => Alignment::Right,
                3 => Alignment::Justify,
                _ => Alignment::Left,
            }),
            left: Some(ruler.left),
            right: Some(ruler.right),
            first_line: Some(ruler.first),
            above: Some(above),
            below: Some(below),
            line_spacing: Some(line_spacing),
            tabs: Some(tabs),
            keep_together: Some(ruler.alignment & TOGETHER != 0),
            keep_with_next: Some(ruler.alignment & WITH_NEXT != 0),
            ..ParaProps::default()
        };
        Paras { props, lines: [lines_above, lines_below], loses }
    }

    /// Whether some room is in lines: how high those are is a guess.
    pub(crate) fn has_lines(&self) -> bool {
        self.lines != [None; 2]
    }

    /// All that it says for letters of this size. A line is a fifth higher than its letters.
    pub(crate) fn full(&self, size: Length) -> ParaProps {
        let mut props = self.props.clone();
        let room = |lines: i32| size.scaled(i64::from(lines) * 6, 5 << 16);
        props.above = self.lines[0].map(room).or(props.above);
        props.below = self.lines[1].map(room).or(props.below);
        props
    }
}

/// A tab stop, and whether that is all of it.
fn tab_stop(tab: &Tab) -> (TabStop, bool) {
    let (kind, is_kind) = match tab.kind {
        0 => (TabKind::Left, true),
        1 => (TabKind::Center, true),
        2 => (TabKind::Right, true),
        3 => (TabKind::Decimal, matches!(tab.character, b'.' | b',')),
        _ => (TabKind::Left, false),
    };
    let (leader, is_leader) = match tab.leader {
        0 | b' ' => (TabLeader::None, true),
        b'.' => (TabLeader::Dots, true),
        // A bullet, and a dot at half height.
        0xa5 | 0xe1 => (TabLeader::MiddleDots, true),
        b'-' => (TabLeader::Hyphens, true),
        b'_' => (TabLeader::Line, true),
        b'=' => (TabLeader::Equals, true),
        _ => (TabLeader::Dots, false),
    };
    (TabStop { position: tab.position, kind, leader }, is_kind && is_leader)
}
