//! The paper with what stands on all its pages, the columns, and what stands beside the text.

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Columns, Page, Sides};

use crate::bytes::{nth, word, words};
use crate::drawings::{Drawing, Drawings};
use crate::file::{File, Version, id};
use crate::formats::Formats;
use crate::story::{Frame, Stories};

/// The paper of a document. All its pages have the same.
#[derive(Debug, Default)]
pub(crate) struct Paper<'a> {
    pub(crate) page: Page,
    /// How high it is, in the unit of the file.
    pub(crate) height: i64,
    /// The first page has none of what stands on the others.
    pub(crate) first_is_bare: bool,
    /// What stands on all pages. If there is more than one list, the others are for some of the pages.
    pub(crate) masters: Vec<Vec<Free<'a>>>,
    /// Where something in it was not as it has to be.
    pub(crate) damage: Option<usize>,
}

/// Something that does not stand in the text.
#[derive(Clone, Debug)]
pub(crate) enum Free<'a> {
    Frame(Frame<'a>),
    /// The number of a drawing.
    Drawing(usize),
}

/// Something beside the text of a page, and where it comes in the text: before the paragraph with this number.
#[derive(Clone, Debug)]
pub(crate) struct Beside<'a> {
    pub(crate) before: usize,
    /// Its page, whether it is in the lower half of that, and its top and its left edge.
    order: (usize, bool, i64, i64),
    pub(crate) what: Free<'a>,
}

impl<'a> Paper<'a> {
    pub(crate) fn new(
        file: &'a File<'_>,
        formats: &Formats<'_>,
        budget: &mut Budget,
    ) -> Result<Paper<'a>, Error> {
        let (table, version) = (file.table(id::PAPER), file.version());
        let mut paper = Paper::default();
        let head = match version {
            Version::First => 13,
            Version::Second => 19,
            _ => 27,
        };
        let Some(head) = table.data.get(..2 * head) else {
            paper.damage = Some(table.place);
            return Ok(paper);
        };
        let [width, height, left, top, right, bottom] =
            [2, 3, 4, 5, 6, 7].map(|n| formats.length(nth(head, n).into()));
        if width > Length::ZERO && height > Length::ZERO {
            let margins = Sides { top, right, bottom, left };
            paper.page = Page { width, height, margins, ..Page::default() };
            paper.height = nth(head, 3).into();
        }
        paper.first_is_bare = nth(head, 10) != 0;
        let mut stories = Stories::new(file.to_bytes(), table.place + head.len(), version);
        for _ in 0..nth(head, 12) {
            let mut master = Vec::new();
            if version.is_wide() {
                let Some(head) = stories.take(12) else { break };
                stories.take(if version > Version::Fifth { 62 } else { 0 });
                let count = usize::from(nth(head, 3));
                budget.memory(count * size_of::<Free<'_>>())?;
                let numbers = stories.take(2 * count).unwrap_or_default();
                master.extend(words(numbers).map(|number| Free::Drawing(number.into())));
                if nth(head, 5) != 0
                    && let Some(frame) = stories.frame(0, budget)?
                {
                    master.push(Free::Frame(frame));
                }
            } else {
                master.extend(on_page(&mut stories, version, budget)?.into_iter().map(Free::Frame));
            }
            paper.masters.push(master);
            if stories.is_lost() {
                break;
            }
        }
        paper.damage = stories.damage;
        Ok(paper)
    }
}

/// The frames of a page, or of what is on all of them, in the narrow versions.
fn on_page<'a>(
    stories: &mut Stories<'a>,
    version: Version,
    budget: &mut Budget,
) -> Result<Vec<Frame<'a>>, Error> {
    let mut frames = Vec::new();
    let Some(head) = stories.take(if version == Version::First { 10 } else { 12 }) else { return Ok(frames) };
    for _ in 0..word(head, 4) {
        let Some(frame) = stories.frame(0, budget)? else { break };
        frames.push(frame);
        if stories.is_lost() {
            break;
        }
    }
    Ok(frames)
}

