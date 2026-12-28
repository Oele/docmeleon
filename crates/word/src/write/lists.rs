//! Lists: an item is one in the file only where Word then shows before it what stands there in the document. Else that is text.

use std::collections::HashMap;

use docmeleon_text::{
    Counter, Document, Inline, InlineKind, Item, LabelPart, Level, ListId, NumberKind, ParaProps, Paragraph,
    StyleId,
};

use super::paras::to_say;
use crate::LEVELS;

/// The lists of a document in the file.
#[derive(Debug, Default)]
pub struct Numbers {
    /// What each level says of its paragraphs, in Word's sense, for each list that is in the file.
    pub levels: Vec<Vec<ParaProps>>,
    /// The same lists again, where a number is not the next one: the list, the level and the number.
    pub again: Vec<(ListId, usize, u32)>,
    /// The paragraph styles that levels belong to.
    styles: HashMap<(ListId, u8), StyleId>,
    /// What a file can have of them.
    most: Most,
}

/// What a file can have of lists.
#[derive(Clone, Copy, Debug, Default)]
pub struct Most {
    /// So many lists of a document.
    pub lists: usize,
    /// The highest number that one can have which is there again.
    pub highest: usize,
    /// The letters in a label, in which a number counts as one.
    pub label: usize,
}

impl Numbers {
    /// Takes the lists of a document.
    pub fn new(document: &Document, most: Most) -> Numbers {
        let nothing = ParaProps::default();
        let of = |level: &Level| to_say(&level.paras, &nothing, &nothing, &nothing).0;
        let lists = document.lists.iter().take(most.lists);
        let levels = lists.map(|list| list.levels.iter().take(LEVELS).map(of).collect());
        Numbers { levels: levels.collect(), most, ..Numbers::default() }
    }

    /// The number that a list has in the file.
    pub fn first(&self, list: ListId) -> usize {
        list.0 as usize + 1
    }

    /// What the level of an item says of its paragraph.
    pub fn level(&self, item: Item) -> Option<&ParaProps> {
        self.levels.get(item.list.0 as usize)?.get(usize::from(item.level))
    }

    /// Whether the label of a level is short enough for the file. Items of others are text there.
    pub fn fits(&self, level: &Level) -> bool {
        let length = |part: &LabelPart| match part {
            LabelPart::Text(text) => text.encode_utf16().count(),
            LabelPart::Number(_) => 1,
        };
        level.label.iter().map(length).sum::<usize>() <= self.most.label
    }

    /// Makes a level belong to a style whose paragraphs are items of it. Whether it does; none if there is no such level.
    pub fn link(&mut self, document: &Document, item: Item, style: StyleId) -> Option<bool> {
        self.level(item)?;
        let list = document.lists.get(item.list.0 as usize)?;
        list.levels.get(usize::from(item.level)).filter(|level| self.fits(level))?;
        Some(*self.styles.entry((item.list, item.level)).or_insert(style) == style)
    }

    /// The paragraph style that a level of a list belongs to.
    pub fn style(&self, list: usize, level: usize) -> Option<StyleId> {
        self.styles.get(&(ListId(list as u32), level as u8)).copied()
    }

    /// Whether a paragraph is this item by its style alone: the level belongs to that. `of_style` is what the style says of this.
    pub fn is_by_style(&self, own: &Numbered, of_style: Option<(Item, bool)>) -> bool {
        of_style.is_some_and(|(of, is_linked)| {
            is_linked && (self.first(of.list), of.level) == (own.list, own.item.level)
        })
    }

    /// The list with this number for its next item of a level; none if there are too many.
    fn starting(&mut self, item: Item, start: u32) -> Option<usize> {
        let number = self.levels.len() + self.again.len() + 1;
        if number > self.most.highest {
            return None;
        }
        self.again.push((item.list, usize::from(item.level), start));
        Some(number)
    }
}

/// Whether a level has a sign and no number.
pub fn is_bullet(level: &Level) -> bool {
    let is_number = |part: &LabelPart| matches!(part, LabelPart::Number(_));
    let has_sign = !level.label.is_empty() && !level.label.iter().any(is_number);
    has_sign && level.kind == NumberKind::Decimal
}

/// An item of a list in the file.
#[derive(Debug)]
pub struct Numbered {
    /// The number of the list.
    pub list: usize,
    /// The same in the document, with the level.
    pub item: Item,
    /// What Word shows before it.
    pub shows: Vec<Inline>,
}

/// How far the lists have come in a text.
#[derive(Debug, Default)]
pub struct Counts {
    /// In the document.
    all: HashMap<ListId, Counter>,
    /// In the file, where some of the items are text.
    there: HashMap<ListId, Counter>,
    /// The numbers in the file of the list that the last item of each level was in.
    lists: HashMap<ListId, [usize; LEVELS]>,
}

impl Counts {
    /// Counts a paragraph. The item that it is in the file, if it can be one. `language` is the one that Word writes numbers out in.
    pub fn count(
        &mut self,
        document: &Document,
        numbers: &mut Numbers,
        p: &Paragraph,
        language: Option<&str>,
    ) -> Option<Numbered> {
        let label = p.label.as_ref()?;
        let item = label.item?;
        let list = document.lists.get(item.list.0 as usize)?;
        let n = self.all.entry(item.list).or_default().count(list, item)?;
        let at = usize::from(item.level);
        let text = text_of(&label.inlines)?;
        numbers.level(item)?;
        list.levels.get(at).filter(|level| numbers.fits(level))?;
        let known = self.there.get(&item.list).cloned();
        let mut counter = known.unwrap_or_default();
        let start = Some(n).filter(|&n| n != counter.next(list, item.list, item.level));
        counter.count(list, Item { start, ..item })?;
        let shows = counter.show(list, item, &p.mark, language);
        if text_of(&shows).as_ref() != Some(&text) {
            return None;
        }
        let first = numbers.first(item.list);
        let own = match start {
            Some(start) => Some(numbers.starting(item, start)?),
            None => None,
        };
        self.there.insert(item.list, counter);
        let lists = self.lists.entry(item.list).or_insert([first; LEVELS]);
        let own = own.unwrap_or(lists[at]);
        // Those in it begin again, in the same list.
        lists[at..].fill(own);
        Some(Numbered { list: own, item, shows })
    }
}

/// What inlines show, if that is only text.
fn text_of(inlines: &[Inline]) -> Option<String> {
    let mut all = String::new();
    for inline in inlines {
        match &inline.kind {
            InlineKind::Text(text) => all.push_str(text),
            InlineKind::Tab => all.push('\t'),
            _ => return None,
        }
    }
    Some(all)
}
