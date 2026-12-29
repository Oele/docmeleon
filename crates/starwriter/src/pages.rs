//! The styles of pages, and the sections of a document that come from them.

use docmeleon_core::{Error, How, Length, Place, What};
use docmeleon_text::{Block, Column, Columns, NumberKind, Page, Section, SectionStart, Sides};

use crate::attributes::{NewPage, id};
use crate::bytes::{Bytes, Record, Records};
use crate::frames::{Format, format_of};
use crate::letters::Names;
use crate::lists;
use crate::pool::Attribute;
use crate::read::{Flow, Reader};

/// Bits that say on which pages a style is used, and what those have in common.
const ON_LEFT: u16 = 1;
const ON_RIGHT: u16 = 2;
const SAME_HEADER: u16 = 0x40;
const SAME_FOOTER: u16 = 0x80;

/// A style of pages.
#[derive(Clone, Debug, Default)]
pub(crate) struct PageStyle<'a> {
    pub(crate) name: String,
    /// The one that the pages after it have.
    next: String,
    numbers: u8,
    uses: u16,
    /// What it says of right pages, and of left ones.
    sides: [Format<'a>; 2],
}

/// A header or a footer, and how high it is with the room between it and the text.
struct Band<'a> {
    text: &'a [u8],
    height: i64,
}

impl<'a> PageStyle<'a> {
    fn of(record: &Record<'a>, names: &Names) -> Option<PageStyle<'a>> {
        let mut split = record.split()?;
        let mut name = || split.fixed.word().and_then(|name| names.get(name)).unwrap_or_default().to_owned();
        let (name, next) = (name(), name());
        split.fixed.word()?;
        let (numbers, uses) = (split.fixed.byte()?, split.fixed.word()?);
        let mut sides =
            Records::new(split.rest.0).filter(|own| own.kind == b'S').map(|own| Format::of(own.body));
        let right = sides.next()?;
        let left = sides.next().unwrap_or_default();
        Some(PageStyle { name, next, numbers, uses, sides: [right, left] })
    }

    /// How wide the text on a page is.
    pub(crate) fn text_width(&self) -> i64 {
        let format = &self.sides[0];
        let size = format.size().map_or(0, |size| size.width);
        let beside = format.beside();
        (size - beside.left - beside.right).max(0)
    }

    fn is_for(&self, side: u16) -> bool {
        self.uses & side != 0
    }

    /// Its paper and margins.
    fn page(&self) -> Page {
        let format = &self.sides[0];
        let mut page = Page::default();
        let length = |n: i64| Length::twips(n.max(0));
        if let Some(size) = format.size().filter(|size| size.width > 0 && size.height > 0) {
            (page.width, page.height) = (length(size.width), length(size.height));
        }
        let beside = format.beside();
        let [above, below] = format.above();
        let height =
            |id: u16| self.sides.iter().filter_map(|side| band(side, id)).map(|band| band.height).max();
        page.margins = Sides {
            top: length(above + height(id::HEADER).unwrap_or(0)),
            right: length(beside.right),
            bottom: length(below + height(id::FOOTER).unwrap_or(0)),
            left: length(beside.left),
        };
        (page.header, page.footer) = (length(above), length(below));
        page
    }

    fn columns(&self) -> Columns {
        self.sides[0].get(id::COLUMNS).and_then(|own| columns(own, self.text_width())).unwrap_or_default()
    }

    /// On left pages the margins at the sides have changed places.
    fn is_mirrored(&self) -> bool {
        let [right, left] = [&self.sides[0], &self.sides[1]].map(Format::beside);
        self.uses & (ON_LEFT | ON_RIGHT) == ON_LEFT | ON_RIGHT
            && left != right
            && (left.left, left.right) == (right.right, right.left)
    }
}

/// How high the program makes a header with one line.
const LINE: i64 = 283;

/// The header or the footer of a side, if it has one.
fn band<'a>(format: &Format<'a>, id: u16) -> Option<Band<'a>> {
    let (&is_there, rest) = format.get(id)?.data.split_first()?;
    let record = Records::new(rest).next().filter(|_| is_there != 0)?;
    let own = format_of(&record);
    let [above, below] = own.above();
    let text = own.get(id::TEXT)?.data;
    // Where the height is not said, it is that of a line and the room.
    let height = own.size().filter(|size| !size.is_open).map_or(LINE + above + below, |size| size.height);
    Some(Band { text, height })
}

