//! From a text with its runs to paragraphs.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, What};
use docmeleon_text::{
    Break, CharProps, Document, Field, FieldKind, Inline, InlineKind, ParaProps, Paragraph, Picture,
    PictureId, PictureKind, PlacedPicture, Style, StyleId, StyleKind, TabKind, TabLeader, TabStop,
};

use crate::bitmap::bitmap;
use crate::blocks::{Chunks, elements};
use crate::dates;
use crate::file::{File, word};
use crate::flow::{Flow, run_at};
use crate::fonts;
use crate::letters::{Letter, letter, words};
use crate::looks::{CHARS, Chars, PARAS, Paras, tell};
use crate::pages::Map;

/// The length of an element of the list of styles before its name.
const STYLE: usize = 21;
/// The last of the three bytes that say how often an element is used, if its place is free.
const FREE: u8 = 0xff;
/// What says "none" in place of a number.
const NONE: u16 = 0xffff;
/// Tab stops that stand after those of a paragraph are only made up to here.
const FURTHEST: Length = Length::points(720);
const MOST_TABS: usize = 40;

/// How a paragraph ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Paragraph,
    /// The page or the column ends too.
    Break,
    Section,
    /// The text ends.
    Text,
}

/// What a style says in full, and where it is in the document.
struct Full {
    id: StyleId,
    is_chars: bool,
    chars: CharProps,
    paras: ParaProps,
}

/// What fields can show.
pub(crate) struct Facts {
    pub(crate) made: [u16; 2],
    pub(crate) changed: [u16; 2],
    pub(crate) sections: usize,
}

/// What all texts of a document share.
pub(crate) struct Maker<'a> {
    file: &'a File<'a>,
    pub(crate) budget: Budget,
    pub(crate) losses: Losses,
    chars: Vec<Chars>,
    paras: Vec<Paras>,
    graphics: Vec<&'a [u8]>,
    links: Vec<&'a [u8]>,
    /// The pictures of the document so far, and which one each block with a picture is, if it can be read.
    pub(crate) pictures: Vec<Picture>,
    shown: HashMap<u16, Option<PictureId>>,
    /// By their place in the file. Some places are free.
    styles: Vec<Option<Full>>,
    facts: Facts,
    /// How far tab stops are apart in most of the document.
    every: Length,
    /// The paragraph that comes next starts a column or a page.
    pub(crate) starts: Option<Break>,
    /// How much less room the text has at the left and at the right than the margins of the page give. Headers have mostly more.
    pub(crate) less: [Length; 2],
}

/// The elements of a document, as they are in version 2 of the system.
#[derive(Default)]
pub(crate) struct Elements<'a> {
    pub(crate) chars: Vec<&'a [u8]>,
    pub(crate) paras: Vec<&'a [u8]>,
    pub(crate) graphics: Vec<&'a [u8]>,
    pub(crate) links: Vec<&'a [u8]>,
    pub(crate) styles: Vec<&'a [u8]>,
}

impl<'a> Elements<'a> {
    pub(crate) fn of(
        file: &File<'a>,
        map: &Map,
        budget: &mut Budget,
        losses: &mut Losses,
    ) -> Result<Elements<'a>, Error> {
        // The elements in a block. Places that are free are none.
        let mut all = |block: u16, least: usize| {
            if block == 0 {
                return Ok(Vec::new());
            }
            let array = Chunks::of(file, block).map(|chunks| chunks.get(chunks.first())).unwrap_or_default();
            if array.is_empty() {
                losses.add(What::Damage, How::Dropped, Place::Document);
            }
            let is_free = |own: &[u8]| own.len() < least || own[2] == FREE;
            let all = elements(array, budget)?.into_iter();
            Ok(all.map(|own| if is_free(own) { &[][..] } else { own }).collect())
        };
        Ok(Elements {
            chars: all(map.chars, CHARS)?,
            paras: all(map.paras, PARAS)?,
            graphics: all(map.graphics, 28)?,
            links: all(map.links, 9)?,
            styles: all(map.styles, STYLE)?,
        })
    }
}

