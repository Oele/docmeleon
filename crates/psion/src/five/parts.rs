//! The parts of a file: a table at a place that its head says has them by their numbers.

use docmeleon_core::{Budget, Error, Length};
use docmeleon_packing::charset;
use docmeleon_text::CharProps;

use super::looks::{LETTERS, Said, Stands, chars};
use crate::bytes::Bytes;

/// The numbers of the parts.
pub(crate) const PASSWORD: u32 = 0x1000_00cd;
pub(crate) const STYLES: u32 = 0x1000_0104;
pub(crate) const PAGES: u32 = 0x1000_0105;
pub(crate) const TEXT: u32 = 0x1000_0106;
pub(crate) const LAYOUT: u32 = 0x1000_0143;

/// What a header or a footer begins with, and the numbers of what it consists of.
const BAND: u32 = 0x1000_005c;
const BAND_FIELDS: u32 = 0x1000_0063;
const BAND_TEXT: u32 = 0x1000_0064;
const BAND_LAYOUT: u32 = 0x1000_0066;

/// Where a file says where its table is.
const TABLE: usize = 16;

/// The parts of a file, or of a file in it.
#[derive(Clone, Debug)]
pub(crate) struct Parts<'a> {
    data: &'a [u8],
    table: Vec<(u32, usize)>,
}

impl<'a> Parts<'a> {
    pub(crate) fn read(data: &'a [u8]) -> Option<Parts<'a>> {
        Parts::with_table(data, Bytes::at(data, TABLE)?.size()?)
    }

    /// Those of a file in another one: it has no head, and starts with where its table is.
    pub(crate) fn inner(data: &'a [u8]) -> Option<Parts<'a>> {
        Parts::with_table(data, Bytes::at(data, 0)?.size()?)
    }

    /// Those that a table at a place has.
    pub(crate) fn with_table(data: &'a [u8], place: usize) -> Option<Parts<'a>> {
        let mut from = Bytes::at(data, place)?;
        let count = usize::from(from.byte()?) / 2;
        let table = (0..count).map_while(|_| Some((from.long()?, from.size()?))).collect();
        Some(Parts { data, table })
    }

    /// A part, from its start to the end of the file.
    pub(crate) fn get(&self, number: u32) -> Option<Bytes<'a>> {
        let (_, place) = self.table.iter().find(|(own, _)| *own == number)?;
        Bytes::at(self.data, *place)
    }

    /// The parts of an object, whose table is at a place in the same file.
    pub(crate) fn of_object(&self, place: usize) -> Option<Parts<'a>> {
        Parts::with_table(self.data, place)
    }

    /// What is at a place.
    pub(crate) fn at(&self, place: usize) -> Option<Bytes<'a>> {
        Bytes::at(self.data, place)
    }
}

/// What reads the parts, and keeps what it finds beside them.
pub(crate) struct Taker<'b> {
    pub(crate) budget: &'b mut Budget,
    /// The fonts that were named, each with the number of the one that is shown for it.
    pub(crate) fonts: Vec<(String, u8)>,
    /// A place where something was that is not known.
    pub(crate) unknown: Option<usize>,
}

impl Taker<'_> {
    fn stands(&mut self, from: &mut Bytes<'_>) -> Result<Option<Stands>, Error> {
        let place = from.place();
        let Some(Said { what, is_cut }) = Stands::read(from) else { return Ok(None) };
        self.pay(from.place() - place, what.len())?;
        if is_cut {
            self.unknown.get_or_insert(place);
        }
        Ok(Some(what))
    }

    fn chars(&mut self, from: &mut Bytes<'_>) -> Result<Option<CharProps>, Error> {
        let place = from.place();
        let fonts = &mut self.fonts;
        // There are few of them, and the last one mostly comes again.
        let tell = |name: &str, screen: u8| {
            if fonts.len() < MOST_FONTS && !fonts.iter().rev().any(|(own, _)| own == name) {
                fonts.push((name.to_owned(), screen));
            }
        };
        let Some(Said { what, is_cut }) = chars(from, tell) else { return Ok(None) };
        self.pay(from.place() - place, size_of::<CharProps>() + 64)?;
        if is_cut {
            self.unknown.get_or_insert(place);
        }
        Ok(Some(what))
    }

    fn pay(&mut self, steps: usize, memory: usize) -> Result<(), Error> {
        self.budget.work(steps + self.fonts.len())?;
        self.budget.memory(memory)
    }
}

/// More fonts are not told of.
const MOST_FONTS: usize = 500;

