//! Lists: an item is one in the file only where Word then shows before it what stands there in the document. Else that is text.

use std::collections::HashMap;

use docmeleon_core::{How, What};
use docmeleon_packing::xml::escape;
use docmeleon_text::{
    Counter, Document, Inline, InlineKind, Item, LabelEnd, LabelPart, Level, ListId, NumberKind, ParaProps,
    Paragraph,
};
use docmeleon_word::Lost;
use docmeleon_word::write::paras::to_say;

use super::properties::{Said, alignment, chars, number_kind, paras, put};
use super::{Fonts, HEAD, MAIN};

/// Word's lists have nine levels.
pub(super) const LEVELS: usize = 9;

/// The lists of a document in the file.
#[derive(Debug, Default)]
pub(super) struct Numbers {
    /// What each level says of its paragraphs, in Word's sense.
    levels: Vec<Vec<ParaProps>>,
    /// The paragraph styles that levels belong to.
    styles: HashMap<(ListId, u8), String>,
    /// The same lists again, where a number is not the next one: the list, the level and the number.
    again: Vec<(ListId, usize, u32)>,
}

impl Numbers {
    pub(super) fn new(document: &Document) -> Numbers {
        let nothing = ParaProps::default();
        let of = |level: &Level| to_say(&level.paras, &nothing, &nothing, &nothing).0;
        let levels = document.lists.iter().map(|list| list.levels.iter().take(LEVELS).map(of).collect());
        Numbers { levels: levels.collect(), ..Numbers::default() }
    }

    /// The number that a list has in the file.
    pub(super) fn first(&self, list: ListId) -> usize {
        list.0 as usize + 1
    }

    /// What the level of an item says of its paragraph.
    pub(super) fn level(&self, item: Item) -> Option<&ParaProps> {
        self.levels.get(item.list.0 as usize)?.get(usize::from(item.level))
    }

    /// Makes a level belong to a style whose paragraphs are items of it. Whether it does; none if there is no such level.
    pub(super) fn link(&mut self, item: Item, style: &str) -> Option<bool> {
        self.level(item)?;
        let of = self.styles.entry((item.list, item.level)).or_insert_with(|| style.to_owned());
        Some(of == style)
    }

    /// The list with this number for its next item of a level.
    fn starting(&mut self, item: Item, start: u32) -> usize {
        self.again.push((item.list, usize::from(item.level), start));
        self.levels.len() + self.again.len()
    }

    /// The part with the lists; none if there are none.
    pub(super) fn part(&self, document: &Document, fonts: &mut Fonts, lost: &mut Lost) -> Option<String> {
        if document.lists.is_empty() {
            return None;
        }
        let mut out = format!("{HEAD}<w:numbering {MAIN}>");
        for (i, list) in document.lists.iter().enumerate() {
            let kind = if list.levels.len() > 1 { "multilevel" } else { "singleLevel" };
            put!(out, "<w:abstractNum w:abstractNumId=\"{i}\"><w:multiLevelType w:val=\"{kind}\"/>");
            for (at, level) in list.levels.iter().take(LEVELS).enumerate() {
                let style = self.styles.get(&(ListId(i as u32), at as u8));
                put!(out, "<w:lvl w:ilvl=\"{at}\">");
                write_level(&mut out, level, at, style, &self.levels[i][at], fonts, lost);
                out.push_str("</w:lvl>");
            }
            out.push_str("</w:abstractNum>");
            if list.own.iter().any(|own| own.format != crate::NAME) {
                lost.push((What::Own, How::Dropped));
            }
        }
        for i in 0..document.lists.len() {
            put!(out, "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{i}\"/></w:num>", i + 1);
        }
        for (i, (list, at, start)) in self.again.iter().enumerate() {
            let id = document.lists.len() + 1 + i;
            put!(out, "<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{}\"/>", list.0);
            put!(
                out,
                "<w:lvlOverride w:ilvl=\"{at}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>"
            );
        }
        out.push_str("</w:numbering>");
        Some(out)
    }
}

