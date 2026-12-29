//! Numbers and signs before paragraphs: which of them a list can say.

use std::collections::HashMap;
use std::ops::Range;

use docmeleon_core::{Budget, Error, How, Place as Where, What};
use docmeleon_text::*;

use super::Builder;
use super::story::{Jump, Open, Story};
use super::styles::plain_chars;

/// How many levels an outline has.
pub(crate) const LEVELS: usize = 8;
/// What was typed before a number is a part of it if it is no longer than this: "Article 1".
const LONGEST_START: usize = 24;
/// The labels of a level that look in more ways than this are not all looked at.
const MOST_LOOKS: usize = 16;

/// An outline as a file defines it.
#[derive(Debug)]
pub(crate) struct Outline {
    /// What the numbers of each level look like; none for signs, and for what the document has no kind for.
    pub(crate) kinds: [Option<NumberKind>; LEVELS],
    /// What stands before an item of each level, as far as that is known.
    pub(crate) labels: Vec<Vec<LabelPart>>,
}

/// The outlines of a document on its way, and the numbers in its text.
#[derive(Default)]
pub(crate) struct Numbers {
    outlines: Vec<Outline>,
    /// By what tells each from the others in its file.
    known: HashMap<Vec<u8>, u32>,
    shown: Vec<Shown>,
}

/// A number or a sign as the text shows it.
struct Shown {
    parts: Vec<LabelPart>,
    /// The numbers in it, by their levels.
    numbers: [Option<u32>; LEVELS],
    /// Where it stands, to say so if it stays text.
    at: u64,
}

/// A number that has come in a paragraph.
pub(crate) struct Number {
    /// Which of those in the text.
    shown: usize,
    outline: u32,
    level: u8,
    /// The first of the paragraph's inlines after it.
    end: usize,
}

/// A level of a list, as its items have it.
struct Seen {
    parts: Vec<LabelPart>,
    after: LabelEnd,
    /// How the labels look, and how many look so.
    looks: Vec<Look>,
    /// How many look as the mark of their paragraph has it.
    plain: u32,
    paras: ParaProps,
}

/// How a label looks.
struct Look {
    look: CharProps,
    /// What must be said of it because the mark of a paragraph has it otherwise.
    said: CharProps,
    count: u32,
}

impl Seen {
    /// What a level says of how its labels look, so that it is right for most of them.
    fn chars(&self) -> CharProps {
        let most = self.looks.iter().max_by_key(|look| look.count).filter(|look| look.count > self.plain);
        most.map_or_else(CharProps::default, |look| look.look.where_said(&look.said, &CharProps::default()))
    }
}

/// The items of an outline.
#[derive(Default)]
struct Items {
    levels: [Option<Seen>; LEVELS],
    list: Option<ListId>,
}

impl Numbers {
    /// The number of an outline here, which `key` tells from the others.
    pub(crate) fn outline(
        &mut self,
        key: &[u8],
        budget: &mut Budget,
        make: impl FnOnce() -> Outline,
    ) -> Result<u32, Error> {
        if let Some(&known) = self.known.get(key) {
            return Ok(known);
        }
        let outline = make();
        let texts = outline.labels.iter().flatten().count();
        budget.memory(size_of::<Outline>() + key.len() + texts * (size_of::<LabelPart>() + 16) + 64)?;
        let id = u32::try_from(self.outlines.len()).unwrap_or(u32::MAX);
        self.outlines.push(outline);
        self.known.insert(key.to_owned(), id);
        Ok(id)
    }
}

impl Builder {
    /// The text from here on is not one with that before it.
    pub(crate) fn cut(&mut self, story: &mut Story) -> usize {
        story.open.is_cut = true;
        story.open.inlines.len()
    }

