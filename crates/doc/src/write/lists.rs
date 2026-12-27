//! Lists ([MS-DOC] 2.9.147, 2.9.131 and 2.9.150): an item is one in the file only where Word then shows before it what stands there in
//! the document. Else that is text.

use std::collections::HashMap;

use docmeleon_core::{How, What};
use docmeleon_text::{
    Alignment, Counter, Document, Inline, InlineKind, Item, LabelEnd, LabelPart, Level, ListId, NumberKind,
    ParaProps, Paragraph,
};

use super::Fonts;
use super::said::{Lost, Said, chars, paras, to_say};
use crate::names::number_of_kind;
use crate::read::BULLET;
use crate::records::{LEVELS, NO_STYLE};

/// A file can have as many lists as this, counted from 1.
const MOST: usize = 2000;
/// What a level says before its number has at most so many letters.
const LONGEST: usize = 200;

/// The lists of a document in the file.
#[derive(Debug, Default)]
pub(super) struct Numbers {
    /// What each level says of its paragraphs, in Word's sense.
    levels: Vec<Vec<ParaProps>>,
    /// The paragraph styles that levels belong to.
    styles: HashMap<(ListId, u8), u16>,
    /// The same lists again, where a number is not the next one: the list, the level and the number.
    again: Vec<(ListId, usize, u32)>,
}

impl Numbers {
    pub(super) fn new(document: &Document) -> Numbers {
        let nothing = ParaProps::default();
        let of = |level: &Level| to_say(&level.paras, &nothing, &nothing, &nothing).0;
        let lists = document.lists.iter().take(MOST);
        let levels = lists.map(|list| list.levels.iter().take(LEVELS).map(of).collect());
        Numbers { levels: levels.collect(), ..Numbers::default() }
    }

    /// The number that a list has in the file.
    pub(super) fn first(&self, list: ListId) -> u16 {
        list.0 as u16 + 1
    }

    /// What the level of an item says of its paragraph.
    pub(super) fn level(&self, item: Item) -> Option<&ParaProps> {
        self.levels.get(item.list.0 as usize)?.get(usize::from(item.level))
    }

    /// Makes a level belong to a style whose paragraphs are items of it. Whether it does; none if there is no such level.
    pub(super) fn link(&mut self, item: Item, style: u16) -> Option<bool> {
        self.level(item)?;
        Some(*self.styles.entry((item.list, item.level)).or_insert(style) == style)
    }

    /// The list with this number for its next item of a level; none if there are too many.
    fn starting(&mut self, item: Item, start: u32) -> Option<u16> {
        let number = self.levels.len() + self.again.len() + 1;
        // Numbers from 0xF801 on mean something else.
        if number > 0xf000 {
            return None;
        }
        self.again.push((item.list, usize::from(item.level), start));
        Some(number as u16)
    }

    /// The table of what lists look like, of which the last bytes do not count for its length, and that of the lists.
    pub(super) fn tables(
        &self,
        document: &Document,
        fonts: &mut Fonts,
        lost: &mut Lost,
    ) -> Option<(Vec<u8>, usize, Vec<u8>)> {
        if document.lists.is_empty() {
            return None;
        }
        if document.lists.len() > self.levels.len() {
            lost.push((What::List, How::Dropped));
        }
        let id = |list: usize| 0x1000_0000 + list as u32;
        let mut heads = (self.levels.len() as u16).to_le_bytes().to_vec();
        let mut bodies = Vec::new();
        for (i, list) in document.lists.iter().take(self.levels.len()).enumerate() {
            // One or all nine.
            let is_simple = list.levels.len() == 1;
            heads.extend(id(i).to_le_bytes());
            heads.extend(id(i).to_le_bytes());
            for at in 0..LEVELS as u8 {
                let style = self.styles.get(&(ListId(i as u32), at)).unwrap_or(&NO_STYLE);
                heads.extend(style.to_le_bytes());
            }
            heads.extend([u8::from(is_simple), 0]);
            for at in 0..if is_simple { 1 } else { LEVELS } {
                let usual = Level::default();
                let (level, says) = match (list.levels.get(at), self.levels[i].get(at)) {
                    (Some(level), Some(says)) => (level, says),
                    _ => (&usual, &ParaProps::default()),
                };
                write_level(&mut bodies, level, at, says, fonts, lost);
            }
            if list.own.iter().any(|own| own.format != crate::NAME) {
                lost.push((What::Own, How::Dropped));
            }
        }
        let len = heads.len();
        heads.extend(bodies);

        let mut lists = ((self.levels.len() + self.again.len()) as u32).to_le_bytes().to_vec();
        let mut starts = Vec::new();
        let first = (0..self.levels.len()).map(|list| (list, None));
        let again = self.again.iter().map(|(list, at, start)| (list.0 as usize, Some((*at, *start))));
        for (list, start) in first.chain(again) {
            lists.extend(id(list).to_le_bytes());
            lists.extend([0; 8]);
            lists.extend([u8::from(start.is_some()), 0, 0, 0]);
            starts.extend([0xff; 4]);
            if let Some((at, start)) = start {
                starts.extend(start.min(i32::MAX as u32).to_le_bytes());
                starts.extend((at as u32 | 1 << 4).to_le_bytes());
            }
        }
        lists.extend(starts);
        Some((heads, len, lists))
    }
}

