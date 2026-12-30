//! Documents from before version 2 of the system. They are made of the same kind of blocks, and have less in them: one section, a
//! text of its own for each column, and elements in another order. These are put here in the order that the others have.

use docmeleon_core::{Budget, Error, Length};

use crate::blocks::Chunks;
use crate::boxes::{BandBox, target};
use crate::file::{File, word};
use crate::flow::{Flow, Run};
use crate::looks::{CHARS, PARAS};
use crate::pages::{Map, Part, SHEET};
use crate::story::Elements;

/// The handles of the list of pages, of that with what all pages are like, and of what holds for the document, in the block where it
/// begins.
const PAGES: u16 = 0x1a;
const ALL_PAGES: u16 = 0x1c;
const SETUP: u16 = 0x1e;
/// The handle of the list of elements in a block, and what stands before the first one.
const LIST: u16 = 0x22;
const LIST_HEAD: usize = 6;
/// The handle of the page itself in its block.
const WHOLE_PAGE: u16 = 0x22;
/// Where things stand in an object on a page, from its second part on: the next one, and the first one that is in it or its text.
const NEXT: usize = 13;
const INSIDE: usize = 17;
/// What an object is.
const TEXT: u16 = 12;
const BAND: u16 = 13;
/// So many points stand around a page on the screen, and places are counted from there.
const AROUND: i64 = 36;

/// How long elements are for letters, for paragraphs without their tab stops, and for graphics.
const CHAR: usize = 18;
const PARA: usize = 36;
const GRAPHIC: usize = 58;
/// The kind of graphics that is a message to the document, and the message that asks for the number of the page.
const MESSAGE: u8 = 3;
const PAGE_NUMBER: u16 = 0x4007;

/// A run ends here: there is none after it.
const LAST: u16 = 0x8000;
const NONE: u16 = 0xffff;

/// How much of a color is there: a quarter, half, three quarters, all; and nothing.
const SHARES: [u8; 4] = [73, 57, 41, 25];
const NOTHING: u8 = 89;
const WHITE: u8 = 15;

/// What a document has beside its elements.
pub(crate) struct Old {
    pub(crate) map: Map,
    /// The section, as the others have it.
    pub(crate) sheet: Vec<u8>,
    pub(crate) parts: Vec<Part>,
    pub(crate) flow: Flow,
    /// The header and the footer of the first page, if it has some of its own, and those of all pages.
    pub(crate) bands: [Vec<(Flow, BandBox)>; 2],
    pub(crate) has_title: bool,
    pub(crate) looks: Looks,
}

/// The elements, as the others have them.
#[derive(Default)]
pub(crate) struct Looks {
    pub(crate) chars: Vec<Vec<u8>>,
    pub(crate) paras: Vec<Vec<u8>>,
    pub(crate) graphics: Vec<Vec<u8>>,
    /// The numbers by which paragraphs name their elements, in order, and which element each one is.
    names: Vec<(u16, u16)>,
}

/// A list of words and bytes at places.
struct New(Vec<u8>);

impl New {
    fn word(mut self, at: usize, word: u16) -> New {
        self.0[at..at + 2].copy_from_slice(&word.to_le_bytes());
        self
    }

    fn bytes(mut self, at: usize, bytes: &[u8]) -> New {
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
        self
    }

    /// The others have lengths in eighths of a point.
    fn points(self, at: usize, points: u16) -> New {
        self.word(at, points.saturating_mul(8))
    }
}

/// A color and how much of it is there.
fn color(old: &[u8], at: usize) -> ([u8; 4], u8) {
    let [first, how, green, blue] =
        old.get(at..).and_then(|rest| rest.first_chunk()).copied().unwrap_or_default();
    let share = if how & 0x10 != 0 { NOTHING } else { SHARES[usize::from(how >> 5 & 3)] };
    ([first, how & 0x80, green, blue], share)
}

/// The same for what is behind something. White is the paper.
fn background(old: &[u8], at: usize) -> ([u8; 4], u8) {
    match color(old, at) {
        (all @ [WHITE, 0, ..], _) => (all, NOTHING),
        other => other,
    }
}

fn chars(old: &[u8]) -> Vec<u8> {
    if word(old, 0) == 0 {
        // This place is free.
        return Vec::new();
    }
    let (own, share) = color(old, 10);
    New(vec![0; CHARS])
        .word(3, NONE)
        .bytes(5, &old[4..10])
        .bytes(11, &own)
        .word(15, word(old, 14))
        .bytes(17, &[100, 100])
        .bytes(21, &[share])
        .bytes(28, &[NOTHING])
        .0
}