    /// What was put in the paragraph since `from` starts with the number or the sign of an item: up to `end`. The numbers of levels
    /// stand at these `places` in it.
    pub(crate) fn number(
        &mut self,
        story: &mut Story,
        (from, end): (usize, usize),
        (outline, level): (u32, u8),
        places: &[(u8, Range<usize>)],
    ) -> Result<(), Error> {
        story.open.is_cut = true;
        let open = &mut story.open;
        let kinds = &self.numbers.outlines[outline as usize].kinds;
        let is_free = open.number.is_none() && usize::from(level) < LEVELS;
        let found =
            start_of(open, from, &self.document.default_chars).filter(|_| is_free).and_then(|start| {
                let shown = text_of(open.inlines.get(from..end)?).filter(|text| !text.is_empty())?;
                parts(&start, &shown, level, places, kinds)
            });
        let Some((parts, numbers)) = found else {
            self.lose(What::List, How::Replaced);
            return Ok(());
        };
        self.budget.memory(size_of::<Shown>() + parts.len() * (size_of::<LabelPart>() + 16))?;
        let end = end - open.start_at_tab(from);
        open.number = Some(Number { shown: self.numbers.shown.len(), outline, level, end });
        self.numbers.shown.push(Shown { parts, numbers, at: self.paragraph });
        Ok(())
    }

    /// Makes items of the numbers in the text that a list can say, and text of the others.
    pub(crate) fn settle_numbers(&mut self) -> Result<(), Error> {
        let Numbers { outlines, shown, .. } = std::mem::take(&mut self.numbers);
        if shown.is_empty() {
            return Ok(());
        }
        let Document { lists, sections, notes, default_chars, default_paras, .. } = &mut self.document;
        let (budget, losses) = (&mut self.budget, &mut self.losses);
        budget.memory(outlines.len() * size_of::<(Items, [Option<u32>; LEVELS])>() + 2 * shown.len())?;
        let mut all: Vec<Items> = Vec::new();
        all.resize_with(outlines.len(), Items::default);
        let mut is_item = vec![false; shown.len()];

        // What the items of each level have in common.
        paragraphs(sections, notes, budget, &mut |_, p, budget| {
            let Some((item, at)) = provisional(p) else { return Ok(()) };
            budget.work(1 + p.typed_label().len())?;
            let Some(look) = look_of(p.typed_label(), default_chars) else { return Ok(()) };
            let has_tab = p.typed_label().iter().any(|inline| inline.kind == InlineKind::Tab);
            let after = if has_tab { LabelEnd::Tab } else { LabelEnd::Nothing };
            let seen = &mut all[item.list.0 as usize].levels[usize::from(item.level)];
            let seen = seen.get_or_insert_with(|| {
                let ParaProps { left, first_line, .. } = p.props.over(default_paras);
                Seen {
                    parts: shown[at].parts.clone(),
                    after,
                    looks: Vec::new(),
                    plain: 0,
                    paras: ParaProps { left, first_line, ..ParaProps::default() },
                }
            });
            if seen.parts != shown[at].parts {
                return Ok(());
            }
            if !has_tab {
                // Where only some have a tab, it is a part of the text.
                seen.after = LabelEnd::Nothing;
            }
            let of_mark = Level::default().label_props(&p.mark.over(default_chars));
            let said = look.beyond(&of_mark, &plain_chars());
            seen.plain += u32::from(is_same(&look, &of_mark));
            match seen.looks.iter().position(|known| known.look == look) {
                Some(i) => {
                    let known = &mut seen.looks[i];
                    (known.said, known.count) = (known.said.over(&said), known.count + 1);
                }
                None if seen.looks.len() < MOST_LOOKS => seen.looks.push(Look { look, said, count: 1 }),
                None => {}
            }
            is_item[at] = true;
            Ok(())
        })?;

        let mut counts: HashMap<usize, [Option<u32>; LEVELS]> = HashMap::new();
        let mut now = 0;
        // A header may be there for more than one section, and is told once.
        let mut is_told = vec![false; shown.len()];
        paragraphs(sections, notes, budget, &mut |text, p, budget| {
            let Some((item, at)) = provisional(p) else { return Ok(()) };
            if text != now {
                counts.clear();
                now = text;
            }
            let (of, level) = (item.list.0 as usize, usize::from(item.level));
            let (Items { levels, list }, counts) = (&mut all[of], counts.entry(of).or_default());
            let numbers = &shown[at].numbers;
            // The numbers of the levels around it have to be those that the list has come to.
            let is_so = is_item[at]
                && shown[at].parts.iter().all(|part| match part {
                    LabelPart::Number(k) if *k < item.level => {
                        numbers[usize::from(*k)] == Some(counts[usize::from(*k)].unwrap_or(1))
                    }
                    _ => true,
                });
            let seen = levels[level].as_ref().filter(|seen| {
                let level = Level { chars: seen.chars(), ..Level::default() };
                let shows = level.label_props(&p.mark.over(default_chars));
                is_so && look_of(p.typed_label(), default_chars).is_some_and(|look| is_same(&look, &shows))
            });
            let Some(seen) = seen else {
                if !std::mem::replace(&mut is_told[at], true) {
                    losses.add(What::List, How::Replaced, Where::Paragraph(shown[at].at));
                }
                let label = p.label.take().unwrap_or_default();
                p.inlines.splice(..0, label.inlines);
                join(&mut p.inlines);
                return Ok(());
            };
            let next = counts[level].map_or(1, |n: u32| n.saturating_add(1));
            let number = numbers[level].unwrap_or(next);
            counts[..level].iter_mut().for_each(|count| *count = count.or(Some(1)));
            counts[level] = Some(number);
            counts[level + 1..].fill(None);
            let Some(label) = &mut p.label else { return Ok(()) };
            // Marks of places are in the text, and so is a tab that not all have.
            let has_tab = seen.after == LabelEnd::Tab;
            let is_label = |inline: &Inline| match inline.kind {
                InlineKind::Text(_) => true,
                InlineKind::Tab => has_tab,
                _ => false,
            };
            let (mut inlines, rest): (Vec<Inline>, Vec<Inline>) =
                std::mem::take(&mut label.inlines).into_iter().partition(is_label);
            // All of it looks the same, so it can have the same style.
            let style = inlines.first().and_then(|inline| inline.style);
            inlines.iter_mut().for_each(|inline| inline.style = style);
            label.inlines = inlines;
            join(&mut label.inlines);
            p.inlines.splice(..0, rest);
            let id = match *list {
                Some(id) => id,
                None => {
                    let new = list_of(&outlines[of], levels);
                    let texts = new.levels.iter().map(|level| level.label.len()).sum::<usize>();
                    let parts = texts * (size_of::<LabelPart>() + 16);
                    budget.memory(size_of::<List>() + size_of_val(&new.levels[..]) + parts)?;
                    let id = ListId(u32::try_from(lists.len()).unwrap_or(u32::MAX));
                    lists.push(new);
                    *list.insert(id)
                }
            };
            label.item =
                Some(Item { list: id, level: item.level, start: (number != next).then_some(number) });
            Ok(())
        })
    }
}