fn write_level(
    out: &mut Vec<u8>,
    level: &Level,
    at: usize,
    says: &ParaProps,
    fonts: &mut Fonts,
    lost: &mut Lost,
) {
    // One with a sign has no numbers.
    let is_number = |part: &LabelPart| matches!(part, LabelPart::Number(_));
    let has_sign = !level.label.is_empty() && !level.label.iter().any(is_number);
    let is_bullet = has_sign && level.kind == NumberKind::Decimal;
    let kind = if is_bullet { Some(u16::from(BULLET)) } else { number_of_kind(level.kind) };
    let kind = kind.unwrap_or_else(|| {
        lost.push((What::List, How::Approximated));
        0
    });
    // The text, with the numbers of levels in the place of numbers.
    let mut text: Vec<u16> = Vec::new();
    let mut places = Vec::new();
    for part in &level.label {
        match part {
            LabelPart::Text(part) => {
                let part: String = part.chars().filter(|c| !c.is_control()).collect();
                let units: Vec<u16> = part.encode_utf16().collect();
                if text.len() + units.len() > LONGEST {
                    lost.push((What::List, How::Approximated));
                } else {
                    text.extend(units);
                }
            }
            LabelPart::Number(k) if usize::from(*k) <= at && places.len() < LEVELS => {
                text.push((*k).into());
                places.push(text.len() as u8);
            }
            LabelPart::Number(_) => {}
        }
    }
    let mut props = level.chars.clone();
    if is_bullet && let Some(font) = &props.font {
        let shown = String::from_utf16_lossy(&text);
        props.font = Some(fonts.of_letters(&shown, font, lost));
    }
    let own = chars(&props, fonts, lost);
    let mut para = Said::default();
    paras(&mut para, says, &[], says.right_to_left == Some(true), lost);
    if para.0.len() > 255 {
        // Tab stops and lines take the most room.
        lost.push((What::List, How::Approximated));
        let says = ParaProps { tabs: None, borders: None, ..says.clone() };
        para = Said::default();
        paras(&mut para, &says, &[], says.right_to_left == Some(true), lost);
    } else if says.tabs.as_ref().is_some_and(|tabs| tabs.len() == 1)
        && let Some(kind @ 0) = para.0.last_mut()
    {
        // A list has a kind of its own for the stop behind the number, and LibreOffice goes by it. Tabs are said last.
        *kind = 6;
    }

    let alignment = match level.alignment {
        Alignment::Center => 1,
        Alignment::Right => 2,
        _ => 0,
    };
    out.extend(level.start.min(0x7fff).to_le_bytes());
    if level.start > 0x7fff {
        lost.push((What::List, How::Approximated));
    }
    out.extend([kind as u8, alignment | u8::from(level.has_plain_numbers) << 2]);
    places.resize(LEVELS, 0);
    out.extend(places);
    out.push(match level.after {
        LabelEnd::Tab => 0,
        LabelEnd::Space => 1,
        LabelEnd::Nothing => 2,
    });
    out.extend([0; 8]);
    out.extend([own.0.len() as u8, para.0.len() as u8, 0, 0]);
    out.extend(para.0);
    out.extend(own.0);
    out.extend((text.len() as u16).to_le_bytes());
    out.extend(text.into_iter().flat_map(u16::to_le_bytes));
}

/// An item of a list in the file.
#[derive(Debug)]
pub(super) struct Numbered {
    pub(super) list: u16,
    pub(super) item: Item,
    /// What Word shows before it.
    pub(super) shows: Vec<Inline>,
}

/// How far the lists have come in a text.
#[derive(Debug, Default)]
pub(super) struct Counts {
    /// In the document.
    all: HashMap<ListId, Counter>,
    /// In the file, where some of the items are text.
    there: HashMap<ListId, Counter>,
    /// The numbers in the file of the list that the last item of each level was in.
    lists: HashMap<ListId, [u16; LEVELS]>,
}

impl Counts {
    /// Counts a paragraph. The item that it is in the file, if it can be one.
    pub(super) fn count(
        &mut self,
        document: &Document,
        numbers: &mut Numbers,
        p: &Paragraph,
    ) -> Option<Numbered> {
        let label = p.label.as_ref()?;
        let item = label.item?;
        let list = document.lists.get(item.list.0 as usize)?;
        let n = self.all.entry(item.list).or_default().count(list, item)?;
        let at = usize::from(item.level);
        let text = text_of(&label.inlines)?;
        numbers.level(item)?;
        let known = self.there.get(&item.list).cloned();
        let mut counter = known.unwrap_or_default();
        let start = Some(n).filter(|&n| n != counter.next(list, item.list, item.level));
        counter.count(list, Item { start, ..item })?;
        // Word has a file say nothing of the language that numbers are written out in, so that they are in English here.
        let shows = counter.show(list, item, &p.mark, None);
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
