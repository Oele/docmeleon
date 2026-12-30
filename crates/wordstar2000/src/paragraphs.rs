//! Lines and paragraphs.
//!
//! The program can print a line over the one before it: that is how one line has something at the left, in the middle and at the
//! right. In the document they are one line with tabs.

use std::mem;

use docmeleon_core::{Budget, Error};
use docmeleon_text::{
    Alignment, Block, CharProps, Inline, InlineKind, ParaProps, Paragraph, TabKind, TabLeader, TabStop,
};

use crate::settings::{Ruler, columns};

/// How the paragraphs are indented, in tab stops, until it is said that they are not any more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Indent {
    /// All lines.
    pub(crate) all: u8,
    /// All but the first one.
    pub(crate) hanging: u8,
    pub(crate) first: u8,
}

/// What a line has from one place on.
#[derive(Clone, Debug)]
struct Part {
    /// The column that it stands at, from the left margin of the ruler, and how. Nothing for the start of the line.
    at: Option<(i64, TabKind)>,
    inlines: Vec<Inline>,
}

/// A paragraph that is being read.
#[derive(Clone, Debug)]
struct Open {
    ruler: Ruler,
    indent: Indent,
    alignment: Option<Alignment>,
    parts: Vec<Part>,
    column: i64,
    /// Another line is printed over this one.
    is_over: bool,
    /// Where that line starts in `parts`, if it has not begun yet.
    starts_over: bool,
}

/// The paragraphs of the text, of a header or of a footer.
#[derive(Default)]
pub(crate) struct Lines {
    pub(crate) blocks: Vec<Block>,
    open: Option<Open>,
    /// The next paragraph begins a page.
    pub(crate) starts_page: bool,
}

impl Lines {
    /// The column of the last sign, from the start of the line.
    pub(crate) fn is_at_start(&self) -> bool {
        self.open.is_none()
    }

    /// Whether a paragraph has something in it.
    pub(crate) fn is_empty(&self) -> bool {
        self.open.is_none() && self.blocks.is_empty()
    }

    /// Whether the last sign is a letter of a word.
    pub(crate) fn ends_with_letter(&self) -> bool {
        let last = self.open.as_ref().and_then(|open| open.parts.last()?.inlines.last());
        matches!(last, Some(Inline { kind: InlineKind::Text(text), .. }) if text.ends_with(char::is_alphanumeric))
    }

    /// Puts other lines behind these.
    pub(crate) fn take(&mut self, mut other: Lines) {
        self.blocks.append(&mut other.blocks);
        self.open = self.open.take().or(other.open);
    }

    fn open(&mut self, now: &Now) -> &mut Open {
        self.open.get_or_insert_with(|| Open {
            ruler: now.ruler.clone(),
            indent: now.indent,
            alignment: None,
            parts: vec![Part { at: None, inlines: Vec::new() }],
            column: now.ruler.left - 1,
            is_over: false,
            starts_over: false,
        })
    }

    /// Puts something in the line. Says whether it had to go on a line of its own.
    pub(crate) fn put(
        &mut self,
        now: &Now,
        inline: Inline,
        width: usize,
        budget: &mut Budget,
    ) -> Result<bool, Error> {
        budget.memory(size_of::<Inline>() + width)?;
        let open = self.open(now);
        // A line over another one that begins with letters stands under it: there is no place where both can be read.
        let is_new_line =
            mem::take(&mut open.starts_over) && open.parts.iter().any(|part| !part.inlines.is_empty());
        let part = if is_new_line {
            // What stands at tab stops comes before it.
            open.is_over = false;
            let last = open.parts.len() - 1;
            open.parts[last].inlines.push(Inline::new(InlineKind::LineBreak));
            &mut open.parts[last]
        } else {
            let last = open.parts.len() - 1;
            &mut open.parts[last]
        };
        open.column += width as i64;
        match (part.inlines.last_mut(), inline) {
            (
                Some(Inline { kind: InlineKind::Text(before), props, .. }),
                Inline { kind: InlineKind::Text(text), props: own, .. },
            ) if *props == own => before.push_str(&text),
            (_, inline) => part.inlines.push(inline),
        }
        Ok(is_new_line)
    }

    /// A tab.
    pub(crate) fn tab(&mut self, now: &Now, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(size_of::<Part>())?;
        let open = self.open(now);
        open.starts_over = false;
        let (column, is_decimal) = open.ruler.next(open.column + 1).unwrap_or((open.column + 2, false));
        let kind = if is_decimal { TabKind::Decimal } else { TabKind::Left };
        open.parts.push(Part { at: Some((column, kind)), inlines: Vec::new() });
        open.column = column - 1;
        Ok(())
    }

