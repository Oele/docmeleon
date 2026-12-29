//! Lists: their levels, and how OpenDocument counts their items.
//!
//! In a file every list begins again, unless it says that it goes on from another one; many lists have one style. A document has one list
//! for a style, and its items say their numbers where they are not the next ones.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::xml::{Element, Node};
use docmeleon_text::{
    Alignment, CharProps, Counter, Inline, InlineKind, Item, Label, LabelEnd, LabelPart, Level, List, ListId,
    NumberKind, ParaProps, TabStop,
};

use super::Reader;
use super::chars::Look;
use super::paras::Stand;
use super::sheet::Resolved;
use crate::names::Of;
use crate::units;

/// The lists of a stretch of text that is counted by itself, as far as it has come.
#[derive(Default)]
pub(super) struct Lists {
    chains: Vec<[Option<u32>; List::MOST_LEVELS]>,
    /// The last number of each chain, whatever its level.
    last: HashMap<usize, u32>,
    /// The chains by the names of lists in the file, and by those of their styles: the last one that was.
    by_id: HashMap<String, usize>,
    by_style: HashMap<String, usize>,
    /// How the document counts them.
    counter: Counter,
    /// That of headings.
    headings: Option<usize>,
}

/// Where in a list a paragraph is.
#[derive(Clone)]
pub(super) struct At {
    /// The name of its style; empty for none.
    pub(super) style: Rc<str>,
    chain: usize,
    /// Counted from 0.
    level: usize,
}

/// An item that has started, and whose first paragraph gets its label.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Fresh {
    start: Option<u32>,
}

impl Lists {
    /// A list starts, in another one or not.
    pub(super) fn start(&mut self, list: &Element<Of>, around: Option<&At>) -> At {
        let style = list.get("style-name").filter(|name| !name.is_empty());
        let id = list.get_in(Of::Xml, "id").or_else(|| list.get("id"));
        if let Some(around) = around
            && style.is_none_or(|style| *style == *around.style)
        {
            if let Some(id) = id {
                self.by_id.insert(id.to_owned(), around.chain);
            }
            return At { level: around.level + 1, ..around.clone() };
        }
        let style: Rc<str> = style.unwrap_or_default().into();
        let goes_on = list.get("continue-numbering").is_some_and(units::is_true);
        let known = list.get("continue-list").and_then(|id| self.by_id.get(id));
        let known = known.or_else(|| self.by_style.get(&*style).filter(|_| goes_on)).copied();
        let chain = known.unwrap_or_else(|| {
            self.chains.push(Default::default());
            self.chains.len() - 1
        });
        self.by_style.insert(style.to_string(), chain);
        if let Some(id) = id {
            self.by_id.insert(id.to_owned(), chain);
        }
        At { style, chain, level: around.map_or(0, |around| around.level + 1) }
    }

    /// A paragraph that is an item without a list around it. It says which list it is of, and all that say the same are counted together.
    pub(super) fn lone(&mut self, item: &Element<Of>) -> At {
        let list = item.get("list-id").filter(|id| !id.is_empty());
        let Some(chain) = list.and_then(|id| self.by_id.get(id)).copied() else {
            let at = self.start(item, None);
            if let Some(id) = list {
                self.by_id.insert(id.to_owned(), at.chain);
            }
            return at;
        };
        let style: Rc<str> = item.get("style-name").unwrap_or_default().into();
        self.by_style.insert(style.to_string(), chain);
        At { style, chain, level: 0 }
    }

    /// The place of a heading in the list of all headings.
    fn heading(&mut self, level: usize) -> At {
        let chain = *self.headings.get_or_insert_with(|| {
            self.chains.push(Default::default());
            self.chains.len() - 1
        });
        At { style: "".into(), chain, level }
    }
}

impl At {
    /// Goes to the level with this number, counted from 1.
    pub(super) fn set_level(&mut self, level: u32) {
        self.level = (level.clamp(1, List::MOST_LEVELS as u32) - 1) as usize;
    }
}

