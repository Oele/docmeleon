//! From the pieces of a file to a document.

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::*;

use crate::file::{File, bytes, u16_at, u32_at};
use crate::flow::{Of, Reader};
use crate::items::{Item, Items, kind};
use crate::lines::{self, CHAPTER_HEAD, Lines, sign};
use crate::looks;

const USUAL_FONT: &str = "Geneva";
const USUAL_SIZE: Length = Length::points(12);
/// No file was seen to say how far tab stops are apart after a ruler's own ones.
const USUAL_TAB: Length = Length::points(36);
/// Where the document says how large its paper is, and what of it the text and the headers have, each from the top and the left.
const PAPER: usize = 0xfa;
const ROOM: usize = 0x112;
/// How much of that a chapter keeps free above and below its text, and what says how its columns stand.
const ABOVE: usize = 44;
const BELOW: usize = 46;
const COLUMNS: usize = 48;
/// The number of a chapter, which what comes before the first one and after the last one does not have, that of its first page, and how
/// many pages it had.
const NUMBER: usize = 76;
const FIRST_PAGE: usize = 78;
const PAGES: usize = 82;
/// On which pages a header is, and whether it begins on the page after this one.
const SIDE: usize = 44;
const LATER: usize = 45;
const EVEN: u8 = 1;
const ODD: u8 = 2;
/// How long what is said of a name is. The name is in it, and its last two bytes are its number.
const NAME_LEN: usize = 0x106;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let starts = file.starts(&mut budget)?;
    let [list, data] = file.lists();
    let list = file.piece(list, &starts, &mut budget)?;
    let data = file.piece(data, &starts, &mut budget)?;
    budget.memory(data.len())?;
    let mut items = Items::new(&list, data.into_owned(), &mut budget)?;
    let about = file.piece(file.about(), &starts, &mut budget)?;
    if !items.iter().any(|item| item.kind == kind::CHAPTER) {
        find_texts(file, &starts, &mut items, &mut budget)?;
    }
    let chapters = chapters(&items, &mut budget)?;
    if chapters.is_empty() {
        return Err(if items.is_damaged { Error::UnsupportedVersion } else { Error::NotThisFormat });
    }
    let mut reader = Reader {
        file,
        items: &items,
        names: names(&about, &mut budget)?,
        starts,
        document: Document::default(),
        losses: Losses::new(),
        budget,
        pictures: Vec::new(),
        lost_fonts: Vec::new(),
        paragraph: 0,
        chapter: (0, 0),
        note_number: None,
        note_mark: None,
    };
    if items.is_damaged {
        reader.losses.add(What::Damage, How::Dropped, Place::Document);
    }
    // The looks with names are in the text as well, but not what they are called.
    if items.iter().any(|item| item.kind == kind::LOOK && item.word(0) > 4) {
        reader.losses.add(What::Style, How::Dropped, Place::Document);
    }
    reader.defaults(&chapters)?;
    let sides = |item: Item<'_>| matches!(item.byte(SIDE), EVEN | ODD);
    let is_band = |item: &Item<'_>| matches!(item.kind, kind::HEADER | kind::FOOTER);
    reader.document.even_pages_differ = items.iter().filter(is_band).any(sides);
    let mut next_page = 1;
    for chapter in &chapters {
        reader.chapter(chapter, &about)?;
        let first_page = chapter.word(FIRST_PAGE);
        if first_page != next_page
            && let Some(section) = reader.document.sections.last_mut()
        {
            section.first_page = Some(first_page.into());
        }
        next_page = first_page.saturating_add(chapter.word(PAGES));
    }
    Ok((reader.document, reader.losses))
}