/// The columns of a page or a section. None if there is only one.
pub(crate) fn columns(attribute: &Attribute<'_>, text_width: i64) -> Option<Columns> {
    let mut bytes = Bytes(attribute.data);
    bytes.take(3)?;
    let gap = bytes.word()?;
    let total = i64::from(bytes.word()?);
    bytes.byte()?;
    let line = bytes.word()? > 0;
    bytes.take(6)?;
    let count = bytes.word().filter(|count| (2..100).contains(count))?;
    // Of each how wide it is with the room at its sides, and that room.
    let mut parts = Vec::new();
    for _ in 0..count {
        let [Some(width), Some(left), Some(_), Some(right), Some(_)] = [(); 5].map(|()| bytes.word()) else {
            break;
        };
        parts.push([width, left, right].map(i64::from));
    }
    let mut columns = Columns { count, gap: Length::twips(gap.into()), line, uneven: Vec::new() };
    let widths: Vec<i64> = parts.iter().map(|[width, left, right]| (width - left - right).max(0)).collect();
    let (least, most) = (widths.iter().min()?, widths.iter().max()?);
    let is_uneven = most - least > most / 50 + 20;
    if parts.len() == usize::from(count) {
        let own =
            |n: i64| Length::twips(n).scaled(if text_width > 0 { text_width } else { total }, total.max(1));
        let room = |at: usize| parts.get(at + 1).map_or(0, |next| parts[at][2] + next[1]);
        if gap == 0 {
            columns.gap = Length::twips(room(0));
        }
        if is_uneven {
            columns.uneven = (0..parts.len())
                .map(|at| Column { width: own(widths[at]), gap: Length::twips(room(at)) })
                .collect();
        }
    }
    Some(columns)
}

/// The page styles in their stream, with the names of that.
pub(crate) fn styles<'a>(data: &'a [u8]) -> (Vec<PageStyle<'a>>, Names, bool) {
    let mut names = Names::default();
    let mut styles = Vec::new();
    let mut records = Records::new(data);
    for record in records.by_ref() {
        match record.kind {
            b'!' => names = Names::of(&record),
            b'P' => {
                let own = record.split().map_or(&[][..], |split| split.rest.0);
                let of = |own: Record<'a>| PageStyle::of(&own, &names);
                styles.extend(Records::new(own).filter(|own| own.kind == b'p').filter_map(of));
            }
            b'Z' => return (styles, names, false),
            _ => {}
        }
    }
    let is_broken = !data.is_empty();
    (styles, names, is_broken)
}

impl<'a> Reader<'a> {
    /// The place of the page style with a name.
    pub(crate) fn page_style(&self, name: &str) -> Option<usize> {
        self.pages.iter().position(|style| style.name == name)
    }

    /// A section with pages of this style. Its blocks are still to come.
    pub(crate) fn section(&mut self, style: usize, new: &NewPage, is_first: bool) -> Result<Section, Error> {
        let Some(own) = self.pages.get(style).cloned() else { return Ok(Section::default()) };
        // After the first page of some comes another style.
        let after =
            self.page_style(&own.next).filter(|&next| next != style).map(|next| self.pages[next].clone());
        let mut section = Section {
            page: own.page(),
            columns: own.columns(),
            page_numbers: lists::kind(own.numbers).unwrap_or(NumberKind::Decimal),
            first_page: new.number.or(is_first.then_some(1)),
            ..Section::default()
        };
        if self.pages.iter().any(PageStyle::is_mirrored) {
            self.document.mirrored_margins = true;
        }
        let (on_left, on_right) = (own.is_for(ON_LEFT), own.is_for(ON_RIGHT));
        // Styles for left and for right pages that come after each other are the two sides of one.
        let other_side = after.as_ref().filter(|after| {
            let bits = after.uses & (ON_LEFT | ON_RIGHT);
            on_left != on_right && bits != own.uses & (ON_LEFT | ON_RIGHT) && bits != ON_LEFT | ON_RIGHT
        });
        if on_left != on_right {
            section.start = if on_left { SectionStart::EvenPage } else { SectionStart::OddPage };
        }
        let after = if other_side.is_some() { None } else { after.as_ref() };
        section.first_page_differs = after.is_some();
        if after.is_some_and(|after| after.page() != section.page || after.columns() != section.columns) {
            self.losses.add(What::Section, How::Approximated, Place::Document);
        }
        let main = after.unwrap_or(&own);
        for (id, same) in [(id::HEADER, SAME_HEADER), (id::FOOTER, SAME_FOOTER)] {
            let first = if after.is_some() { Some(self.band(&own, 0, id)?) } else { None };
            let of_right = self.band(main, 0, id)?;
            let (other, even) = match other_side {
                Some(side) if on_left => (self.band(side, 0, id)?, Some(of_right)),
                Some(side) => {
                    let even = self.band(side, 0, id)?;
                    (of_right, Some(even))
                }
                None if main.uses & same == 0 => (of_right, Some(self.band(main, 1, id)?)),
                None => (of_right, None),
            };
            let bands = if id == id::HEADER { &mut section.headers } else { &mut section.footers };
            self.document.even_pages_differ |= even.as_ref().is_some_and(|even| *even != other);
            bands.even = even.or_else(|| Some(other.clone()));
            bands.other = Some(other);
            bands.first = first;
        }
        Ok(section)
    }

    /// What is in the header or the footer of a side of a page style: nothing if it has none.
    fn band(&mut self, style: &PageStyle<'a>, side: usize, id: u16) -> Result<Vec<Block>, Error> {
        let Some(band) = band(&style.sides[side], id) else { return Ok(Vec::new()) };
        let names = std::mem::replace(&mut self.names, self.page_names.clone());
        let flow = Flow { width: style.text_width(), ..Flow::new(false) };
        let blocks = self.counted_apart(band.text, &flow);
        self.names = names;
        blocks
    }
}