impl Fresh {
    /// An item starts.
    pub(super) fn start(item: &Element<Of>) -> Fresh {
        Fresh { start: item.get("start-value").and_then(units::whole) }
    }
}

/// The kinds of numbers by the names that OpenDocument has for them, and those that LibreOffice adds.
const KINDS: [(&str, NumberKind); 12] = [
    ("1", NumberKind::Decimal),
    ("a", NumberKind::LowerLetter),
    ("A", NumberKind::UpperLetter),
    ("i", NumberKind::LowerRoman),
    ("I", NumberKind::UpperRoman),
    ("", NumberKind::None),
    ("01, 02, 03, ...", NumberKind::TwoDigits),
    ("1st", NumberKind::Ordinal),
    ("One", NumberKind::Words),
    ("First", NumberKind::OrdinalWords),
    ("①, ②, ③, ...", NumberKind::Circled),
    ("*, †, ‡, §, **, ††, ...", NumberKind::Signs),
];

/// The name that a file has for a kind of numbers.
pub(crate) fn number_name(kind: NumberKind) -> Option<&'static str> {
    KINDS.iter().find(|(_, known)| *known == kind).map(|(name, _)| *name)
}

/// What numbers look like by its name in a file.
pub(super) fn number_kind(name: &str) -> Option<NumberKind> {
    KINDS.iter().find(|(known, _)| *known == name).map(|(_, kind)| *kind)
}

impl<'a> Reader<'a> {
    /// The document's list for a style of lists, made when it is asked for first.
    pub(super) fn list(&mut self, name: &str) -> Result<Option<ListId>, Error> {
        let sheet = &self.sheet;
        let Some(node) = sheet.automatic.lists.get(name).or_else(|| sheet.common.lists.get(name)).cloned()
        else {
            return Ok(None);
        };
        self.list_of(&node).map(Some)
    }

    /// That of lists that have no style, or one that is not there. The standard leaves it to the program what they look like; here
    /// it is as in LibreOffice.
    pub(super) fn usual_list(&mut self) -> Result<ListId, Error> {
        if let Some(id) = self.usual_list {
            return Ok(id);
        }
        let step = Length::points(18);
        let level = |at: usize| {
            let left = Some(step.scaled(at as i64 + 1, 1));
            let paras = ParaProps { left, first_line: Some(-step), ..ParaProps::default() };
            Level { label: vec![LabelPart::Text("•".to_owned())], paras, ..Level::default() }
        };
        self.budget.memory(size_of::<List>() + List::MOST_LEVELS * size_of::<Level>())?;
        let id = ListId(self.document.lists.len() as u32);
        let levels = (1..=List::MOST_LEVELS).map(level).collect();
        self.document.lists.push(List { levels, ..List::default() });
        self.usual_list = Some(id);
        Ok(id)
    }

    /// That of the numbers of headings, if those of this level show one. They have mostly none.
    pub(super) fn outline_list(&mut self, level: usize) -> Result<Option<ListId>, Error> {
        let Some(node) = self.sheet.outline.clone() else { return Ok(None) };
        self.budget.work(node.children.len())?;
        let is_it = |said: &&Node<Of>| said.get("level").and_then(units::whole) == Some(level as u32);
        let shows = node.children.iter().rfind(is_it).is_some_and(|said| {
            let kind = said.get_in(Of::Style, "num-format").and_then(number_kind).unwrap_or_default();
            !number_label(said, level, &node, kind).is_empty()
        });
        if shows { self.list_of(&node).map(Some) } else { Ok(None) }
    }