fn paras(old: &[u8]) -> Vec<u8> {
    let edges = word(old, 6);
    // For a double line this is how far the two are apart.
    let shadow = edges >> 2 & 3;
    let has_shadow = shadow > 0 && edges & 0x0800 == 0;
    let ([border, back], bits) = ([color(old, 8), background(old, 27)], old[12]);
    let every = [0, 36 * 8, 72 * 8, 227][usize::from(bits >> 4 & 3)];
    let tabs = old[PARA..].as_chunks::<4>().0;
    let mut new = New(vec![0; PARAS + 8 * tabs.len()])
        .word(3, NONE)
        .word(5, edges & 0xfc00 | if has_shadow { 0x0200 } else { 0 })
        .bytes(7, &border.0)
        .word(11, u16::from(bits >> 6) << 14)
        .points(13, word(old, 13))
        .points(15, word(old, 15))
        .points(17, word(old, 17))
        .word(19, word(old, 19))
        .points(21, word(old, 21))
        // These have 256ths of a point.
        .word(23, word(old, 23) / 32)
        .word(25, word(old, 25) / 32)
        .bytes(27, &back.0)
        .bytes(31, &[tabs.len() as u8])
        .bytes(32, &[((edges >> 7 & 7) as u8 + 1) * 8, (edges >> 4 & 7) as u8 * 8, shadow as u8 * 8])
        .bytes(35, &[border.1, back.1])
        .word(41, every);
    for (n, &[low, high, bits, anchor]) in tabs.iter().enumerate() {
        let at = PARAS + 8 * n;
        new = new
            .points(at, u16::from_le_bytes([low, high]))
            .bytes(at + 2, &[bits & 0x0f, SHARES[3], (bits >> 6) * 8, (bits >> 4 & 3) * 8, anchor]);
    }
    new.0
}

/// A field with the number of the page, or a picture.
fn graphics(old: &[u8]) -> Vec<u8> {
    let is_field = old[40] == MESSAGE && word(old, 42) == PAGE_NUMBER;
    let new = New(vec![0; 50]).word(7, word(old, 4)).word(9, word(old, 6)).bytes(11, &[u8::from(is_field)]);
    // Without a block there is nothing that can be read.
    new.word(3, u16::from(!is_field)).0
}

impl Looks {
    fn of(file: &File<'_>, setup: &[u8], budget: &mut Budget) -> Result<Looks, Error> {
        let mut list = |at: usize| -> Result<&[u8], Error> {
            let list = Chunks::of(file, word(setup, at)).map(|chunks| chunks.get(LIST)).unwrap_or_default();
            budget.memory(8 * list.len())?;
            Ok(list)
        };
        let [char_list, para_list, graphic_list] = [list(20)?, list(22)?, list(24)?];
        let rest = |list: &'_ [u8]| list.len().min(LIST_HEAD);
        let mut looks = Looks {
            chars: char_list[rest(char_list)..].as_chunks::<CHAR>().0.iter().map(|own| chars(own)).collect(),
            graphics: graphic_list[rest(graphic_list)..]
                .as_chunks::<GRAPHIC>()
                .0
                .iter()
                .map(|own| graphics(own))
                .collect(),
            ..Looks::default()
        };
        let mut rest = &para_list[rest(para_list)..];
        while let Some(&tabs) = rest.get(31) {
            let Some((own, next)) = rest.split_at_checked(PARA + 4 * usize::from(tabs)) else { break };
            looks.names.push((word(own, 4), looks.paras.len() as u16));
            looks.paras.push(paras(own));
            rest = next;
        }
        looks.names.sort_unstable();
        Ok(looks)
    }