/// The style that all others are over, and those.
#[derive(Clone, Debug, Default)]
pub(crate) struct Styles {
    pub(crate) normal: (Stands, CharProps),
    pub(crate) others: Vec<Style>,
}

#[derive(Clone, Debug)]
pub(crate) struct Style {
    pub(crate) name: String,
    /// The level of a heading, from 1 on.
    pub(crate) level: u32,
    pub(crate) stands: Stands,
    pub(crate) chars: CharProps,
}

impl Styles {
    /// The place that a style has among all of them, by its number in a text: the first is 0, and the others go down from 255.
    pub(crate) fn number(&self, style: u8) -> usize {
        let number = if style == 0 { 0 } else { 256 - usize::from(style) };
        if number > self.others.len() { 0 } else { number }
    }

    /// Reads what there is of them; `false` if that is not all.
    pub(crate) fn read(mut from: Bytes<'_>, taker: &mut Taker<'_>) -> Result<(Styles, bool), Error> {
        let mut styles = Styles::default();
        let Some(stands) = taker.stands(&mut from)? else { return Ok((styles, false)) };
        styles.normal.0 = stands;
        let Some(chars) = taker.chars(&mut from)? else { return Ok((styles, false)) };
        styles.normal.1 = chars;
        // The keys that give the styles, that of the first one apart.
        let count = from.long().and_then(|_| from.byte());
        let count = count.and_then(|keys| from.take(4 * usize::from(keys))).and_then(|_| from.byte());
        let Some(count) = count else { return Ok((styles, false)) };
        for _ in 0..count {
            let Some(name) = from.name() else { return Ok((styles, false)) };
            let (Some(_), Some(level)) = (from.long(), from.long()) else { return Ok((styles, false)) };
            let Some(chars) = taker.chars(&mut from)? else { return Ok((styles, false)) };
            let Some(stands) = taker.stands(&mut from)? else { return Ok((styles, false)) };
            let name = charset::decode(LETTERS, name).into_owned();
            taker.budget.memory(name.len() + size_of::<Style>())?;
            styles.others.push(Style { name, level, stands, chars });
        }
        Ok((styles, true))
    }
}

/// How a text looks. Paragraphs and runs of letters are in the order of the text, each with where it ends.
#[derive(Clone, Debug, Default)]
pub(crate) struct Layout {
    pub(crate) shapes: Vec<Shape>,
    pub(crate) runs: Vec<Run>,
    /// What paragraphs and runs say, by their numbers.
    pub(crate) stands: Vec<Stands>,
    pub(crate) chars: Vec<CharProps>,
}

/// How a paragraph looks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape {
    pub(crate) end: usize,
    pub(crate) stands: usize,
    /// The number of its style: 0 for the one that the others are over, and from 255 down for those.
    pub(crate) style: u8,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub(crate) end: usize,
    pub(crate) chars: usize,
    pub(crate) object: Option<Object>,
}

/// Something in the text that is no letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Object {
    /// Where in the file it is.
    pub(crate) place: usize,
    pub(crate) width: Length,
    pub(crate) height: Length,
}

/// How paragraphs look that say it by a number.
struct Kind {
    number: u32,
    stands: usize,
    style: u8,
    chars: usize,
}

impl Layout {
    /// Reads what there is of it; `false` if that is not all.
    pub(crate) fn read(mut from: Bytes<'_>, taker: &mut Taker<'_>) -> Result<(Layout, bool), Error> {
        let mut layout = Layout::default();
        let is_whole = layout.take(&mut from, taker)?.is_some();
        // Letters that nothing is said of are as their style has them.
        Ok((layout, is_whole))
    }