    fn list_of(&mut self, node: &Rc<Node<'a, Of>>) -> Result<ListId, Error> {
        // The same node is the same list. It stays where it is as long as it is kept.
        let key = Rc::as_ptr(node) as usize;
        if let Some((id, _)) = self.lists.get(&key) {
            return Ok(*id);
        }
        let mut list = List::default();
        for said in &node.children {
            let level = said.get("level").and_then(units::whole).unwrap_or(0) as usize;
            if !(1..=List::MOST_LEVELS).contains(&level) || !said.name.contains("level-style") {
                continue;
            }
            if list.levels.len() < level {
                list.levels.resize(level, Level { after: LabelEnd::Nothing, ..Level::default() });
            }
            list.levels[level - 1] = self.level(said, level, node)?;
        }
        self.budget.memory(size_of::<List>() + list.levels.len() * size_of::<Level>())?;
        let id = ListId(self.document.lists.len() as u32);
        self.document.lists.push(list);
        self.lists.insert(key, (id, node.clone()));
        if node.get("consecutive-numbering").is_some_and(units::is_true) {
            self.in_one_row.insert(id, false);
        }
        Ok(id)
    }

    fn level(&mut self, said: &Node<'a, Of>, at: usize, list: &Node<'a, Of>) -> Result<Level, Error> {
        let mut level = Level {
            start: said.get("start-value").and_then(units::whole).unwrap_or(1),
            kind: NumberKind::None,
            ..Level::default()
        };
        let as_text = |text: &str| LabelPart::Text(text.chars().filter(|c| !c.is_control()).collect());
        match said.name {
            "list-level-style-bullet" => {
                level.kind = NumberKind::Decimal;
                // There may be a prefix and a suffix, as for numbers. LibreOffice writes them and does not show them.
                level.label = vec![as_text(said.get("bullet-char").unwrap_or("•"))];
            }
            "list-level-style-image" => {
                level.kind = NumberKind::Decimal;
                level.label = vec![LabelPart::Text("•".to_owned())];
                self.lose(What::List, How::Replaced);
            }
            _ => {
                let name = said.get_in(Of::Style, "num-format").unwrap_or_default();
                level.kind = number_kind(name).unwrap_or_else(|| {
                    self.lose(What::List, How::Approximated);
                    NumberKind::Decimal
                });
                level.label = number_label(said, at, list, level.kind);
            }
        }
        if let Some(props) = said.child_in(Of::Style, "list-level-properties")
            && let Some(width) = place(props, &mut level)
        {
            // The number of the list is that of the one that comes next.
            self.label_widths.insert((ListId(self.document.lists.len() as u32), at), width);
        }
        let hides_end = !self.shows_end_without_label;
        if level.label.is_empty() && hides_end {
            level.after = LabelEnd::Nothing;
        }
        let mut look = Look::over(&self.default_look);
        if let Some(name) = said.get_in(Of::Text, "style-name") {
            self.over(&mut look, name)?;
        }
        if let Some(props) = said.child_in(Of::Style, "text-properties") {
            look.apply(props, &self.sheet.fonts);
        }
        level.chars = look.chars;
        if !level.label.iter().any(|part| matches!(part, LabelPart::Number(_))) {
            // No number shows, so none is of a kind.
            level.kind = NumberKind::Decimal;
        }
        Ok(level)
    }

    /// The label of a heading that stands in no list, but that all headings of its level have.
    pub(super) fn heading_label(
        &mut self,
        lists: &mut Lists,
        said: &Element<Of>,
        level: usize,
        resolved: &Resolved,
    ) -> Result<Option<(Label, At)>, Error> {
        if said.get("is-list-header").is_some_and(units::is_true) || resolved.list.as_deref() == Some("") {
            return Ok(None);
        }
        let Some(id) = self.outline_list(level + 1)? else { return Ok(None) };
        let begins_again = said.get("restart-numbering").is_some_and(units::is_true);
        let start = said.get("start-value").and_then(units::whole).filter(|_| begins_again);
        let at = lists.heading(level);
        Ok(self.label(lists, &at, id, Fresh { start }).map(|label| (label, at)))
    }