impl Open {
    /// The first line starts where the tabs before `from` go to, without them. This gives how many there were.
    fn start_at_tab(&mut self, from: usize) -> usize {
        let is_before = |jump: &&Jump| jump.at < from;
        let Some(last) = self.jumps.iter().rfind(is_before) else { return 0 };
        self.start = Some(last.target);
        let before = self.inlines.len();
        let mut at = 0..;
        self.inlines.retain(|inline| at.next() >= Some(from) || inline.kind != InlineKind::Tab);
        let gone = before - self.inlines.len();
        self.jumps.retain(|jump| jump.at >= from);
        self.jumps.iter_mut().for_each(|jump| jump.at -= gone);
        gone
    }

    /// Takes the number out of the paragraph, with what is before it, and with the tab after it. The item says which outline it is
    /// of, and which of the numbers in the text it is.
    pub(crate) fn take_label(&mut self) -> Option<TakenLabel> {
        let Number { shown, outline, level, end } = self.number.take()?;
        let is_plain = |jump: &Jump| {
            (jump.at, jump.kind, jump.leader, jump.is_between) == (end, TabKind::Left, TabLeader::None, false)
        };
        let end = end + usize::from(self.jumps.iter().any(is_plain));
        let start = u32::try_from(shown).ok()?;
        Some(TakenLabel { end, item: Item { list: ListId(outline), level, start: Some(start) } })
    }
}

/// How much of a paragraph is its label, and what that is.
pub(crate) struct TakenLabel {
    pub(crate) end: usize,
    pub(crate) item: Item,
}

/// The outline that an item is of and the place of its number, before it is known which list that will be.
fn provisional(p: &Paragraph) -> Option<(Item, usize)> {
    let item = p.label.as_ref()?.item?;
    Some((item, item.start? as usize))
}

