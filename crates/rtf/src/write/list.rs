//! Lists: their tables, and which one each item names.

use std::collections::{HashMap, HashSet};

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Alignment, Block, Counter, Document, InlineKind, Item, LabelEnd, LabelPart, Level, List, ListId,
    ParaProps, Paragraph, StyleId,
};

use super::{TOKEN, Writer, is_sign};
use crate::read::is_same_label;
use crate::{COPIES, MOST_LEVELS, filler, numbers};

/// A text with more than this between the numbers of a label is no label.
const MOST_SIGNS: usize = 100;

/// The numbers of the uses of lists go up to this.
const MOST_USES: usize = 2000;

/// A list as it is in the file: one of the document, or a copy of it that begins otherwise.
///
/// RTF can let a list begin again without a copy, but LibreOffice and other programs do not know that. They would go on counting.
struct Copy {
    list: ListId,
    /// 0 for the list itself.
    number: i32,
    starts: [u32; MOST_LEVELS],
}

/// How far a list has come in a text.
#[derive(Clone, Copy)]
struct Progress {
    /// Where it is among the copies.
    copy: usize,
    /// The last numbers in the document, and in the file.
    was: [Option<u32>; MOST_LEVELS],
    now: [Option<u32>; MOST_LEVELS],
}

/// The lists of a document as they are in the file.
#[derive(Default)]
pub(super) struct Lists {
    copies: Vec<Copy>,
    /// How many each list has, and where it is itself.
    counts: HashMap<ListId, (i32, usize)>,
    /// Whether RTF can have each list of the document.
    can_be: Vec<bool>,
    /// Whether the paragraphs of each style are items of a deeper level than the first.
    is_deep: Vec<bool>,
    /// Those that have items in a text.
    known: HashSet<ListId>,
    /// What the items name, by where they are in memory: the document stays there while it is written.
    uses: HashMap<*const Paragraph, usize>,
}

/// The number that a paragraph names a list by, from its place.
fn number_of(copy: usize) -> i32 {
    copy as i32 + 1
}

fn is_writable(level: &Level) -> bool {
    let signs = level.label.iter().map(|part| match part {
        LabelPart::Text(text) => text.encode_utf16().count(),
        LabelPart::Number(_) => 1,
    });
    signs.sum::<usize>() <= MOST_SIGNS && numbers::for_level(level.kind).is_some()
}

/// Which styles say, themselves or by one that they are based on, that a paragraph is an item of a deeper level.
fn deep_styles(document: &Document) -> Vec<bool> {
    let styles = &document.styles;
    let mut known = vec![None; styles.len()];
    for i in 0..styles.len() {
        let (mut chain, mut next) = (Vec::new(), Some(i));
        let is_deep = loop {
            let Some((at, style)) = next.and_then(|at| Some((at, styles.get(at)?))) else { break false };
            if let Some(is_deep) = known[at] {
                break is_deep;
            }
            // A circle ends where it closes.
            known[at] = Some(false);
            chain.push(at);
            if let Some(item) = style.item {
                break item.level > 0;
            }
            next = style.based_on.map(|id| id.0 as usize);
        };
        chain.into_iter().for_each(|at| known[at] = Some(is_deep));
    }
    known.into_iter().map(|is_deep| is_deep == Some(true)).collect()
}

impl Lists {
    fn new(document: &Document) -> Lists {
        let can_be = |list: &List| list.levels.iter().take(MOST_LEVELS).all(is_writable);
        let can_be = document.lists.iter().map(can_be).collect();
        Lists { can_be, is_deep: deep_styles(document), ..Lists::default() }
    }

    /// Whether RTF can have the list and the level of an item.
    fn has(&self, document: &Document, item: Item) -> bool {
        let depth = document.lists.get(item.list.0 as usize).map_or(0, |list| list.levels.len());
        usize::from(item.level) < depth.min(MOST_LEVELS) && self.can_be[item.list.0 as usize]
    }

    /// Where the list itself is among those that are written.
    fn place(&mut self, id: ListId, list: &List) -> Option<usize> {
        if let Some(&(_, at)) = self.counts.get(&id) {
            return Some(at);
        }
        let mut starts = [1; MOST_LEVELS];
        starts.iter_mut().zip(&list.levels).for_each(|(start, level)| *start = level.start);
        self.add(id, starts)
    }

