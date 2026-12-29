//! Lists: which number or sign stands before a paragraph.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Error, How, What};
use docmeleon_packing::xml::Element;
use docmeleon_text::{
    Block, CharProps, Counter, InlineKind, Item, Label, LabelEnd, LabelPart, Level, List, ListId, NumberKind,
    ParaProps,
};

use super::Reader;
use super::story::Line;
use super::styles::tabs_of;
use crate::names::{Names, Of};
use crate::props::{ListWords, plain};

/// What stands for the number in the text of a label.
const NUMBER: &str = "%L";

/// What stands before the items of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Number(NumberKind),
    Sign(&'static str),
    None,
}

/// The kinds by the numbers that a file has for them, with their names. The signs are those that a program without the fonts of the time
/// can show: AbiWord has them from Symbol and Dingbats.
const KINDS: [(&str, Kind); 16] = [
    ("Numbered List", Kind::Number(NumberKind::Decimal)),
    ("Lower Case List", Kind::Number(NumberKind::LowerLetter)),
    ("Upper Case List", Kind::Number(NumberKind::UpperLetter)),
    ("Lower Roman List", Kind::Number(NumberKind::LowerRoman)),
    ("Upper Roman List", Kind::Number(NumberKind::UpperRoman)),
    ("Bullet List", Kind::Sign("•")),
    ("Dashed List", Kind::Sign("–")),
    ("Square List", Kind::Sign("■")),
    ("Triangle List", Kind::Sign("▲")),
    ("Diamond List", Kind::Sign("♦")),
    ("Star List", Kind::Sign("✳")),
    ("Implies List", Kind::Sign("⇒")),
    ("Tick List", Kind::Sign("✓")),
    ("Box List", Kind::Sign("❒")),
    ("Hand List", Kind::Sign("☞")),
    ("Heart List", Kind::Sign("♥")),
];

/// What a file says of a list.
#[derive(Default)]
struct Said {
    parent: Option<String>,
    kind: Option<Kind>,
    words: ListWords,
}

/// Where a list of the file is in the document. A list in another one is a level of the same list there.
#[derive(Clone)]
struct Found {
    list: ListId,
    level: u8,
    /// Its number with those around it, as the label of a list in it has them; none if it has signs.
    number: Option<Rc<[LabelPart]>>,
}

#[derive(Default)]
pub(super) struct Lists {
    said: HashMap<String, Said>,
    found: HashMap<String, Option<Found>>,
}

/// The numbers of the lists in one text: all of the document, or a header or a note.
#[derive(Default)]
pub(super) struct Counts {
    /// The last number of each of the file's lists, which all count for themselves.
    last: HashMap<(ListId, String), u32>,
}

/// What a paragraph says of its place in a list.
pub(super) struct Place {
    pub(super) id: String,
    pub(super) parent: Option<String>,
    pub(super) words: ListWords,
    pub(super) paras: ParaProps,
}