fn write_level(
    out: &mut String,
    level: &Level,
    at: usize,
    style: Option<&String>,
    says: &ParaProps,
    fonts: &mut Fonts,
    lost: &mut Lost,
) {
    // One with a sign has no numbers.
    let is_number = |part: &LabelPart| matches!(part, LabelPart::Number(_));
    let has_sign = !level.label.is_empty() && !level.label.iter().any(is_number);
    let is_bullet = has_sign && level.kind == NumberKind::Decimal;
    put!(out, "<w:start w:val=\"{}\"/>", level.start.min(i32::MAX as u32));
    put!(out, "<w:numFmt w:val=\"{}\"/>", if is_bullet { "bullet" } else { number_kind(level.kind) });
    if let Some(style) = style {
        put!(out, "<w:pStyle w:val=\"{style}\"/>");
    }
    if level.has_plain_numbers {
        out.push_str("<w:isLgl/>");
    }
    match level.after {
        LabelEnd::Tab => {}
        LabelEnd::Space => out.push_str("<w:suff w:val=\"space\"/>"),
        LabelEnd::Nothing => out.push_str("<w:suff w:val=\"nothing\"/>"),
    }
    let mut text = String::new();
    for part in &level.label {
        match part {
            LabelPart::Text(part) if is_bullet => text.push_str(part),
            LabelPart::Text(part) => {
                for c in part.chars() {
                    // "%1" is a number.
                    if text.ends_with('%') && c.is_ascii_digit() {
                        lost.push((What::List, How::Approximated));
                        text.push('\u{2060}');
                    }
                    text.push(c);
                }
            }
            LabelPart::Number(k) if usize::from(*k) <= at => put!(text, "%{}", k + 1),
            LabelPart::Number(_) => {}
        }
    }
    out.push_str("<w:lvlText w:val=\"");
    escape(&text, out);
    put!(
        out,
        "\"/><w:lvlJc w:val=\"{}\"/>",
        match alignment(level.alignment) {
            "both" => "left",
            word => word,
        }
    );
    let mut own = String::new();
    paras(&mut own, Said::default(), says, lost);
    if !own.is_empty() {
        put!(out, "<w:pPr>{own}</w:pPr>");
    }
    let mut props = level.chars.clone();
    if is_bullet && let Some(font) = &props.font {
        props.font = Some(fonts.of_letters(&text, font, lost));
    }
    let mut own = String::new();
    chars(&mut own, None, &props, false, lost);
    if !own.is_empty() {
        put!(out, "<w:rPr>{own}</w:rPr>");
    }
}

/// An item of a list in the file.
#[derive(Debug)]
pub(super) struct Numbered {
    pub(super) list: usize,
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
    lists: HashMap<ListId, [usize; LEVELS]>,
}

impl Counts {
    /// Counts a paragraph. The item that it is in the file, if it can be one.
    pub(super) fn count(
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
        let known = self.there.get(&item.list).cloned();
        let mut counter = known.unwrap_or_default();
        let start = Some(n).filter(|&n| n != counter.next(list, item.list, item.level));
        counter.count(list, item_from(item, start))?;
        let shows = counter.show(list, item, &p.mark, language);
        if at >= LEVELS || text_of(&shows).as_ref() != Some(&text) {
            return None;
        }
        self.there.insert(item.list, counter);
        let first = numbers.first(item.list);
        let lists = self.lists.entry(item.list).or_insert([first; LEVELS]);
        let own = start.map_or(lists[at], |start| numbers.starting(item, start));
        // Those in it begin again, in the same list.
        lists[at..].fill(own);
        Some(Numbered { list: own, item, shows })
    }
}

fn item_from(item: Item, start: Option<u32>) -> Item {
    Item { start, ..item }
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