impl<'a> Maker<'a> {
    /// Reads what the texts share, and puts the styles and the fonts in the document.
    pub(crate) fn new(
        file: &'a File<'a>,
        elements: Elements<'a>,
        facts: Facts,
        mut budget: Budget,
        losses: Losses,
        document: &mut Document,
    ) -> Result<Maker<'a>, Error> {
        let Elements { chars, paras, graphics, links, styles } = elements;
        budget.memory(chars.len() * size_of::<Chars>())?;
        budget.memory(paras.iter().map(|own| size_of::<Paras>() + 8 * own.len()).sum())?;
        let mut maker = Maker {
            file,
            pictures: Vec::new(),
            shown: HashMap::new(),
            chars: chars.into_iter().map(Chars::of).collect(),
            paras: paras.into_iter().map(Paras::of).collect(),
            graphics,
            links,
            styles: Vec::new(),
            facts,
            every: Length::ZERO,
            starts: None,
            less: [Length::ZERO; 2],
            budget,
            losses,
        };
        maker.fonts(document);
        maker.styles(&styles, document)?;
        Ok(maker)
    }

    fn fonts(&self, document: &mut Document) {
        let mut numbers: Vec<u16> = self.chars.iter().map(|chars| chars.font).collect();
        numbers.sort_unstable_by_key(|number| (number & 0xfff, *number));
        numbers.dedup();
        document.fonts = numbers.into_iter().filter_map(fonts::about).collect();
        document.fonts.dedup();
    }

    fn styles(&mut self, all: &[&[u8]], document: &mut Document) -> Result<(), Error> {
        self.budget.memory(all.len() * (size_of::<Style>() + size_of::<Option<Full>>()))?;
        let mut next_id = 0;
        for (place, own) in all.iter().enumerate() {
            let chars = self.chars.get(usize::from(word(own, 17)));
            let paras = self.paras.get(usize::from(word(own, 19)));
            let (Some(chars), Some(paras), false) = (chars, paras, own.is_empty()) else {
                self.styles.push(None);
                continue;
            };
            // One that is for some letters only, if no paragraph has it.
            let is_chars = word(own, 13) & 0x8000 != 0
                && !self.paras.iter().any(|paras| usize::from(paras.style) == place);
            let id = StyleId(next_id);
            next_id += 1;
            let (chars, paras) = (chars.props.clone(), paras.props.clone());
            self.styles.push(Some(Full { id, is_chars, chars, paras }));
        }
        // What most of the document looks like is that of the first style.
        if let Some(first) = self.styles.iter().flatten().next() {
            document.default_chars = first.chars.clone();
            document.default_paras = first.paras.clone();
        } else if let (Some(chars), Some(paras)) = (self.chars.first(), self.paras.first()) {
            document.default_chars = chars.props.clone();
            document.default_paras = paras.props.clone();
        }
        self.every =
            self.paras.iter().map(|paras| paras.every).find(|&every| every > Length::ZERO).unwrap_or(
                // Half an inch.
                Length::points(36),
            );
        document.default_tab = Some(self.every);
        for (own, full) in all.iter().zip(&self.styles) {
            let Some(full) = full else { continue };
            let base = self.styles.get(usize::from(word(own, 3))).and_then(Option::as_ref);
            let base = base.filter(|base| base.is_chars == full.is_chars && base.id != full.id);
            let (chars, paras) = match base {
                Some(base) => (&base.chars, &base.paras),
                None => (&document.default_chars, &document.default_paras),
            };
            // A style for letters does not know what paragraph they are in: it says all.
            let own_chars =
                if full.is_chars && base.is_none() { full.chars.clone() } else { full.chars.without(chars) };
            document.styles.push(Style {
                name: words(&own[STYLE..]),
                kind: if full.is_chars { StyleKind::Character } else { StyleKind::Paragraph },
                based_on: base.map(|base| base.id),
                chars: own_chars,
                paras: if full.is_chars { ParaProps::default() } else { full.paras.without(paras) },
                ..Style::default()
            });
        }
        Ok(())
    }

    /// Tells what of a text is not in the document, but for what is told where it stands.
    pub(crate) fn tell_links(&mut self, flow: &Flow) {
        for run in &flow.links {
            let own = self.links.get(usize::from(run.element)).copied().unwrap_or_default();
            if own.len() < 9 || run.start >= flow.text.len() {
                continue;
            }
            if word(own, 3) != NONE {
                self.losses.add(What::Field, How::Dropped, Place::Document);
            }
            if word(own, 7) != NONE {
                self.losses.add(What::Bookmark, How::Dropped, Place::Document);
            }
        }
    }

    fn style(&self, place: u16) -> Option<&Full> {
        self.styles.get(usize::from(place))?.as_ref()
    }

    /// The paragraph that begins at a place in a text, where the next one begins, and what is between them.
    pub(crate) fn paragraph(
        &mut self,
        flow: &Flow,
        start: usize,
        document: &Document,
    ) -> Result<(Paragraph, usize, End), Error> {
        self.budget.memory(size_of::<Paragraph>())?;
        let rest = &flow.text[start..];
        let end_of = |byte: u8| match letter(byte) {
            Letter::End => Some(End::Paragraph),
            Letter::Break => Some(End::Break),
            Letter::Section => Some(End::Section),
            _ => None,
        };
        let len = rest.iter().position(|&byte| end_of(byte).is_some());
        let end = len.map_or(End::Text, |len| end_of(rest[len]).unwrap_or(End::Text));
        let stop = start + len.unwrap_or(rest.len());

        let mut own = run_at(&flow.paras, start).0.and_then(|own| self.paras.get(usize::from(own))).cloned();
        if let Some(own) = &mut own {
            self.budget
                .memory(own.props.tabs.as_ref().map_or(0, |tabs| tabs.len() * size_of::<TabStop>()))?;
            self.fit(own, &flow.text[start..stop]);
        }
        let style = own.as_ref().and_then(|own| self.style(own.style)).filter(|style| !style.is_chars);
        let (id, below, plain) = match style {
            Some(style) => (Some(style.id), style.chars.clone(), &style.paras),
            None => (None, document.default_chars.clone(), &document.default_paras),
        };
        let mut paragraph = Paragraph { style: id, ..Paragraph::default() };
        if let Some(own) = &own {
            paragraph.props = own.props.without(plain);
            if own.is_less {
                self.losses.add(What::ParagraphFormat, How::Dropped, Place::Document);
            }
        }

        let starts =
            self.starts.take().or(own.as_ref().filter(|own| own.starts_column).map(|_| Break::Column));
        match starts {
            Some(Break::Page) => paragraph.props.page_break_before = Some(true),
            Some(Break::Column) => paragraph.inlines.push(Inline::new(InlineKind::Break(Break::Column))),
            None => {}
        }

        let mut at = start;
        while at < stop {
            let (element, next) = run_at(&flow.chars, at);
            let next = next.min(stop);
            let chars = element.and_then(|own| self.chars.get(usize::from(own))).cloned();
            let has_signs = chars.as_ref().is_some_and(|chars| chars.has_signs);
            let like = self.letters(chars.as_ref(), &below);
            if let Some(chars) = &chars {
                tell(chars, &mut self.losses);
            }
            self.inlines(flow, at..next, has_signs, &like, &mut paragraph.inlines)?;
            at = next;
        }
        let mark = run_at(&flow.chars, stop).0.and_then(|own| self.chars.get(usize::from(own))).cloned();
        paragraph.mark = mark.map_or_else(CharProps::default, |mark| mark.props.without(&below));

        Ok((paragraph, len.map_or(stop, |_| stop + 1), end))
    }

    /// Makes a paragraph stand where it stood: in a room that is not that between the margins, and with tab stops that are not as
    /// far apart as most of the document has them.
    fn fit(&self, own: &mut Paras, text: &[u8]) {
        let [left, right] = self.less;
        let is_moved = self.less != [Length::ZERO; 2];
        let tabs = own.props.tabs.get_or_insert_default();
        if own.anchor.is_some_and(|anchor| !text.contains(&anchor)) {
            // Without the letter that would stand at them, texts end at stops for numbers.
            for tab in tabs.iter_mut().filter(|tab| tab.kind == TabKind::Decimal) {
                tab.kind = TabKind::Right;
            }
        }
        if text.contains(&b'\t') && own.every > Length::ZERO && (is_moved || own.every != self.every) {
            let last = tabs.last().map_or(Length::ZERO, |tab| tab.position).max(Length::ZERO);
            let first = last.smallest() / own.every.smallest() + 1;
            let further =
                (first..).map(|n| own.every.scaled(n, 1)).take_while(|&position| position <= FURTHEST);
            let stop = |position| TabStop { position, kind: TabKind::Left, leader: TabLeader::None };
            tabs.extend(further.take(MOST_TABS).map(stop));
        }
        if is_moved {
            for tab in tabs {
                tab.position = tab.position + left;
            }
            own.props.left = own.props.left.map(|own| own + left);
            own.props.right = own.props.right.map(|own| own + right);
        }
    }

    /// An empty piece of text that looks like this in a paragraph with a style of which the letters are `below`.
    fn letters(&self, chars: Option<&Chars>, below: &CharProps) -> Inline {
        let Some(chars) = chars else { return Inline::text("") };
        let style = self.style(chars.style).filter(|style| style.is_chars);
        let props = chars.props.without(style.map_or(below, |style| &style.chars));
        Inline { style: style.map(|style| style.id), props, ..Inline::text("") }
    }

    fn inlines(
        &mut self,
        flow: &Flow,
        range: std::ops::Range<usize>,
        has_signs: bool,
        like: &Inline,
        inlines: &mut Vec<Inline>,
    ) -> Result<(), Error> {
        let mut text = String::new();
        self.budget.work(range.len())?;
        self.budget.memory(range.len() * 2)?;
        for at in range {
            let byte = flow.text[at];
            let kind = match if has_signs { fonts::sign(byte) } else { letter(byte) } {
                Letter::Text(c) => {
                    text.push(c);
                    continue;
                }
                Letter::Tab => InlineKind::Tab,
                Letter::Graphic => match self.graphic(flow, at)? {
                    Some(kind) => kind,
                    None => continue,
                },
                Letter::Unknown => {
                    self.losses.add(What::Character, How::Replaced, Place::Document);
                    text.push(char::REPLACEMENT_CHARACTER);
                    continue;
                }
                Letter::End | Letter::Break | Letter::Section | Letter::Nothing => continue,
            };
            self.budget.memory(2 * size_of::<Inline>())?;
            if !text.is_empty() {
                inlines.push(Inline { kind: InlineKind::Text(std::mem::take(&mut text)), ..like.clone() });
            }
            inlines.push(Inline { kind, ..like.clone() });
        }
        if !text.is_empty() {
            self.budget.memory(size_of::<Inline>())?;
            inlines.push(Inline { kind: InlineKind::Text(text), ..like.clone() });
        }
        Ok(())
    }

    /// What stands at a place in the text in place of a letter, if a document has it.
    fn graphic(&mut self, flow: &Flow, at: usize) -> Result<Option<InlineKind>, Error> {
        let run = flow.graphics.partition_point(|run| run.start < at);
        let run = flow.graphics.get(run).filter(|run| run.start == at);
        let own =
            run.and_then(|run| self.graphics.get(usize::from(run.element))).copied().unwrap_or_default();
        // The kind 1 is of what changes; its maker is 0 for what the system itself knows.
        let what = match (own.get(11), word(own, 18)) {
            (Some(1), 0) => word(own, 20),
            (Some(1), _) => NONE,
            _ => {
                let picture = self.picture(own)?;
                if picture.is_none() {
                    self.losses.add(What::Picture, How::Dropped, Place::Document);
                }
                return Ok(picture.map(InlineKind::Picture));
            }
        };
        let way = word(own, 22);
        let field = |kind: FieldKind| InlineKind::Field(Field { kind, result: Vec::new() });
        let counted = |of: &str| {
            let look = match way {
                1 => " \\* ALPHABETIC",
                2 => " \\* alphabetic",
                3 => " \\* ROMAN",
                4 => " \\* roman",
                _ => return None,
            };
            Some(field(FieldKind::Word(format!("{of}{look}"))))
        };
        let date = |of: &str, when: Option<[u16; 2]>| {
            let (picture, is_time) = dates::picture(way)?;
            let of = if is_time && of == "DATE" { "TIME" } else { of };
            let result = when.and_then(|when| dates::write(when, way)).map(Inline::text);
            let kind = FieldKind::Word(format!("{of} \\@ \"{picture}\""));
            Some(InlineKind::Field(Field { kind, result: result.into_iter().collect() }))
        };
        let kind = match what {
            0 => counted("PAGE").or(Some(field(FieldKind::PageNumber))),
            // The number of the page in its section.
            1 => {
                self.losses.add(What::Field, How::Approximated, Place::Document);
                return Ok(Some(field(FieldKind::PageNumber)));
            }
            2 => counted("NUMPAGES").or(Some(field(FieldKind::PageCount))),
            3 => counted("SECTIONPAGES").or(Some(field(FieldKind::Word("SECTIONPAGES".into())))),
            4 => counted("SECTION").or(Some(field(FieldKind::SectionNumber))),
            5 => Some(InlineKind::Text(self.facts.sections.to_string())),
            6 => date("CREATEDATE", Some(self.facts.made)),
            7 => date("SAVEDATE", Some(self.facts.changed)),
            8 => date("DATE", None),
            9 => dates::write([word(own, 24), word(own, 26)], way).map(InlineKind::Text),
            _ => None,
        };
        if kind.is_none() {
            self.losses.add(What::Field, How::Dropped, Place::Document);
        }
        Ok(kind)
    }

    /// The picture that an element for graphics has, if it is a bitmap.
    fn picture(&mut self, own: &[u8]) -> Result<Option<PlacedPicture>, Error> {
        // Small drawings are kept in another way, with a number here.
        let block = word(own, 5);
        if own.is_empty() || word(own, 3) != 0 {
            return Ok(None);
        }
        let known = match self.shown.get(&block) {
            Some(&known) => known,
            None => {
                let data = bitmap(self.file, block, &mut self.budget)?;
                let id = data.map(|data| {
                    self.pictures.push(Picture { kind: PictureKind::Dib, data: data.into() });
                    PictureId(self.pictures.len() as u32 - 1)
                });
                self.budget.memory(size_of::<(u16, Option<PictureId>, Picture)>())?;
                self.shown.insert(block, id);
                id
            }
        };
        let side = |at: usize| Some(Length::points(word(own, at).into())).filter(|&side| side > Length::ZERO);
        Ok(known.map(|id| PlacedPicture { width: side(7), height: side(9), ..PlacedPicture::new(id) }))
    }
}