impl Reader<'_> {
    /// Takes what the file says of a list.
    pub(super) fn list(&mut self, element: &Element<Of>) -> Result<(), Error> {
        let get = |name: &str| element.attr(name).filter(|value| !matches!(*value, "" | "NULL"));
        let Some(id) = get("id") else { return Ok(()) };
        let kind = get("type").and_then(|kind| kind.parse::<usize>().ok());
        let said = Said {
            parent: get("parentid").filter(|parent| *parent != "0").map(str::to_owned),
            kind: kind
                .map(|kind| KINDS.get(kind).map_or(Kind::Number(NumberKind::Decimal), |(_, kind)| *kind)),
            words: ListWords {
                start: get("start-value").and_then(|start| start.parse().ok()),
                label: get("list-delim").map(str::to_owned),
                between: get("list-decimal").map(str::to_owned),
                ..ListWords::default()
            },
        };
        let size = element.attributes.iter().map(|a| a.value.len()).sum::<usize>();
        self.budget.memory(2 * size + 2 * size_of::<Said>() + 100)?;
        self.lists.said.insert(id.to_owned(), said);
        Ok(())
    }

    /// Where a list is in the document; it is made if it is not there yet.
    fn find_list(
        &mut self,
        id: &str,
        parent: Option<&str>,
        words: &ListWords,
        after: LabelEnd,
        depth: usize,
    ) -> Result<Option<Found>, Error> {
        if let Some(found) = self.lists.found.get(id) {
            return Ok(found.clone());
        }
        let none = Said::default();
        let said = self.lists.said.get(id).unwrap_or(&none);
        let by_name = words.kind.as_deref().and_then(kind_of);
        let kind = said.kind.or(by_name).unwrap_or(Kind::Number(NumberKind::Decimal));
        let start = said.words.start.or(words.start).unwrap_or(1);
        // There is no letter before the first one.
        let has_zero = kind == Kind::Number(NumberKind::Decimal);
        let start = if has_zero { start } else { start.max(1) };
        let text = said.words.label.as_ref().or(words.label.as_ref()).map(|label| plain(label));
        let text = text.filter(|text| !text.is_empty()).unwrap_or(NUMBER.to_owned());
        let between = said.words.between.as_ref().or(words.between.as_ref()).map(|text| plain(text));
        let parent = said.parent.clone().or(parent.map(str::to_owned));
        let font = words.font.clone().filter(|_| matches!(kind, Kind::Number(_)));
        // One that is in itself, by whatever way, is in none.
        let parent = parent.filter(|parent| *parent != id && depth < List::MOST_LEVELS);
        let around = match parent {
            Some(parent)
                if self.lists.said.contains_key(&parent) || self.lists.found.contains_key(&parent) =>
            {
                self.find_list(&parent, None, &ListWords::default(), after, depth + 1)?
            }
            _ => None,
        };
        let found = match kind {
            Kind::None => None,
            _ => {
                self.budget.memory(4 * (text.len() + id.len()) + 8 * size_of::<LabelPart>() + 200)?;
                let level = Level {
                    start: if matches!(kind, Kind::Number(_)) { start } else { 1 },
                    after,
                    chars: CharProps { font, ..CharProps::default() },
                    ..Level::default()
                };
                Some(self.make_level(kind, level, &text, between.as_deref(), around)?)
            }
        };
        self.lists.found.insert(id.to_owned(), found.clone());
        Ok(found)
    }

    /// Makes a level in the list around it, or in a new one.
    fn make_level(
        &mut self,
        kind: Kind,
        mut level: Level,
        text: &str,
        between: Option<&str>,
        around: Option<Found>,
    ) -> Result<Found, Error> {
        let lists = &mut self.document.lists;
        let mut around = around;
        if let Some(found) = &around
            && lists[found.list.0 as usize].levels.len() == List::MOST_LEVELS
        {
            around = None;
            self.lose(What::List, How::Approximated);
        }
        let lists = &mut self.document.lists;
        let list = around.as_ref().map_or(ListId(lists.len() as u32), |found| found.list);
        if around.is_none() {
            self.budget.memory(2 * size_of::<List>())?;
            lists.push(List::default());
        }
        let levels = &mut lists[list.0 as usize].levels;
        let first = around.as_ref().map_or(0, |found| usize::from(found.level) + 1);
        // Its place depends on whether another list beside it is the same, and the label on its place.
        let label_at = |at: usize| -> (Vec<LabelPart>, Option<Rc<[LabelPart]>>) {
            let Kind::Number(_) = kind else {
                let sign = if let Kind::Sign(sign) = kind { sign } else { "" };
                return (vec![LabelPart::Text(text.replacen(NUMBER, sign, 1))], None);
            };
            let mut number = Vec::new();
            if let (Some(outer), Some(between)) =
                (around.as_ref().and_then(|found| found.number.as_ref()), between)
            {
                number.extend(outer.iter().cloned());
                number.push(LabelPart::Text(between.to_owned()));
            }
            number.push(LabelPart::Number(at as u8));
            let mut label = Vec::new();
            let (before, behind) = text.split_once(NUMBER).unwrap_or((text, ""));
            label.push(LabelPart::Text(before.to_owned()));
            if text.contains(NUMBER) {
                label.extend(number.iter().cloned());
            }
            label.push(LabelPart::Text(behind.to_owned()));
            label.retain(|part| !matches!(part, LabelPart::Text(text) if text.is_empty()));
            (label, Some(number.into()))
        };
        if let Kind::Number(kind) = kind {
            level.kind = kind;
        }
        let known = (first..levels.len()).find(|&at| {
            let known = Level { paras: ParaProps::default(), ..levels[at].clone() };
            known == Level { label: label_at(at).0, ..level.clone() }
        });
        let at = known.unwrap_or(levels.len());
        let (label, number) = label_at(at);
        if known.is_none() {
            self.budget.memory(2 * size_of::<Level>())?;
            levels.push(Level { label, ..level });
        }
        Ok(Found { list, level: at as u8, number })
    }

    /// The number or the sign before a paragraph, that a field at its start stands for.
    pub(super) fn label(
        &mut self,
        place: Place,
        line: &mut Line,
        counts: &mut Counts,
    ) -> Result<Option<Label>, Error> {
        let has_tab = matches!(line.inlines.first(), Some(inline) if inline.kind == InlineKind::Tab);
        let after = if has_tab { LabelEnd::Tab } else { LabelEnd::Nothing };
        let Place { id, parent, words, paras } = place;
        let Some(found) = self.find_list(&id, parent.as_deref(), &words, after, 0)? else { return Ok(None) };
        let list = &mut self.document.lists[found.list.0 as usize];
        let level = &mut list.levels[usize::from(found.level)];
        if level.paras == ParaProps::default() {
            self.budget.memory(tabs_of(&paras))?;
            level.paras = ParaProps {
                left: paras.left,
                first_line: paras.first_line,
                tabs: paras.tabs,
                ..ParaProps::default()
            };
        }
        let mut is_other = false;
        match level.after {
            LabelEnd::Tab if has_tab => {
                line.inlines.remove(0);
            }
            // The label says it, and the text does not.
            LabelEnd::Tab => is_other = true,
            _ => {}
        }
        let mut item = Item { list: found.list, level: found.level, start: None };
        if found.number.is_some() {
            let start = level.start;
            self.budget.memory(2 * (id.len() + 48))?;
            let last = counts.last.entry((found.list, id));
            item.start = Some(*last.and_modify(|last| *last = last.saturating_add(1)).or_insert(start));
        }
        if is_other {
            self.lose(What::List, How::Approximated);
        }
        // What stands there is known when all of the text is.
        Ok(Some(Label { inlines: Vec::new(), item: Some(item) }))
    }

    /// Shows the numbers before the paragraphs of a text, now that all stand where they belong. Each has its own: those that it would have
    /// without being told are not said.
    pub(super) fn show_labels(&mut self, blocks: &mut [Block], counter: &mut Counter) -> Result<(), Error> {
        for block in blocks {
            let paragraph = match block {
                Block::Paragraph(paragraph) => paragraph,
                Block::Table(table) => {
                    for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                        self.show_labels(&mut cell.blocks, counter)?;
                    }
                    continue;
                }
            };
            let Some(label) = &mut paragraph.label else { continue };
            let Some(item) = &mut label.item else { continue };
            let list = &self.document.lists[item.list.0 as usize];
            if item.start.is_some_and(|number| number == counter.next(list, item.list, item.level)) {
                item.start = None;
            }
            counter.count(list, *item);
            label.inlines = counter.show(list, *item, &paragraph.mark, None);
            self.budget.memory(label.inlines.iter().map(|inline| 2 * size_of_val(inline) + 64).sum())?;
        }
        Ok(())
    }
}

/// A kind by its name.
fn kind_of(name: &str) -> Option<Kind> {
    if name == "None" {
        return Some(Kind::None);
    }
    KINDS.iter().find(|(known, _)| *known == name).map(|(_, kind)| *kind)
}