    fn add(&mut self, list: ListId, starts: [u32; MOST_LEVELS]) -> Option<usize> {
        let at = self.copies.len();
        if at >= MOST_USES {
            return None;
        }
        let (count, _) = self.counts.entry(list).or_insert((0, at));
        self.copies.push(Copy { list, number: *count, starts });
        *count += 1;
        Some(at)
    }

    /// Puts the lists in the order of the document, each with its copies after it.
    fn sort(&mut self) {
        let mut order: Vec<usize> = (0..self.copies.len()).collect();
        order.sort_by_key(|&at| (self.copies[at].list, self.copies[at].number));
        let mut places = vec![0; order.len()];
        order.iter().enumerate().for_each(|(now, &was)| places[was] = now);
        self.copies.sort_by_key(|copy| (copy.list, copy.number));
        self.counts.values_mut().for_each(|(_, at)| *at = places[*at]);
        self.uses.values_mut().for_each(|at| *at = places[*at]);
    }
}

impl Writer<'_> {
    /// Finds out which list each item names, before there is any text.
    pub(super) fn collect_lists(&mut self) -> Result<(), Error> {
        let document = self.document;
        let mut lists = Lists::new(document);
        for item in document.styles.iter().filter_map(|style| style.item) {
            if lists.has(document, item) {
                lists.place(item.list, &document.lists[item.list.0 as usize]);
            }
        }
        // The text goes first, so that its lists are the least likely to be copies.
        let mut main = (Counter::new(), HashMap::new());
        for section in &document.sections {
            self.collect_items(&section.blocks, &mut lists, &mut main)?;
        }
        for section in &document.sections {
            for bands in [&section.headers, &section.footers] {
                for blocks in [&bands.first, &bands.other, &bands.even].into_iter().flatten() {
                    self.collect_items(blocks, &mut lists, &mut Default::default())?;
                }
            }
        }
        for note in &document.notes {
            self.collect_items(&note.blocks, &mut lists, &mut Default::default())?;
        }
        lists.sort();
        for copy in lists.copies.iter().filter(|copy| copy.number == 0) {
            for level in document.lists[copy.list.0 as usize].levels.iter().take(MOST_LEVELS) {
                self.collect_chars(&level.chars, false);
                if has_sign(level) {
                    self.collect_chars(&level.chars, true);
                }
            }
        }
        self.lists = lists;
        Ok(())
    }

    fn collect_items(
        &mut self,
        blocks: &[Block],
        lists: &mut Lists,
        text: &mut (Counter, HashMap<ListId, Progress>),
    ) -> Result<(), Error> {
        self.enter()?;
        for block in blocks {
            match block {
                Block::Paragraph(p) => {
                    if let Some(copy) = self.use_of(p, lists, text)? {
                        lists.uses.insert(p, copy);
                    }
                }
                Block::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        self.collect_items(&cell.blocks, lists, text)?;
                    }
                }
            }
        }
        self.leave();
        Ok(())
    }

    /// Which list a paragraph names, so that programs show the number before it that its label has. None if none can do that.
    fn use_of(
        &mut self,
        p: &Paragraph,
        lists: &mut Lists,
        (counter, all): &mut (Counter, HashMap<ListId, Progress>),
    ) -> Result<Option<usize>, Error> {
        let Some(item) = p.label.as_ref().and_then(|label| label.item) else { return Ok(None) };
        self.budget.work(MOST_LEVELS)?;
        self.budget.memory(64)?;
        let Some(list) = self.document.lists.get(item.list.0 as usize) else { return Ok(None) };
        let Some(n) = counter.count(list, item) else { return Ok(None) };
        if !lists.has(self.document, item) {
            return Ok(None);
        }
        let (id, at) = (item.list, usize::from(item.level));
        let mut progress = match all.get(&id) {
            Some(&progress) => progress,
            None => {
                // Every text counts by itself, whatever a program does with a list that is in two.
                let mut parts = list.levels.iter().flat_map(|level| &level.label);
                let is_used =
                    !lists.known.insert(id) && parts.any(|part| matches!(part, LabelPart::Number(_)));
                let place = lists.place(id, list);
                let copy = match place {
                    Some(at) if is_used => lists.add(id, lists.copies[at].starts),
                    place => place,
                };
                let Some(copy) = copy else { return Ok(None) };
                Progress { copy, was: [None; MOST_LEVELS], now: [None; MOST_LEVELS] }
            }
        };
        for (was, level) in progress.was[..at].iter_mut().zip(&list.levels) {
            was.get_or_insert(level.start);
        }
        progress.was[at] = Some(n);
        progress.was[at + 1..].fill(None);
        all.insert(id, progress);

        let level = &list.levels[at];
        let language = self.document.default_chars.language.as_deref();
        let label = counter.label(list, id, item.level, language);
        self.budget.work(label.len())?;
        let typed = p.typed_label().iter().fold(String::new(), |text, inline| match &inline.kind {
            InlineKind::Text(more) => text + more,
            InlineKind::Tab => text + "\t",
            _ => text + "\0",
        });
        if !is_same_label(&label, &typed) {
            return Ok(None);
        }
        // What it shows of the levels around it.
        let around: Vec<usize> = level
            .label
            .iter()
            .filter_map(|part| match part {
                LabelPart::Number(k) if usize::from(*k) < at => Some(usize::from(*k)),
                _ => None,
            })
            .collect();
        let was = |k: usize| progress.was[k].unwrap_or(list.levels[k].start);
        let starts = &lists.copies[progress.copy].starts;
        let next = progress.now[at].map_or(starts[at], |n| n.saturating_add(1));
        let fits = next == n && around.iter().all(|&k| progress.now[k].unwrap_or(starts[k]) == was(k));
        if !fits {
            let mut starts = [1; MOST_LEVELS];
            starts.iter_mut().zip(&list.levels).for_each(|(start, level)| *start = level.start);
            (0..at).for_each(|k| starts[k] = was(k));
            starts[at] = n;
            let Some(copy) = lists.add(id, starts) else { return Ok(None) };
            (progress.copy, progress.now) = (copy, [None; MOST_LEVELS]);
        }
        for (now, start) in progress.now[..at].iter_mut().zip(lists.copies[progress.copy].starts) {
            now.get_or_insert(start);
        }
        progress.now[at] = Some(n);
        progress.now[at + 1..].fill(None);
        all.insert(id, progress);
        Ok(Some(progress.copy))
    }

    /// What a paragraph that stands like this says of the list that it is an item of. Whether it is one in the file.
    pub(super) fn item(&mut self, p: &Paragraph, style: Option<StyleId>, paras: &ParaProps) -> bool {
        let Some(&copy) = self.lists.uses.get(&(p as *const Paragraph)) else { return false };
        let Some(item) = p.label.as_ref().and_then(|label| label.item) else { return false };
        let levels = self.document.lists.get(item.list.0 as usize).map_or(&[][..], |list| &list.levels);
        if let Some(level) = levels.get(usize::from(item.level)) {
            // Where the level says something, it goes without saying in the paragraph that it is that.
            for (word, own, of_level) in
                [("li", paras.left, level.paras.left), ("fi", paras.first_line, level.paras.first_line)]
            {
                let is_none = |length: Option<Length>| length.unwrap_or_default() == Length::ZERO;
                if is_none(own) && !is_none(of_level) {
                    self.out.number(word, 0);
                }
            }
        }
        self.names(copy, item.level, style);
        true
    }

    /// Names a list by its place, and a level.
    fn names(&mut self, copy: usize, level: u8, style: Option<StyleId>) {
        self.out.number("ls", number_of(copy));
        // As Word does, the first level goes without saying. If two styles say it, LibreOffice 26.2 shows no labels in the
        // paragraphs of the second. But if it is not said, it takes the level of the style that this stands in.
        if level > 0 || style.is_some_and(|id| self.lists.is_deep.get(id.0 as usize) == Some(&true)) {
            self.out.number("ilvl", level.into());
        }
    }

    /// What a style that is based on this one says of the list that its paragraphs are items of.
    pub(super) fn item_of_style(&mut self, item: Item, base: Option<StyleId>) {
        match self.lists.counts.get(&item.list).filter(|_| self.lists.has(self.document, item)) {
            Some(&(_, at)) => self.names(at, item.level, base),
            None => self.lose(What::List, How::Dropped),
        }
    }

    // The tables.

    pub(super) fn list_tables(&mut self) -> Result<(), Error> {
        let copies = std::mem::take(&mut self.lists.copies);
        if copies.is_empty() {
            return Ok(());
        }
        self.out.open();
        self.out.star();
        self.out.word("listtable");
        for copy in &copies {
            self.out.line();
            self.list(copy)?;
        }
        self.out.close();
        self.out.line();
        self.out.open();
        self.out.star();
        self.out.word("listoverridetable");
        for (i, copy) in copies.iter().enumerate() {
            self.budget.memory(6 * TOKEN)?;
            self.out.open();
            self.out.word("listoverride");
            self.out.number("listid", self.id_of(copy));
            self.out.number("listoverridecount", 0);
            self.out.number("ls", number_of(i));
            self.out.close();
        }
        self.out.close();
        self.out.line();
        Ok(())
    }

    fn id_of(&self, copy: &Copy) -> i32 {
        let at = self.lists.counts.get(&copy.list).map_or(0, |&(_, at)| at);
        number_of(at) * COPIES + copy.number
    }

    fn list(&mut self, copy: &Copy) -> Result<(), Error> {
        let document = self.document;
        let list = &document.lists[copy.list.0 as usize];
        let before = self.out.len();
        self.out.open();
        self.out.word("list");
        self.out.number("listtemplateid", self.id_of(copy) / COPIES);
        // It has one level or nine.
        let count = if list.levels.len() == 1 { 1 } else { MOST_LEVELS };
        if count == 1 {
            self.out.word("listsimple");
        }
        let filler = filler();
        let levels = list.levels.iter().chain(std::iter::repeat(&filler)).take(count);
        for (level, &start) in levels.zip(&copy.starts) {
            self.level(level, start);
        }
        self.out.open();
        self.out.word("listname");
        self.out.text(b";");
        self.out.close();
        self.out.number("listid", self.id_of(copy));
        self.out.close();
        self.budget.memory((self.out.len() - before) * TOKEN)?;
        self.paid = self.out.len();
        Ok(())
    }

    fn level(&mut self, level: &Level, start: u32) {
        self.out.line();
        self.out.open();
        self.out.word("listlevel");
        // One without a number has a sign.
        let has_text =
            level.label.iter().any(|part| matches!(part, LabelPart::Text(text) if !text.is_empty()));
        let has_number = level.label.iter().any(|part| matches!(part, LabelPart::Number(_)));
        let is_sign = has_text && !has_number && level.kind == Default::default();
        let kind = if is_sign { numbers::SIGN } else { numbers::for_level(level.kind).unwrap_or(0) };
        let side = match level.alignment {
            Alignment::Center => 1,
            Alignment::Right => 2,
            _ => 0,
        };
        let after = match level.after {
            LabelEnd::Tab => 0,
            LabelEnd::Space => 1,
            LabelEnd::Nothing => 2,
        };
        for (word, n) in [
            // The second of each is for programs that tell them apart, and holds there.
            ("levelnfc", kind),
            ("levelnfcn", kind),
            ("leveljc", side),
            ("leveljcn", side),
            ("levelfollow", after),
            ("levelstartat", i32::try_from(start).unwrap_or(i32::MAX)),
        ] {
            self.out.number(word, n);
        }
        // What it shows, after how long that is, and where in it there are numbers.
        let mut places = Vec::new();
        let mut count = 0u8;
        for part in &level.label {
            match part {
                LabelPart::Text(text) => count += text.encode_utf16().count() as u8,
                LabelPart::Number(_) => {
                    count += 1;
                    places.push(count);
                }
            }
        }
        self.out.open();
        self.out.word("leveltext");
        self.out.hex(count);
        for part in &level.label {
            match part {
                LabelPart::Text(text) => self.plain_text(text),
                LabelPart::Number(k) => self.out.hex(*k),
            }
        }
        self.out.text(b";");
        self.out.close();
        self.out.open();
        self.out.word("levelnumbers");
        places.into_iter().for_each(|place| self.out.hex(place));
        self.out.text(b";");
        self.out.close();
        if level.has_plain_numbers {
            self.out.number("levellegal", 1);
        }
        self.chars(&level.chars, None);
        if has_sign(level)
            && let Some(name) = level.chars.font.clone()
            && let Some(&number) = self.font_numbers.get(&(name, true))
        {
            self.out.number("f", number);
        }
        // Of a paragraph it can say only this. Each says that itself too.
        let ParaProps { left, first_line, tabs, .. } = level.paras.clone();
        self.paras(&ParaProps { left, first_line, ..ParaProps::default() }, None);
        if tabs.as_ref().is_some_and(|tabs| !tabs.is_empty()) {
            self.out.word("jclisttab");
            self.paras(&ParaProps { tabs, ..ParaProps::default() }, None);
        }
        self.out.close();
    }
}

fn has_sign(level: &Level) -> bool {
    level.label.iter().any(|part| matches!(part, LabelPart::Text(text) if text.contains(is_sign)))
}
