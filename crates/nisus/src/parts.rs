//! The parts of a file, as its resources have them.

use docmeleon_core::{Budget, Error, Rgb};
use docmeleon_packing::mac_resources::Resource;
use docmeleon_text::NumberKind;

use crate::numbers::{self, Variable};
use crate::zones::{be, pascal, records};

/// The number that nearly all resources have.
const USUAL: u16 = 1003;
/// That of the rulers with names, of the page, of the length of the text, and of the pictures that belong to a page.
const NAMED_RULERS: u16 = 1004;
const PAGE: u16 = 128;
const PAGE_PICTURES: u16 = 20_000;
/// How long the entries of the tables are.
const LOOK: usize = 98;
const OWN_COLOR: usize = 12;
const NAMED_LOOK: usize = 58;
const BAND: usize = 32;
const NOTE: usize = 36;
const RUN: usize = 10;
const PLACED: usize = 14;
/// Behind the last paragraph.
const END: u32 = 0x7fff_ffff;
/// The shortest ruler, with the place and the length before it.
const RULER: usize = 65;
/// The kind of record that has the name of a mark, and the number of its text.
const MARK_NAME: (u32, u32) = (1, 100);

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The text itself, that of all headers and footers, and that of all notes.
    pub stories: [Story; 3],
    /// What text looks like; a run names one of these by its place.
    pub looks: Vec<Look>,
    /// The looks that have a name, and what else a look can point to.
    pub named_looks: Vec<NamedLook>,
    /// The rulers with a name.
    pub named_rulers: Vec<Ruler>,
    /// The names of the fonts by their numbers.
    pub fonts: Vec<(u16, Vec<u8>)>,
    /// What the numbers of each series are to look like.
    pub series: Vec<Variable>,
    /// Where the numbers of pages begin again.
    pub restarts: Vec<Restart>,
    /// The headers and footers.
    pub bands: Vec<Band>,
    /// For each note the paragraph behind its last one, in the text of the notes.
    pub notes: Vec<u32>,
    /// The places with a name.
    pub marks: Vec<Mark>,
    /// The paper and where the text is on it.
    pub page: Option<PageLayout>,
    /// The pictures by their numbers, in QuickDraw's format.
    pub pictures: Vec<(u16, Vec<u8>)>,
    /// Those that belong to a page: which page, counted from 0, and which picture.
    pub page_pictures: Vec<(u16, u16)>,
    /// Pictures are of other programs, which could change them.
    pub has_objects: bool,
    /// Something of the file is not there, or not right.
    pub is_damaged: bool,
}

/// A text with what holds for its parts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Story {
    /// The text, in the sets of characters that its fonts have. Each paragraph ends with a return.
    pub text: Vec<u8>,
    /// From where on which look holds.
    pub runs: Vec<(usize, u16)>,
    /// From which paragraph on which ruler holds.
    pub rulers: Vec<(u32, Ruler)>,
    /// What the program works out, in the order of the numbers that looks have for them.
    pub variables: Vec<Variable>,
    /// Pictures that hang on a paragraph.
    pub placed: Vec<Placed>,
}

/// What text looks like.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// For a picture, its number.
    pub picture: u16,
    /// The number of the font; from 0xfe00 on it is none.
    pub font: u16,
    /// The size in points; 0xff00 for none.
    pub size: u16,
    /// Bits: bold, italic, underlined, outline, shadow, letters closer together, letters further apart.
    pub face: u16,
    /// Bits for what else it can look like.
    pub more: u16,
    /// The colour of the letters.
    pub color: Option<Rgb>,
    /// How much further letters are apart, in points with 16 bits behind the point.
    pub spacing: i32,
    /// Which of the things that the program works out the sign with this look is: the lowest number is the first of them.
    pub variable: Option<u32>,
    /// The edges of a picture in the line: top, left, bottom, right.
    pub edges: [i16; 4],
    /// The [`NamedLook`]s that it points to.
    pub named: Vec<u16>,
}