/// Looks for the texts of chapters among the pieces, for a file whose list of things is lost.
fn find_texts(
    file: &File<'_>,
    starts: &[usize],
    items: &mut Items,
    budget: &mut Budget,
) -> Result<(), Error> {
    for number in 0..file.count() {
        let piece = file.piece(number, starts, budget)?;
        let first = Lines::new(&piece, CHAPTER_HEAD).next();
        if first.is_some_and(|line| line.text.first() == Some(&sign::PARAGRAPH)) {
            items.add_chapter(number, budget)?;
            items.is_damaged = true;
        }
    }
    Ok(())
}

/// The chapters in their order: each says which one is next.
fn chapters<'i>(items: &'i Items, budget: &mut Budget) -> Result<Vec<Item<'i>>, Error> {
    let of_kind = || items.iter().filter(|item| item.kind == kind::CHAPTER && item.piece().is_some());
    let count = of_kind().count();
    budget.memory(count * 2 * size_of::<Item<'_>>())?;
    budget.work(count.saturating_mul(count))?;
    let mut left: Vec<Item<'i>> = of_kind().collect();
    let mut chapters: Vec<Item<'i>> = Vec::with_capacity(count);
    while !left.is_empty() {
        let next = chapters.last().and_then(|last| left.iter().position(|item| item.number == last.next));
        let is_first = |item: &Item<'_>| left.iter().all(|other| other.next != item.number);
        let at = next.or_else(|| left.iter().position(is_first)).unwrap_or(0);
        chapters.push(left.remove(at));
    }
    Ok(chapters)
}

/// The names of what is numbered, such as listings.
fn names(about: &[u8], budget: &mut Budget) -> Result<Vec<(u16, String)>, Error> {
    let mut names = Vec::new();
    budget.work(about.len())?;
    for at in 0..about.len().saturating_sub(4 + NAME_LEN) {
        let len = usize::from(about[at + 8]);
        let name = &about[at + 9..][..len.min(32)];
        let is_name = u32_at(about, at) == Some(NAME_LEN as u32)
            && (1..32).contains(&len)
            && name.iter().all(|byte| *byte >= b' ');
        if let Some(number) = u16_at(about, at + 2 + NAME_LEN).filter(|_| is_name) {
            budget.memory(64 + len)?;
            names.push((number, charset::mac_roman_text(name)));
        }
    }
    Ok(names)
}

impl Reader<'_> {
    /// The font and the size that most of the text has.
    fn defaults(&mut self, chapters: &[Item<'_>]) -> Result<(), Error> {
        let mut counts = Vec::new();
        let file = self.file;
        for piece in chapters.iter().filter_map(Item::piece) {
            let bytes = file.piece(piece, &self.starts, &mut self.budget)?;
            lines::count(&bytes, &mut counts, &mut self.budget)?;
        }
        let known = counts.iter().filter(|((font, size), _)| *size > 0 && mac_font::name(*font).is_some());
        let most = known.max_by_key(|count| (count.1, std::cmp::Reverse(count.0))).map(|count| count.0);
        self.document.default_chars = CharProps {
            font: Some(most.and_then(|look| mac_font::name(look.0)).unwrap_or(USUAL_FONT).into()),
            size: Some(most.map_or(USUAL_SIZE, |look| Length::points(look.1.into()))),
            ..CharProps::default()
        };
        self.document.default_tab = Some(USUAL_TAB);
        Ok(())
    }

    fn chapter(&mut self, chapter: &Item<'_>, about: &[u8]) -> Result<(), Error> {
        let Some(piece) = chapter.piece() else { return Ok(()) };
        self.chapter = (chapter.word(NUMBER), chapter.word(PAGES));
        self.budget.memory(size_of::<Section>())?;
        let mut section = Section::default();
        let columns = self.items.of_kind(chapter.word(COLUMNS), kind::COLUMNS);
        let columns = columns.as_ref().map(looks::columns).unwrap_or_default();
        self.budget.memory(columns.len() * size_of::<Column>())?;
        match page(about, chapter, &columns) {
            Some(page) => (section.page, section.columns) = (page, uneven(&columns)),
            None => self.losses.add(What::Section, How::Replaced, Place::Document),
        }
        let (blocks, bands) = self.text(piece, CHAPTER_HEAD, Of::Chapter, 0)?;
        section.blocks = blocks;
        let is_first = self.document.sections.is_empty();
        let mut later = false;
        for (kind, bands_of) in [(kind::HEADER, &mut section.headers), (kind::FOOTER, &mut section.footers)] {
            for &number in &bands {
                let Some(item) = self.items.of_kind(number, kind) else { continue };
                let blocks = self.other(&item, Of::Other, 1)?;
                let (side, is_later) = (item.byte(SIDE), item.byte(LATER) != 0);
                self.budget.memory(3 * blocks.len() * size_of::<Block>())?;
                if side != ODD {
                    bands_of.even = self.document.even_pages_differ.then(|| blocks.clone());
                }
                if side != EVEN {
                    later |= is_later;
                    bands_of.first = (!is_later).then(|| blocks.clone());
                    bands_of.other = Some(blocks);
                }
            }
            // Without this a chapter would have what the one before it has.
            if !is_first {
                bands_of.other.get_or_insert_default();
            }
        }
        section.first_page_differs = later;
        for bands in [&mut section.headers, &mut section.footers] {
            match later {
                true => _ = bands.first.get_or_insert_default(),
                false => bands.first = None,
            }
            if !is_first && self.document.even_pages_differ {
                bands.even.get_or_insert_default();
            }
        }
        self.document.sections.push(section);
        Ok(())
    }
}