    /// Counts an item. Its label, of which [`Reader::show`] says the text; nothing if its list has no such level.
    pub(super) fn label(&mut self, lists: &mut Lists, at: &At, id: ListId, fresh: Fresh) -> Option<Label> {
        let list = &self.document.lists[id.0 as usize];
        let level = list.levels.get(at.level)?;
        let counts = &mut lists.chains[at.chain];
        let is_one_row = self.in_one_row.contains_key(&id);
        let before = if is_one_row {
            lists.last.get(&at.chain).copied()
        } else {
            counts.get(at.level).copied().flatten()
        };
        let number = match (fresh.start, before) {
            (Some(start), _) => start,
            (None, Some(last)) => last.saturating_add(1),
            (None, None) => level.start,
        };
        if at.level >= counts.len() {
            return None;
        }
        lists.last.insert(at.chain, number);
        for (count, around) in counts[..at.level].iter_mut().zip(&list.levels) {
            count.get_or_insert(around.start);
        }
        counts[at.level] = Some(number);
        counts[at.level + 1..].fill(None);
        let is_next = lists.counter.next(list, id, at.level as u8) == number;
        // A sign is the same whatever its number is, if no label shows that.
        let shows = |level: &Level| level.label.contains(&LabelPart::Number(at.level as u8));
        let has_number = list.levels.iter().any(shows);
        let start = (!is_next && has_number).then_some(number);
        let is_forced = is_one_row && start.is_some() && fresh.start.is_none();
        let item = Item { list: id, level: at.level as u8, start };
        lists.counter.count(list, item)?;
        // The numbers are right, but no longer because the list says so.
        if is_forced && self.in_one_row.insert(id, true) == Some(false) {
            self.lose(What::List, How::Approximated);
        }
        Some(Label { inlines: Vec::new(), item: Some(item) })
    }

    /// What stands before the item that was counted last, whose paragraph ends with this mark.
    pub(super) fn show(
        &mut self,
        lists: &Lists,
        label: &mut Label,
        mark: &CharProps,
        language: Option<&str>,
    ) -> Result<(), Error> {
        let Some(item) = label.item else { return Ok(()) };
        let list = &self.document.lists[item.list.0 as usize];
        label.inlines = lists.counter.show(list, item, mark, language);
        let letters =
            |inline: &Inline| if let InlineKind::Text(text) = &inline.kind { text.len() } else { 0 };
        self.budget.memory(label.inlines.iter().map(|inline| size_of::<Inline>() + letters(inline)).sum())
    }

    /// Puts a paragraph where its list says, as far as that does it.
    pub(super) fn place_in_list(
        &self,
        at: &At,
        id: ListId,
        has_label: bool,
        resolved: &Resolved,
        stand: &mut Stand,
    ) {
        let Some(paras) = self.level_paras(at, id) else { return };
        if let Some(width) = self.label_widths.get(&(id, at.level + 1)) {
            let text = paras.left.unwrap_or_default();
            if self.has_no_first_lines {
                stand.paras.first_line = None;
            }
            return stand.indent_more(text, has_label.then_some(*width), &resolved.look, self.has_loose_tabs);
        }
        let left = paras.left.filter(|_| !resolved.has_indents[0]);
        let first = match has_label {
            // Only a line with a label hangs out.
            false => paras.first_line.or(stand.paras.first_line).map(|_| Length::ZERO),
            true if !resolved.has_indents[1] => paras.first_line,
            true => self.has_no_first_lines.then_some(Length::ZERO),
        };
        stand.indent(left, first, &resolved.look, self.has_loose_tabs);
        if let Some(tabs) = paras.tabs.as_ref().filter(|_| has_label && !resolved.has_indents[0]) {
            let mut all = stand.paras.tabs.take().unwrap_or_default();
            all.extend(tabs.iter().cloned());
            all.sort_by_key(|tab| tab.position);
            all.dedup_by_key(|tab| tab.position);
            stand.paras.tabs = Some(all);
        }
    }

    /// Where the paragraphs of a level stand that do not say it themselves.
    pub(super) fn level_paras(&self, at: &At, id: ListId) -> Option<&ParaProps> {
        self.document.lists.get(id.0 as usize)?.levels.get(at.level).map(|level| &level.paras)
    }
}