/// All that stands beside the text, in the order in which a page is read: what is in its upper half, its text, and what is in its lower
/// half. `pages` has the first paragraph of each page after the first one. If something was not as it has to be, also where that was.
pub(crate) fn beside<'a>(
    file: &'a File<'_>,
    pages: &[usize],
    paper: &Paper<'_>,
    drawings: &Drawings<'_>,
    budget: &mut Budget,
) -> Result<(Vec<Beside<'a>>, Option<usize>), Error> {
    let mut all = Vec::new();
    let mut add = |page: usize, sides: [i64; 4], what, budget: &mut Budget| {
        let [x, y, _, height] = sides;
        let is_below = 2 * y + height > paper.height;
        let before = match page + usize::from(is_below) {
            0 => 0,
            page => pages.get(page - 1).copied().unwrap_or(usize::MAX),
        };
        all.push(Beside { before, order: (page + 1, is_below, y, x), what });
        budget.memory(size_of::<Beside<'_>>())
    };
    let (table, version) = (file.table(id::PAGES), file.version());
    let mut damage = None;
    if !version.is_wide() {
        let mut stories = Stories::new(file.to_bytes(), table.place, version);
        for page in 0..table.count.into() {
            for frame in on_page(&mut stories, version, budget)? {
                add(page, frame.sides.map(i64::from), Free::Frame(frame), budget)?;
            }
            if stories.is_lost() {
                break;
            }
        }
        damage = stories.damage;
    }
    // Those that all pages have are drawings as well.
    let mut is_master = vec![false; drawings.all.len()];
    for master in paper.masters.iter().flatten() {
        if let Free::Drawing(number) = master
            && let Some(is_master) = is_master.get_mut(*number)
        {
            *is_master = true;
        }
    }
    for (number, drawing) in drawings.all.iter().enumerate().filter(|&(number, _)| !is_master[number]) {
        let anchor = drawing.anchor;
        if anchor.paragraph.is_none() {
            let sides = [anchor.x, anchor.y, anchor.width, anchor.height].map(i64::from);
            add(anchor.page, sides, Free::Drawing(number), budget)?;
        }
    }
    let with_paragraph = |(number, drawing): (usize, &Drawing)| {
        let anchor = drawing.anchor;
        let paragraph = anchor.paragraph.filter(|_| !is_master[number])?;
        // It comes before all that belongs to the page after it.
        let order = (0, false, anchor.y.into(), anchor.x.into());
        Some(Beside { before: paragraph.saturating_add(1), order, what: Free::Drawing(number) })
    };
    budget.memory(drawings.all.len() * size_of::<Beside<'_>>())?;
    all.extend(drawings.all.iter().enumerate().filter_map(with_paragraph));
    budget.work(all.len())?;
    all.sort_by_key(|beside| (beside.before, beside.order));
    Ok((all, damage))
}

/// The columns of each section.
pub(crate) fn columns(
    file: &File<'_>,
    formats: &Formats<'_>,
    budget: &mut Budget,
) -> Result<Vec<Columns>, Error> {
    let (table, version) = (file.table(id::SECTIONS), file.version());
    let len = match version {
        Version::First | Version::Second => 22,
        Version::Third | Version::Fourth => 24,
        Version::Fifth => 94,
        Version::Sixth | Version::Seventh => 100,
    };
    let records = table.data.chunks_exact(len).take(table.count.into());
    budget.memory(records.len() * size_of::<Columns>())?;
    let of = |record: &[u8]| {
        // How many, the room between them, and the line in that.
        let [count, gap, line] = if version.is_wide() { [1, 2, 4] } else { [2, 3, 7] };
        Columns {
            count: nth(record, count).clamp(1, 45),
            gap: formats.length(nth(record, gap).into()),
            // In the first versions its colour is in the same word.
            line: nth(record, line) & 0xff != 0,
            ..Columns::default()
        }
    };
    Ok(records.map(of).collect())
}