/// The paper and the margins of a chapter, if they can be so.
fn page(about: &[u8], chapter: &Item<'_>, columns: &[[Length; 2]]) -> Option<Page> {
    let length = |at: usize| {
        let points = i32::from_be_bytes(bytes(about, at)?);
        Some(Length::new(points.into(), Unit::per_inch(72 << 16)))
    };
    let (height, width) = (length(PAPER)?, length(PAPER + 4)?);
    let [top, left, bottom, right] = [0, 4, 8, 12].map(|side| length(ROOM + side));
    let (top, left, bottom) = (top?, left?, height - bottom?);
    let (from, to) = match (columns.first(), columns.last()) {
        (Some(first), Some(last)) => (left + first[0], left + last[1]),
        _ => (left, right?),
    };
    let room = |at: usize| Length::points(chapter.word(at).into());
    let margins =
        Sides { top: top + room(ABOVE), right: width - to, bottom: bottom + room(BELOW), left: from };
    let sides = [margins.top, margins.right, margins.bottom, margins.left, top, bottom];
    let is_right = sides.iter().all(|&side| side >= Length::ZERO)
        && margins.top + margins.bottom < height
        && from < to
        && columns.windows(2).all(|two| two[0][1] <= two[1][0])
        && columns.iter().all(|column| column[0] < column[1]);
    is_right.then_some(Page { width, height, margins, header: top, footer: bottom, ..Page::default() })
}

/// Columns by their edges.
fn uneven(edges: &[[Length; 2]]) -> Columns {
    let gap = |at: usize| edges.get(at + 1).map_or(Length::ZERO, |next| next[0] - edges[at][1]);
    let column = |at: usize| Column { width: edges[at][1] - edges[at][0], gap: gap(at) };
    let all: Vec<Column> = (0..edges.len()).map(column).collect();
    let nearly = |a: Length, b: Length| a - b <= Length::points(1) && b - a <= Length::points(1);
    let is_even = all.iter().all(|column| nearly(column.width, all[0].width))
        && all.iter().rev().skip(1).all(|column| nearly(column.gap, all[0].gap));
    Columns {
        count: all.len().clamp(1, u16::MAX.into()) as u16,
        gap: if all.len() > 1 { gap(0) } else { Columns::default().gap },
        uneven: if is_even { Vec::new() } else { all },
        ..Columns::default()
    }
}