/// A look with a name, or something else that has a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedLook {
    /// Its name.
    pub name: Vec<u8>,
    /// 0 for a look, 1 for a word of a list such as the index, 2 for the name of a mark that text refers to.
    pub kind: u16,
    /// What it looks like.
    pub look: Look,
}

/// How far lines are apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spacing {
    /// As the letters need, but not less than so many points.
    #[default]
    Auto,
    /// Exactly so many points.
    Fixed,
    /// So many lines.
    Lines,
}

/// How paragraphs stand. Lengths are in points, as numbers of 16 and 16 bits; places count from the left edge of the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ruler {
    /// Its name; empty if it has none.
    pub name: Vec<u8>,
    /// What the next two are.
    pub spacing: Spacing,
    /// From line to line.
    pub line: i32,
    /// The room above a paragraph.
    pub above: i32,
    /// 0 at the left, 1 in the middle, 2 at the right, 3 at both sides.
    pub alignment: u8,
    /// Where the first line starts.
    pub first: i32,
    /// Where the others start.
    pub left: i32,
    /// Where lines end.
    pub right: i32,
    /// The tab stops.
    pub tabs: Vec<RulerTab>,
}

/// A tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RulerTab {
    /// Where it is.
    pub place: i32,
    /// 1 at the left, 2 in the middle, 3 at the right, 4 at the decimal sign.
    pub kind: u8,
    /// The letter that fills the room before it, or 0.
    pub leader: u8,
}

/// A header or a footer. It holds from the page on which its paragraph ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Band {
    /// The paragraph of the text that it hangs on.
    pub paragraph: u32,
    /// The paragraph behind its last one, in the text of all of them.
    pub end: u32,
    /// Bits: odd pages, even pages, header, footer.
    pub kind: u16,
    /// How high it is, in points.
    pub height: u16,
}

/// Where the numbers of pages begin again: on the page on which a paragraph ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Restart {
    /// The paragraph.
    pub paragraph: u32,
    /// What the numbers look like from there on.
    pub kind: NumberKind,
    /// The first of them.
    pub start: u16,
}

/// An end of a place with a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    /// Where it is in the text.
    pub at: usize,
    /// It is the end and not the start.
    pub is_end: bool,
    /// The name.
    pub name: Vec<u8>,
}

/// A picture that hangs on a paragraph and not in a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    /// The paragraph.
    pub paragraph: u32,
    /// Its edges, from the start of that paragraph: top, left, bottom, right.
    pub edges: [i16; 4],
    /// Its number.
    pub picture: u16,
}

/// A page. Edges are top, left, bottom and right, in points from the corner of what the printer reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageLayout {
    /// The paper.
    pub paper: [i16; 4],
    /// All columns of the text.
    pub text: [i16; 4],
    /// The first column.
    pub column: [i16; 4],
    /// How many columns there are.
    pub columns: u16,
    /// The room between them.
    pub gap: i16,
}

fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| u16::from_be_bytes(*bytes))
}

fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).map_or(0, be)
}

fn edges(data: &[u8], at: usize) -> [i16; 4] {
    [0, 2, 4, 6].map(|side| word(data, at + side).cast_signed())
}

/// Finds places that are said as a paragraph, a word in it and a letter in that. A word ends after each space and each tab.
struct Places<'t> {
    text: &'t [u8],
    lines: Vec<usize>,
    /// Where the last one was found: its paragraph, its word and where that starts.
    last: (usize, usize, usize),
}