    fn take(&mut self, from: &mut Bytes<'_>, taker: &mut Taker<'_>) -> Result<Option<()>, Error> {
        let Some(has_styles) = from.word().map(|word| word != 0) else { return Ok(None) };
        let Some(count) = from.byte() else { return Ok(None) };
        let mut kinds: Vec<Kind> = Vec::new();
        for _ in 0..count {
            let Some(number) = from.long() else { return Ok(None) };
            let Some((stands, style)) = self.paragraph(from, has_styles, taker)? else { return Ok(None) };
            let Some(chars) = taker.chars(from)? else { return Ok(None) };
            self.chars.push(chars);
            kinds.push(Kind { number, stands, style, chars: self.chars.len() - 1 });
        }
        // How many of the runs that come later each paragraph has, or how the whole of it looks.
        let mut parts = Vec::new();
        let Some(count) = from.size() else { return Ok(None) };
        let mut end = 0_usize;
        let mut is_whole = true;
        for _ in 0..count {
            let (Some(len), Some(kind)) = (from.size(), from.byte()) else {
                is_whole = false;
                break;
            };
            taker.budget.work(1 + kinds.len())?;
            taker.budget.memory(2 * (size_of::<Shape>() + size_of::<Result<usize, usize>>()))?;
            end = end.saturating_add(len);
            if kind == 0 {
                let Some((stands, style)) = self.paragraph(from, has_styles, taker)? else {
                    is_whole = false;
                    break;
                };
                let Some(runs) = from.size() else {
                    is_whole = false;
                    break;
                };
                self.shapes.push(Shape { end, stands, style });
                parts.push(Err(runs));
            } else {
                let Some(kind) = kinds.iter().find(|own| own.number == kind.into()) else {
                    is_whole = false;
                    break;
                };
                self.shapes.push(Shape { end, stands: kind.stands, style: kind.style });
                parts.push(Ok(kind.chars));
            }
        }
        if !is_whole {
            // Without the end of the list it is not known where the runs are.
            self.shapes.truncate(parts.len());
        }
        let mut runs = if is_whole { from.size() } else { None };
        let is_whole = runs.is_some();
        for at in 0..self.shapes.len() {
            let end = self.shapes[at].end;
            let count = match parts[at] {
                Ok(chars) => {
                    taker.budget.memory(2 * size_of::<Run>())?;
                    self.runs.push(Run { end, chars, object: None });
                    continue;
                }
                Err(count) => count,
            };
            let mut place = at.checked_sub(1).map_or(0, |before| self.shapes[before].end);
            for _ in 0..count {
                let Some(left) = runs.filter(|&left| left > 0) else { break };
                let Some(run) = self.run(from, place, taker)? else {
                    runs = None;
                    break;
                };
                runs = Some(left - 1);
                place = run.end;
                self.runs.push(run);
            }
        }
        Ok((is_whole && runs == Some(0)).then_some(()))
    }

    fn paragraph(
        &mut self,
        from: &mut Bytes<'_>,
        has_styles: bool,
        taker: &mut Taker<'_>,
    ) -> Result<Option<(usize, u8)>, Error> {
        let Some(stands) = taker.stands(from)? else { return Ok(None) };
        let Some(style) = (if has_styles { from.byte() } else { Some(0) }) else { return Ok(None) };
        self.stands.push(stands);
        Ok(Some((self.stands.len() - 1, style)))
    }

    fn run(
        &mut self,
        from: &mut Bytes<'_>,
        place: usize,
        taker: &mut Taker<'_>,
    ) -> Result<Option<Run>, Error> {
        let (Some(kind), Some(len)) = (from.byte(), from.size()) else { return Ok(None) };
        let Some(chars) = taker.chars(from)? else { return Ok(None) };
        let object = if kind == 0 {
            None
        } else {
            let mut read = || {
                from.long()?;
                let place = from.size()?;
                let [width, height] = [from.long()?, from.long()?].map(|n| Length::twips(n.into()));
                Some(Object { place, width, height })
            };
            let Some(object) = read() else { return Ok(None) };
            Some(object)
        };
        taker.budget.memory(2 * size_of::<Run>())?;
        self.chars.push(chars);
        Ok(Some(Run { end: place.saturating_add(len), chars: self.chars.len() - 1, object }))
    }
}

/// The paper, and what stands on every page.
#[derive(Clone, Debug)]
pub(crate) struct Pages<'a> {
    pub(crate) first: u32,
    /// Of the header from the top and the footer from the bottom, and the margins left, right, above and below.
    pub(crate) edges: [Length; 6],
    pub(crate) bands: [Option<Band<'a>>; 2],
    /// How wide and high the paper is.
    pub(crate) paper: Option<[Length; 2]>,
}

/// A header or a footer.
#[derive(Clone, Debug)]
pub(crate) struct Band<'a> {
    pub(crate) is_on_first: bool,
    /// How it looks where nothing else is said.
    pub(crate) base: (Stands, CharProps),
    pub(crate) text: &'a [u8],
    /// Where in the file that is.
    pub(crate) place: usize,
    pub(crate) layout: Layout,
    pub(crate) fields: Vec<Field>,
    /// Not all of it could be read.
    pub(crate) is_cut: bool,
}

/// Something in a text that the program works out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) what: Shows,
}

/// What it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shows {
    Page,
    Pages,
    Name,
    /// The day, the time of the day, or both.
    When {
        day: bool,
        time: bool,
    },
    Unknown,
}