fn is_same(look: &CharProps, other: &CharProps) -> bool {
    look.over(&plain_chars()) == other.over(&plain_chars())
}

/// How the letters of a label look, if they all look the same.
fn look_of(label: &[Inline], default: &CharProps) -> Option<CharProps> {
    let mut letters = label.iter().filter(|inline| matches!(inline.kind, InlineKind::Text(_)));
    let first = letters.next()?;
    letters.all(|inline| inline.props == first.props).then(|| first.props.over(default))
}

/// Makes one of texts next to each other that look the same.
fn join(inlines: &mut Vec<Inline>) {
    inlines.dedup_by(|next, last| {
        let is_same = next.style == last.style && next.props == last.props;
        match (&next.kind, &mut last.kind) {
            (InlineKind::Text(more), InlineKind::Text(text)) if is_same => {
                text.push_str(more);
                true
            }
            _ => false,
        }
    });
}

/// The text of these, if there is nothing else.
fn text_of(inlines: &[Inline]) -> Option<String> {
    let mut out = String::new();
    for inline in inlines {
        match &inline.kind {
            InlineKind::Text(text) => out.push_str(text),
            _ => return None,
        }
    }
    Some(out)
}

/// What was typed before a number, if the number can be one of the paragraph.
fn start_of(open: &Open, from: usize, default: &CharProps) -> Option<String> {
    if open.lines > 0 || open.link.is_some() || open.date.is_some() || open.is_box {
        return None;
    }
    // In the middle of a line, a tab before it moves the whole line.
    let alignment = open.state.as_ref().map(|state| state.alignment);
    let is_from_left = matches!(alignment, Some(Alignment::Left | Alignment::Justify));
    let mut start = String::new();
    for inline in open.inlines.get(..from)? {
        match &inline.kind {
            InlineKind::Bookmark(_) => {}
            InlineKind::Text(text) if start.len() + text.len() <= LONGEST_START => start.push_str(text),
            // Tabs only say where it starts.
            InlineKind::Tab if start.is_empty() && is_from_left && !has_line(&inline.props.over(default)) => {
            }
            _ => return None,
        }
    }
    let is_plain =
        |jump: &Jump| (jump.kind, jump.leader, jump.is_between) == (TabKind::Left, TabLeader::None, false);
    // Only a word before it belongs to it, and not a sentence.
    let is_so = open.jumps.iter().filter(|jump| jump.at < from).all(is_plain);
    (is_so && start.split_whitespace().count() <= 1).then_some(start)
}

/// Whether there is something to see where nothing is.
fn has_line(props: &CharProps) -> bool {
    let has_line = props.underline.is_some_and(|line| line != Underline::None);
    has_line || props.strike.is_some_and(|line| line != Strike::None) || props.background.is_some()
}

/// What a label is made of, and the numbers in it.
fn parts(
    start: &str,
    shown: &str,
    level: u8,
    places: &[(u8, Range<usize>)],
    kinds: &[Option<NumberKind>; LEVELS],
) -> Option<(Vec<LabelPart>, [Option<u32>; LEVELS])> {
    let mut out = Vec::new();
    let mut numbers = [None; LEVELS];
    let mut text = start.to_owned();
    let mut at = 0;
    for (of, place) in places {
        text.push_str(shown.get(at..place.start)?);
        if !text.is_empty() {
            out.push(LabelPart::Text(std::mem::take(&mut text)));
        }
        let kind = (*kinds.get(usize::from(*of))?)?;
        let number = value(kind, shown.get(place.clone())?)?;
        (*of <= level && numbers[usize::from(*of)].replace(number).is_none()).then_some(())?;
        out.push(LabelPart::Number(*of));
        at = place.end;
    }
    text.push_str(shown.get(at..)?);
    if !text.is_empty() {
        out.push(LabelPart::Text(text));
    }
    // A sign has no number, and what has numbers has its own.
    let is_right = places.is_empty() || numbers.get(usize::from(level)).is_some_and(Option::is_some);
    is_right.then_some((out, numbers))
}