impl<'t> Places<'t> {
    fn new(text: &'t [u8], budget: &mut Budget) -> Result<Places<'t>, Error> {
        budget.work(text.len())?;
        let ends = || text.iter().enumerate().filter(|(_, byte)| **byte == b'\r').map(|(at, _)| at + 1);
        budget.memory(size_of::<usize>() * (1 + ends().count()))?;
        Ok(Places { text, lines: std::iter::once(0).chain(ends()).collect(), last: (0, 0, 0) })
    }

    /// The end of a paragraph, before its return.
    fn end(&self, paragraph: usize) -> usize {
        self.lines.get(paragraph + 1).map_or(self.text.len(), |next| next - 1)
    }

    fn at(&mut self, data: &[u8], budget: &mut Budget) -> Result<Option<usize>, Error> {
        let [paragraph, word, letter] = [long(data, 0) as usize, word(data, 4).into(), word(data, 6).into()];
        let Some(&start) = self.lines.get(paragraph) else { return Ok(None) };
        let end = self.end(paragraph);
        let (mut now, mut at) = match self.last {
            (same, before, at) if same == paragraph && before <= word => (before, at),
            _ => (0, start),
        };
        let from = at;
        while now < word && at < end {
            now += usize::from(matches!(self.text[at], b' ' | b'\t'));
            at += 1;
        }
        budget.work(1 + at - from)?;
        self.last = (paragraph, now, at);
        // The end of a paragraph belongs to it.
        Ok(Some((at + letter).min(end + 1).min(self.text.len())))
    }
}

impl Look {
    /// One of the table, and the colours of its own if there is a table of these.
    fn new(data: &[u8], own: Option<&[u8]>) -> Look {
        let full = u16::MAX;
        let color = match word(data, 14) {
            0 | 0xff00 => None,
            1 => Some([full, 0, 0]),
            2 => Some([0, full, 0]),
            3 => Some([0, 0, full]),
            4 => Some([0, full, full]),
            5 => Some([full, 0, full]),
            6 => Some([full, full, 0]),
            7 => Some([full; 3]),
            _ => own.map(|own| [2, 4, 6].map(|at| word(own, at))),
        };
        let variable = long(data, 70);
        let named = data.get(26..70).unwrap_or_default().as_chunks::<4>().0;
        Look {
            picture: word(data, 0),
            font: word(data, 2),
            size: word(data, 4),
            face: word(data, 6),
            more: word(data, 8),
            color: color.map(|[red, green, blue]| Rgb { red, green, blue }),
            spacing: long(data, 66).cast_signed(),
            variable: (variable != u32::MAX).then_some(variable),
            edges: edges(data, 90),
            named: named.iter().filter(|entry| word(*entry, 0) != 0).map(|entry| word(entry, 2)).collect(),
        }
    }

    /// One with a name, of which the entries are shorter.
    fn named(data: &[u8]) -> Look {
        let mut entry = [0; LOOK];
        for (to, from) in [(2, 0), (4, 2), (6, 4), (8, 6), (14, 26)] {
            entry[to..to + 2].copy_from_slice(&word(data, from).to_be_bytes());
        }
        Look { variable: None, ..Look::new(&entry, None) }
    }
}

impl Ruler {
    /// One of the first versions: the lines, and then the edges and tab stops in one list.
    fn of_first(data: &[u8]) -> Ruler {
        let (head, entries) = data.split_at_checked(4).unwrap_or_default();
        let of = |at: usize| i32::from(head.get(at).copied().unwrap_or(0)) << 16;
        let mut ruler = Ruler {
            line: of(1),
            above: of(2),
            alignment: head.get(3).copied().unwrap_or(0),
            ..Ruler::default()
        };
        for entry in entries.as_chunks::<8>().0 {
            let place = i32::from(word(entry, 6).cast_signed()) << 16;
            match entry[4] {
                0x40 => ruler.first = place,
                0x41 => ruler.left = place,
                0x42 => ruler.right = place,
                kind => ruler.tabs.push(RulerTab { place, kind, leader: entry[5] }),
            }
        }
        ruler
    }