/// The parts of a label with a number.
fn number_label(said: &Node<Of>, at: usize, list: &Node<Of>, kind: NumberKind) -> Vec<LabelPart> {
    let as_text = |text: &str| LabelPart::Text(text.chars().filter(|c| !c.is_control()).collect());
    if let Some(format) = said.get_in(Of::LibreOffice, "num-list-format")
        && let Some(mut parts) = label_by_format(format, at)
    {
        parts.retain(|part| kind != NumberKind::None || *part != LabelPart::Number(at as u8 - 1));
        return parts;
    }
    let mut parts = Vec::new();
    parts.extend(said.get_in(Of::Style, "num-prefix").filter(|text| !text.is_empty()).map(as_text));
    if kind != NumberKind::None {
        let shown = said.get("display-levels").and_then(units::whole).unwrap_or(1).max(1) as usize;
        let has_number = |level: usize| {
            let of = list
                .children
                .iter()
                .rfind(|other| other.get("level").and_then(units::whole) == Some(level as u32));
            level == at
                || of.and_then(|of| of.get_in(Of::Style, "num-format")).is_some_and(|name| !name.is_empty())
        };
        let mut is_first = true;
        for level in (at.saturating_sub(shown - 1).max(1)..=at).filter(|level| has_number(*level)) {
            if !std::mem::replace(&mut is_first, false) {
                parts.push(LabelPart::Text(".".to_owned()));
            }
            parts.push(LabelPart::Number(level as u8 - 1));
        }
    }
    parts.extend(said.get_in(Of::Style, "num-suffix").filter(|text| !text.is_empty()).map(as_text));
    parts
}

/// The parts of a label as LibreOffice says them: "(%1%.%2%)". It can have any text between the numbers.
fn label_by_format(format: &str, at: usize) -> Option<Vec<LabelPart>> {
    let mut parts = Vec::new();
    for (i, piece) in format.split('%').enumerate() {
        if i % 2 == 1 {
            let level = piece.parse::<usize>().ok().filter(|level| (1..=at).contains(level))?;
            parts.push(LabelPart::Number(level as u8 - 1));
        } else if !piece.is_empty() {
            parts.push(LabelPart::Text(piece.chars().filter(|c| !c.is_control()).collect()));
        }
    }
    // With an odd number of signs it means something else.
    (format.split('%').count() % 2 == 1).then_some(parts)
}

/// Where a level's label and text stand. The width of the label for one that says it as before 2009.
fn place(props: &Node<Of>, level: &mut Level) -> Option<Length> {
    let paras = &mut level.paras;
    level.alignment = match props.get_in(Of::Fo, "text-align") {
        Some("center") => Alignment::Center,
        Some("right" | "end") => Alignment::Right,
        _ => Alignment::Left,
    };
    if let Some(aligned) = props.child_in(Of::Style, "list-level-label-alignment") {
        level.after = match aligned.get_in(Of::Text, "label-followed-by") {
            Some("space") => LabelEnd::Space,
            Some("nothing") => LabelEnd::Nothing,
            _ => LabelEnd::Tab,
        };
        paras.left = aligned.get_in(Of::Fo, "margin-left").and_then(units::length);
        paras.first_line = aligned.get_in(Of::Fo, "text-indent").and_then(units::length);
        let tab = aligned.get_in(Of::Text, "list-tab-stop-position").and_then(units::length);
        if let Some(position) = tab.filter(|tab| Some(*tab) != paras.left) {
            paras.tabs = Some(vec![TabStop { position, ..TabStop::default() }]);
        }
        return None;
    }
    let length = |name: &str| props.get_in(Of::Text, name).and_then(units::length).unwrap_or_default();
    let width = length("min-label-width");
    paras.left = Some(length("space-before") + width);
    paras.first_line = Some(-width);
    level.after = match (width > Length::ZERO, length("min-label-distance") > Length::ZERO) {
        (true, _) => LabelEnd::Tab,
        (false, true) => LabelEnd::Space,
        (false, false) => LabelEnd::Nothing,
    };
    Some(width)
}