impl<'a> Pages<'a> {
    /// Reads what there is of them; `false` if that is not all.
    pub(crate) fn read(parts: &Parts<'a>, taker: &mut Taker<'_>) -> Result<Option<(Pages<'a>, bool)>, Error> {
        let Some(mut from) = parts.get(PAGES) else { return Ok(None) };
        let mut head = || {
            let first = from.long()?;
            let mut edges = [Length::ZERO; 6];
            for edge in &mut edges {
                *edge = Length::twips(from.long()?.into());
            }
            Some((first, edges))
        };
        let Some((first, edges)) = head() else { return Ok(None) };
        let mut pages = Pages { first, edges, bands: [None, None], paper: None };
        for at in 0..2 {
            let Some(band) = Band::read(&mut from, parts, taker)? else { return Ok(Some((pages, false))) };
            pages.bands[at] = band;
        }
        let paper = from.long().and_then(|_| Some([from.long()?, from.long()?]));
        pages.paper = paper.map(|paper| paper.map(|side| Length::twips(side.into())));
        let is_whole = pages.paper.is_some();
        Ok(Some((pages, is_whole)))
    }
}

impl<'a> Band<'a> {
    fn read(
        from: &mut Bytes<'a>,
        parts: &Parts<'a>,
        taker: &mut Taker<'_>,
    ) -> Result<Option<Option<Band<'a>>>, Error> {
        let Some(head) = from.take(5) else { return Ok(None) };
        if head[0] == 0 {
            return Ok(Some(None));
        }
        let Some(stands) = taker.stands(from)? else { return Ok(None) };
        let Some(chars) = taker.chars(from)? else { return Ok(None) };
        let mut inner = || {
            from.long().filter(|&number| number == BAND)?;
            let [mut fields, mut layout] = [0; 2];
            loop {
                match from.long()? {
                    BAND_TEXT => break,
                    BAND_FIELDS => fields = from.size()?,
                    BAND_LAYOUT => layout = from.size()?,
                    _ => _ = from.long()?,
                }
            }
            let len = from.count()?;
            let place = from.place();
            Some((fields, layout, place, from.take(len)?))
        };
        let Some((fields, layout, place, text)) = inner() else { return Ok(None) };
        let mut band = Band {
            is_on_first: head[1] == 0,
            base: (stands, chars),
            text,
            place,
            layout: Layout::default(),
            fields: Vec::new(),
            is_cut: false,
        };
        if layout != 0 {
            let read = parts.at(layout).map(|from| Layout::read(from, taker)).transpose()?;
            band.is_cut |= !read.as_ref().is_some_and(|(_, is_whole)| *is_whole);
            band.layout = read.map(|(layout, _)| layout).unwrap_or_default();
        }
        if fields != 0 {
            band.is_cut |= band.fields(fields, parts, taker.budget)?.is_none();
        }
        Ok(Some(Some(band)))
    }

    fn fields(&mut self, at: usize, parts: &Parts<'_>, budget: &mut Budget) -> Result<Option<()>, Error> {
        let Some(mut from) = parts.at(at) else { return Ok(None) };
        let Some(count) = from.size() else { return Ok(None) };
        let mut place = 0_usize;
        // The last one is only how much text there is after the others.
        for _ in 1..count {
            let mut read = || Some([from.size()?, from.size()?, from.size()?, from.size()?]);
            let Some([gap, len, kind, pattern]) = read() else { return Ok(None) };
            budget.memory(2 * size_of::<Field>())?;
            let start = place.saturating_add(gap);
            place = start.saturating_add(len);
            let what = match kind {
                0x1000_005f => {
                    let mut said = parts.at(pattern);
                    let said = said.as_mut().and_then(|from| {
                        let len = from.byte()?.into();
                        from.take(len)
                    });
                    Shows::when(said.unwrap_or_default())
                }
                0x1000_0060 => Shows::Page,
                0x1000_0061 => Shows::Pages,
                0x1000_0062 => Shows::Name,
                _ => Shows::Unknown,
            };
            self.fields.push(Field { start, end: place, what });
        }
        Ok(Some(()))
    }
}

impl Shows {
    /// What a pattern shows: letters after a sign `%` each stand for a part of the day or of the time.
    fn when(pattern: &[u8]) -> Shows {
        let has = |signs: &[u8]| {
            pattern.windows(2).any(|two| two[0] == b'%' && signs.contains(&two[1].to_ascii_uppercase()))
        };
        let time = has(b"HIJTSAB");
        Shows::When { day: !time || has(b"DEFMNYXWZ123"), time }
    }
}