    /// One with the place and the length before it.
    fn new(data: &[u8]) -> Ruler {
        let fixed = |at: usize| long(data, at).cast_signed();
        let count = usize::from(word(data, 62));
        let rest = data.get(64..).unwrap_or_default();
        let all = rest.as_chunks::<8>().0;
        let tabs = &all[..count.min(all.len())];
        Ruler {
            name: pascal(rest.get(8 * count..).unwrap_or_default()).to_vec(),
            spacing: match data.get(32) {
                Some(1) => Spacing::Fixed,
                Some(2) => Spacing::Lines,
                _ => Spacing::Auto,
            },
            line: fixed(8),
            above: fixed(12),
            alignment: data.get(17).copied().unwrap_or(0),
            first: fixed(20),
            left: fixed(24),
            right: fixed(28),
            tabs: tabs
                .iter()
                .map(|tab| RulerTab { place: be(tab).cast_signed(), kind: tab[4], leader: tab[5] })
                .collect(),
        }
    }
}

/// The rulers of a table with where each begins, and whether all is right.
fn rulers(data: &[u8], budget: &mut Budget) -> Result<(Vec<(u32, Ruler)>, bool), Error> {
    budget.memory(data.len().saturating_mul(2))?;
    let mut all = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        let (paragraph, len) = (long(rest, 0), long(rest, 4) as usize);
        if paragraph == END {
            break;
        }
        let Some((ruler, next)) = rest.split_at_checked(len).filter(|_| len >= RULER) else {
            return Ok((all, false));
        };
        all.push((paragraph, Ruler::new(ruler)));
        rest = next;
    }
    Ok((all, true))
}

/// The same of the first versions. Only the start of a ruler begins with a paragraph, and the first one is that of the first.
fn first_rulers(data: &[u8], budget: &mut Budget) -> Result<Vec<(u32, Ruler)>, Error> {
    budget.memory(data.len().saturating_mul(8))?;
    let mut all = Vec::new();
    let mut rest = data;
    while rest.len() >= 8 {
        let is_entry = |entry: &[u8; 8]| entry[..4] == [0; 4];
        let count = rest[8..].as_chunks::<8>().0.iter().take_while(|entry| is_entry(entry)).count();
        let (ruler, next) = rest.split_at(8 + 8 * count);
        all.push((long(ruler, 0), Ruler::of_first(&ruler[4..])));
        rest = next;
    }
    Ok(all)
}

/// The names of a list, each with its length before it.
fn names(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let (len, after) = rest.split_at_checked(2)?;
        let len = usize::from(word(len, 0));
        let name = pascal(&after[..len.min(after.len())]);
        rest = after.get(len.next_multiple_of(2)..).unwrap_or_default();
        Some(name)
    })
}

/// The fonts of a list, each a number and a name.
fn fonts(data: &[u8], budget: &mut Budget) -> Result<Vec<(u16, Vec<u8>)>, Error> {
    let mut all = Vec::new();
    let mut rest = data;
    while rest.len() > 2 {
        let name = pascal(&rest[2..]);
        budget.memory(size_of::<(u16, Vec<u8>)>() + name.len())?;
        all.push((word(rest, 0), name.to_vec()));
        rest = rest.get((3 + name.len()).next_multiple_of(2)..).unwrap_or_default();
    }
    Ok(all)
}

/// The resources of a file by kind and number.
struct Table<'a>(&'a [Resource<'a>]);

impl<'a> Table<'a> {
    fn find(&self, kind: &[u8; 4], number: u16) -> Option<&'a [u8]> {
        let found = self.0.iter().find(|resource| resource.kind == *kind && resource.number == number);
        found.map(|resource| resource.data)
    }

    fn get(&self, kind: &[u8; 4]) -> &'a [u8] {
        self.find(kind, USUAL).unwrap_or_default()
    }

    /// The entries of a table of which all have the same length, and whether there is something else behind them.
    fn entries(&self, kind: &[u8; 4], len: usize) -> (std::slice::ChunksExact<'a, u8>, bool) {
        let data = self.get(kind);
        (data.chunks_exact(len), !data.len().is_multiple_of(len))
    }
}