    /// What follows stands in the middle or at the right.
    pub(crate) fn align(
        &mut self,
        now: &Now,
        alignment: Alignment,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        budget.memory(size_of::<Part>())?;
        let open = self.open(now);
        open.starts_over = false;
        if open.parts.len() == 1 && open.parts[0].inlines.is_empty() {
            open.alignment = Some(alignment);
            return Ok(());
        }
        let Ruler { left, right, .. } = open.ruler;
        let at = match alignment {
            Alignment::Center => ((left + right + 1) / 2, TabKind::Center),
            _ => (right + 1, TabKind::Right),
        };
        open.is_over = true;
        open.parts.push(Part { at: Some(at), inlines: Vec::new() });
        Ok(())
    }

    /// What follows is printed over the line.
    pub(crate) fn over(&mut self) {
        if let Some(open) = &mut self.open {
            open.column = open.ruler.left - 1;
            (open.is_over, open.starts_over) = (true, true);
        }
    }

    /// Ends a paragraph.
    pub(crate) fn end(&mut self, now: &Now, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(size_of::<Block>())?;
        self.open(now);
        let Some(Open { ruler, indent, alignment, mut parts, is_over, .. }) = self.open.take() else {
            return Ok(());
        };
        if is_over {
            // Sorting keeps the order of what stands at the same place.
            parts.sort_by_key(|part| part.at.map_or(0, |at| at.0));
            parts.dedup_by(|part, before| {
                let is_same = part.at.map(|at| at.0) == before.at.map(|at| at.0);
                if is_same {
                    before.inlines.append(&mut part.inlines);
                }
                is_same
            });
        }
        let base = &now.base;
        let place = |column: i64| columns(column - base.left);
        let mut used: Vec<_> = parts.iter().filter_map(|part| part.at).collect();
        let kind = |is_decimal| if is_decimal { TabKind::Decimal } else { TabKind::Left };
        let of_ruler =
            ruler.stops.iter().map(|&(column, is_decimal)| (column, kind(is_decimal))).collect::<Vec<_>>();
        // A tab of our own goes to its place only if no other stop is before it.
        let has_own = !used.iter().all(|at| of_ruler.contains(at));
        if !has_own {
            used = of_ruler;
        }
        let stops = used.into_iter().filter(|stop| stop.0 > base.left).map(|(column, kind)| TabStop {
            position: place(column),
            kind,
            leader: TabLeader::None,
        });
        let stops: Vec<TabStop> =
            if has_own || ruler.stops != base.stops { stops.collect() } else { Vec::new() };
        budget.memory(stops.len() * size_of::<TabStop>())?;
        // Where the lines begin: so many tab stops further.
        let indented = |count: u8| {
            (0..count).fold(ruler.left, |column, _| ruler.next(column).map_or(column, |stop| stop.0))
        };
        let left = indented(indent.all + indent.hanging);
        let first = indented(indent.all + indent.first);
        let mut props = ParaProps { alignment: alignment.or(now.alignment), ..ParaProps::default() };
        if left != base.left {
            props.left = Some(place(left));
        }
        if first != left {
            props.first_line = Some(columns(first - left));
        }
        if ruler.right != base.right {
            props.right = Some(columns(base.right - ruler.right));
        }
        if !stops.is_empty() || (ruler.stops.is_empty() && !base.stops.is_empty()) {
            props.tabs = Some(stops);
        }
        if mem::take(&mut self.starts_page) {
            props.page_break_before = Some(true);
        }
        let mut inlines = Vec::new();
        for part in parts {
            if part.at.is_some() {
                let props = part.inlines.first().map(|inline| inline.props.clone()).unwrap_or_default();
                inlines.push(Inline { props, ..Inline::new(InlineKind::Tab) });
            }
            inlines.extend(part.inlines);
        }
        let mark = if inlines.is_empty() { now.looks.clone() } else { CharProps::default() };
        self.blocks.push(Block::Paragraph(Paragraph { props, inlines, mark, ..Paragraph::default() }));
        Ok(())
    }
}

/// What holds at a place in the file.
#[derive(Clone, Debug, Default)]
pub(crate) struct Now {
    /// The ruler of the page, and that of the next paragraph.
    pub(crate) base: Ruler,
    pub(crate) ruler: Ruler,
    pub(crate) indent: Indent,
    pub(crate) alignment: Option<Alignment>,
    pub(crate) looks: CharProps,
}