    /// They as they are for the rest of the reader.
    pub(crate) fn elements(&self) -> Elements<'_> {
        let [chars, paras, graphics] =
            [&self.chars, &self.paras, &self.graphics].map(|all| all.iter().map(Vec::as_slice).collect());
        Elements { chars, paras, graphics, ..Elements::default() }
    }

    /// The element for paragraphs with a name.
    fn named(&self, name: u16) -> u16 {
        let at = self.names.partition_point(|&(other, _)| other < name);
        self.names.get(at).filter(|own| own.0 == name).map_or(NONE, |own| own.1)
    }

    /// The text of an object, with its runs.
    fn flow(&self, chunks: Chunks<'_>, own: &[u8], budget: &mut Budget) -> Result<Flow, Error> {
        let chunk = |n: usize| chunks.get(word(own, INSIDE + 2 * n));
        let text = chunk(0);
        budget.memory(text.len())?;
        let mut runs = |n: usize, element: &dyn Fn(u16) -> u16| {
            let all = chunk(n).get(10..).unwrap_or_default().as_chunks::<4>().0;
            budget.memory(all.len() * size_of::<Run>())?;
            let all = all.iter().map(|run| (word(run, 0), word(run, 2))).take_while(|run| run.0 != LAST);
            Ok(all.map(|(start, name)| Run { start: start.into(), element: element(name) }).collect())
        };
        // These are named by where they stand in their list.
        let at = |len: usize| {
            move |name: u16| {
                let at = usize::from(name).checked_sub(LIST_HEAD).filter(|at| at.is_multiple_of(len));
                at.map_or(NONE, |at| (at / len) as u16)
            }
        };
        Ok(Flow {
            chars: runs(1, &at(CHAR))?,
            paras: runs(2, &|name| self.named(name))?,
            graphics: runs(4, &at(GRAPHIC))?,
            links: Vec::new(),
            text: text.strip_suffix(&[0]).unwrap_or(text).to_vec(),
        })
    }
}

impl Old {
    /// None if the file does not have what each document has.
    pub(crate) fn of(file: &File<'_>, budget: &mut Budget) -> Result<Option<Old>, Error> {
        let Some(chunks) = Chunks::of(file, file.map()) else { return Ok(None) };
        let [list, all, setup] = [PAGES, ALL_PAGES, SETUP].map(|handle| chunks.get(handle));
        let len = usize::from(word(list, 2));
        let pages = list.get(4..).filter(|_| len >= 6).unwrap_or_default().chunks_exact(len.max(1));
        let pages: Vec<&[u8]> = pages.take(word(list, 0).into()).collect();
        if pages.is_empty() || setup.len() < 26 {
            return Ok(None);
        }

        let mut old = Old {
            map: Map::of_page(word(all, 4), word(all, 6)),
            sheet: sheet(setup, pages.len() as u16),
            parts: Vec::new(),
            flow: Flow::default(),
            bands: [Vec::new(), Vec::new()],
            has_title: word(setup, 8) != 0,
            looks: Looks::of(file, setup, budget)?,
        };
        for (n, page) in pages.iter().enumerate() {
            old.page(file, n, word(page, 0), budget)?;
        }
        Ok(Some(old))
    }

    /// The texts that stand on a page.
    fn page(&mut self, file: &File<'_>, n: usize, block: u16, budget: &mut Budget) -> Result<(), Error> {
        // Those of the second page are on all others, and those of the first one if it is no title.
        let which = match n {
            0 if self.has_title => Some(0),
            0 => Some(1),
            1 if self.has_title => Some(1),
            _ => None,
        };
        let page = Chunks::of(file, block).map(|chunks| chunks.get(WHOLE_PAGE)).unwrap_or_default();
        let mut next = target(own(page), INSIDE, block);
        while let Some((block, chunk)) = next {
            // This ends as well if a damaged file goes round in a circle.
            budget.work(1000)?;
            let Some(chunks) = Chunks::of(file, block) else { break };
            let object = chunks.get(chunk);
            let part = own(object);
            next = target(part, NEXT, block);
            let place = [0, 2, 4, 6].map(|at| i64::from(word(part, at)));
            match word(object, 2) {
                TEXT => {
                    let flow = self.looks.flow(chunks, part, budget)?;
                    let start = self.flow.text.len();
                    let column = [place[0], place[2]].map(|side| Length::points(side - AROUND));
                    self.flow.add(flow);
                    self.parts.push(Part::new([start, self.flow.text.len()], n, column));
                }
                BAND => {
                    let Some(which) = which else { continue };
                    let flow = self.looks.flow(chunks, part, budget)?;
                    let [left, top, right, bottom] = place.map(Length::points);
                    let around = Length::points(AROUND);
                    let found = BandBox {
                        text: (block, chunk),
                        left: left - around,
                        top: top - around,
                        width: right - left,
                        height: bottom - top,
                    };
                    self.bands[which].push((flow, found));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// The second part of an object.
fn own(object: &[u8]) -> &[u8] {
    object.get(usize::from(word(object, 4))..).unwrap_or_default()
}

/// The section: its columns and its margins.
fn sheet(setup: &[u8], pages: u16) -> Vec<u8> {
    let mut new = New(vec![0; SHEET])
        .word(5, 1)
        .word(7, 1)
        .word(9, setup[3].into())
        .points(11, setup[5].into())
        .points(13, setup[4].into())
        .word(42, pages);
    for side in 0..4 {
        new = new.points(15 + 2 * side, word(setup, 10 + 2 * side));
    }
    new.0
}