/// The number that is shown so.
fn value(kind: NumberKind, shown: &str) -> Option<u32> {
    let n = match kind {
        NumberKind::Decimal | NumberKind::TwoDigits => shown.parse().ok()?,
        NumberKind::LowerLetter | NumberKind::UpperLetter => {
            let first = shown.bytes().next()?.to_ascii_lowercase();
            let rounds = u32::try_from(shown.len()).ok()? - 1;
            u32::from(first.checked_sub(b'a')?) + 1 + 26 * rounds
        }
        NumberKind::LowerRoman | NumberKind::UpperRoman => {
            let digit = |byte: u8| match byte.to_ascii_lowercase() {
                b'i' => 1,
                b'v' => 5,
                b'x' => 10,
                b'l' => 50,
                b'c' => 100,
                b'd' => 500,
                b'm' => 1000,
                _ => 0,
            };
            let digits: Vec<u32> = shown.bytes().take(40).map(digit).collect();
            let of = |i: usize| digits.get(i).copied().unwrap_or(0);
            let (plus, minus): (Vec<usize>, _) = (0..digits.len()).partition(|&i| of(i) >= of(i + 1));
            let sum = |places: Vec<usize>| places.into_iter().map(of).sum::<u32>();
            sum(plus).checked_sub(sum(minus))?
        }
        _ => return None,
    };
    // Only what the document shows the same again.
    (kind.show(n, None) == shown).then_some(n)
}

/// Finds the numbers in a label that names no places: that of the level itself comes last, after those of the levels around it.
pub(crate) fn places(shown: &str, level: u8) -> Vec<(u8, Range<usize>)> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for (at, c) in shown.char_indices().filter(|(_, c)| c.is_ascii_alphanumeric()) {
        match found.last_mut() {
            Some(last) if last.end == at => last.end = at + c.len_utf8(),
            _ => found.push(at..at + c.len_utf8()),
        }
    }
    let first = (usize::from(level) + 1).checked_sub(found.len());
    first.map_or_else(Vec::new, |first| (first as u8..).zip(found).collect())
}

/// The list of an outline of which these are the items.
fn list_of(outline: &Outline, seen: &[Option<Seen>; LEVELS]) -> List {
    let count = seen.iter().rposition(Option::is_some).map_or(0, |last| last + 1).max(outline.labels.len());
    let level = |i: usize| {
        let kind = outline.kinds[i].unwrap_or_default();
        match &seen[i] {
            Some(seen) => Level {
                kind,
                label: seen.parts.clone(),
                after: seen.after,
                chars: seen.chars(),
                paras: seen.paras.clone(),
                ..Level::default()
            },
            None => {
                let usual = || vec![LabelPart::Number(i as u8), LabelPart::Text(".".to_owned())];
                let label = outline.labels.get(i).filter(|label| !label.is_empty()).cloned();
                Level { kind, label: label.unwrap_or_else(usual), ..Level::default() }
            }
        }
    };
    List { levels: (0..count.min(LEVELS)).map(level).collect(), own: Vec::new() }
}

/// What is done with a paragraph. The first number tells which text it is in: 0 for that of the sections, which is one, and
/// another for each header, footer and note.
type Each<'e> = &'e mut dyn FnMut(usize, &mut Paragraph, &mut Budget) -> Result<(), Error>;

/// Goes through all paragraphs of a document, in the order in which lists are counted.
pub(super) fn paragraphs(
    sections: &mut [Section],
    notes: &mut [Note],
    budget: &mut Budget,
    each: Each<'_>,
) -> Result<(), Error> {
    for section in &mut *sections {
        in_blocks(&mut section.blocks, 0, budget, each)?;
    }
    let bands = sections.iter_mut().flat_map(|section| [&mut section.headers, &mut section.footers]);
    let bands = bands.flat_map(|bands| [&mut bands.other, &mut bands.first, &mut bands.even]).flatten();
    let others = bands.chain(notes.iter_mut().map(|note| &mut note.blocks));
    for (i, blocks) in others.enumerate() {
        in_blocks(blocks, i + 1, budget, each)?;
    }
    Ok(())
}

fn in_blocks(blocks: &mut [Block], text: usize, budget: &mut Budget, each: Each<'_>) -> Result<(), Error> {
    budget.work(blocks.len())?;
    for block in blocks {
        match block {
            Block::Paragraph(p) => each(text, p, budget)?,
            Block::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                    in_blocks(&mut cell.blocks, text, budget, each)?;
                }
            }
        }
    }
    Ok(())
}