impl Parts {
    pub(crate) fn new(
        mut text: Vec<u8>,
        all: &[Resource<'_>],
        is_damaged: bool,
        budget: &mut Budget,
    ) -> Result<Parts, Error> {
        budget.work(64 * all.len())?;
        let table = Table(all);
        // Behind the text a file for OpenDoc has what belongs to that.
        if let Some(own) = table.find(b"odLN", PAGE) {
            text.truncate(long(own, 0) as usize);
        }
        let mut parts = Parts {
            is_damaged,
            has_objects: !table.get(b"PLAC").is_empty() || table.find(b"odLN", PAGE).is_some(),
            ..Parts::default()
        };
        parts.looks(&table, budget)?;
        let bands = table.get(b"HFTX");
        let notes = table.get(b"FNTX");
        budget.memory(bands.len() + notes.len())?;
        parts.stories = [
            parts.story(text, &table, [b"FRMT", b"RULE", b"RLRS", b"VARI", b"PICD"], budget)?,
            parts.story(bands.to_vec(), &table, [b"HFRM", b"HRUL", b"HRLR", b"HVAR", b"HPIC"], budget)?,
            parts.story(notes.to_vec(), &table, [b"FFRM", b"FRUL", b"FRLR", b"FVAR", b"FPIC"], budget)?,
        ];
        parts.numbers(&table, budget)?;
        parts.marks(&table, budget)?;
        let (entries, is_odd) = table.entries(b"HF  ", BAND);
        parts.is_damaged |= is_odd;
        budget.memory(entries.len() * size_of::<Band>())?;
        parts.bands = entries
            .map(|entry| Band {
                paragraph: long(entry, 0),
                end: long(entry, 4),
                kind: word(entry, 8),
                height: word(entry, 10),
            })
            .collect();
        let (entries, is_odd) = table.entries(b"FOOT", NOTE);
        parts.is_damaged |= is_odd;
        budget.memory(entries.len() * size_of::<u32>())?;
        parts.notes = entries.map(|entry| long(entry, 8)).collect();
        parts.page = table.find(b"PGLY", PAGE).filter(|page| page.len() >= 96).map(|page| PageLayout {
            paper: edges(page, 88),
            text: edges(page, 14),
            column: edges(page, 22),
            columns: word(page, 36).saturating_add(1),
            gap: word(page, 38).cast_signed(),
        });
        for picture in all.iter().filter(|resource| resource.kind == *b"PICT") {
            budget.memory(size_of::<(u16, Vec<u8>)>() + picture.data.len())?;
            parts.pictures.push((picture.number, picture.data.to_vec()));
            if let Some(page) = picture.number.checked_sub(PAGE_PICTURES) {
                parts.page_pictures.push((page, picture.number));
            }
        }
        parts.pictures.sort_by_key(|picture| picture.0);
        parts.page_pictures.sort_unstable();
        Ok(parts)
    }

    /// The looks, those with names, and the fonts.
    fn looks(&mut self, table: &Table<'_>, budget: &mut Budget) -> Result<(), Error> {
        let (entries, is_odd) = table.entries(b"FTAB", LOOK);
        budget.memory(entries.len() * (size_of::<Look>() + 32))?;
        let own = table.get(b"FTA2").as_chunks::<OWN_COLOR>().0;
        let look = |(at, entry): (usize, _)| Look::new(entry, own.get(at).map(<[u8; OWN_COLOR]>::as_slice));
        self.looks = entries.enumerate().map(look).collect();
        let (entries, is_odd_too) = table.entries(b"STYL", NAMED_LOOK);
        self.is_damaged |= is_odd || is_odd_too;
        let names_of_looks = table.get(b"STNM");
        budget.memory(entries.len() * size_of::<NamedLook>() + names_of_looks.len())?;
        let mut all = names(names_of_looks);
        self.named_looks = entries
            .map(|entry| NamedLook {
                name: all.next().unwrap_or_default().to_vec(),
                kind: word(entry, 12),
                look: Look::named(entry),
            })
            .collect();
        let found = table.find(b"RULE", NAMED_RULERS).unwrap_or_default();
        let (rulers, is_right) = rulers(found, budget)?;
        self.is_damaged |= !is_right;
        self.named_rulers = rulers.into_iter().map(|ruler| ruler.1).collect();
        self.fonts = fonts(table.get(b"FLST"), budget)?;
        Ok(())
    }

    /// A text with its resources: runs, rulers, rulers of the first versions, what is worked out, and pictures.
    fn story(
        &mut self,
        text: Vec<u8>,
        table: &Table<'_>,
        kinds: [&[u8; 4]; 5],
        budget: &mut Budget,
    ) -> Result<Story, Error> {
        let [runs, own_rulers, old_rulers, variables, placed] = kinds;
        let mut story = Story::default();
        let (entries, is_odd) = table.entries(runs, RUN);
        self.is_damaged |= is_odd;
        budget.memory(entries.len() * size_of::<(usize, u16)>())?;
        let mut places = Places::new(&text, budget)?;
        let mut last = 0;
        for entry in entries {
            match places.at(entry, budget)? {
                Some(at) if at >= last => {
                    story.runs.push((at, word(entry, 8)));
                    last = at;
                }
                // Behind the text there may be one more.
                None if long(entry, 0) as usize == places.lines.len() => {}
                _ => self.is_damaged = true,
            }
        }
        let (rulers, is_right) = rulers(table.get(own_rulers), budget)?;
        self.is_damaged |= !is_right;
        story.rulers = rulers;
        if story.rulers.is_empty() {
            story.rulers = first_rulers(table.get(old_rulers), budget)?;
        }
        for record in records(table.get(variables), budget)? {
            budget.memory(size_of::<Variable>() + 64)?;
            story.variables.push(Variable::new(&record));
        }
        let entries = table.entries(placed, PLACED).0;
        budget.memory(entries.len() * size_of::<Placed>())?;
        let picture =
            |entry| Placed { paragraph: long(entry, 0), edges: edges(entry, 4), picture: word(entry, 12) };
        story.placed = entries.map(picture).collect();
        story.placed.sort_by_key(|placed| (placed.paragraph, placed.edges[0], placed.edges[1]));
        story.text = text;
        Ok(story)
    }

    /// What numbers look like, and where those of pages begin again.
    fn numbers(&mut self, table: &Table<'_>, budget: &mut Budget) -> Result<(), Error> {
        for record in records(table.get(b"DSPL"), budget)? {
            budget.memory(size_of::<Variable>() + 64)?;
            self.series.push(Variable::new(&record));
        }
        let counted = table.get(b"CNTR").get(4..).unwrap_or_default().as_chunks::<12>().0;
        for (entry, record) in counted.iter().zip(records(table.get(b"VRS "), budget)?) {
            if long(entry, 0) == u32::from(numbers::PAGE) {
                budget.memory(size_of::<Restart>())?;
                self.restarts.push(Restart {
                    paragraph: long(entry, 4),
                    kind: numbers::kind(record.number(5).unwrap_or(0)),
                    start: record.number(6).map_or(1, |start| start as u16),
                });
            }
        }
        Ok(())
    }

    /// The places with names, which older versions have as a list of ends and newer ones as records.
    fn marks(&mut self, table: &Table<'_>, budget: &mut Budget) -> Result<(), Error> {
        let mut all: Vec<Mark> = Vec::new();
        let mut between = [0; 2];
        for record in records(table.get(b"MRK7"), budget)? {
            if let Some(places) = record.value(END) {
                between = [long(places, 0) as usize, long(places, 4) as usize];
            } else if record.number == MARK_NAME.0 {
                let name = record.text(MARK_NAME.1);
                budget.memory(2 * (size_of::<Mark>() + name.len()))?;
                if between[0] <= between[1] && between[1] <= self.stories[0].text.len() {
                    all.extend([(between[0], false), (between[1], true)].map(|(at, is_end)| Mark {
                        at,
                        is_end,
                        name: name.to_vec(),
                    }));
                } else {
                    self.is_damaged = true;
                }
            }
        }
        let mut rest = table.get(b"MARK");
        let mut places = Places::new(&self.stories[0].text, budget)?;
        while rest.len() > 10 {
            let name = pascal(&rest[10..]);
            budget.memory(size_of::<Mark>() + name.len())?;
            if let Some(at) = places.at(rest, budget)? {
                all.push(Mark { at, is_end: word(rest, 8) != 0, name: name.to_vec() });
            }
            rest = rest.get((11 + name.len()).next_multiple_of(2)..).unwrap_or_default();
        }
        all.sort_by_key(|mark| mark.at);
        all.retain(|mark| !mark.name.is_empty());
        self.marks = all;
        Ok(())
    }
}
