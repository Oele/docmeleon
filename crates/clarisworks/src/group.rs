//! Data sets without text of their own: frames that stand on a page or in a line, painted pictures, and tables.

use docmeleon_core::{Budget, Error};

use crate::bytes::{Items, long, sized, word};
use crate::file::Version;

/// Where something is, in parts of a point: 256 of them are one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    /// How far down it starts.
    pub top: i32,
    /// How far to the right.
    pub left: i32,
    /// Where it ends.
    pub bottom: i32,
    /// Its right side.
    pub right: i32,
}

impl Place {
    fn of(data: &[u8], at: usize) -> Option<Place> {
        let [top, left, bottom, right] = [0, 4, 8, 12].map(|n| long(data, at + n).map(|n| n as i32));
        Some(Place { top: top?, left: left?, bottom: bottom?, right: right? })
    }
}

/// Something with a place of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame<'a> {
    /// What it is: 1 what is in another data set, 2 to 7 a line and other shapes, 8 a picture.
    pub kind: u8,
    /// Bits that say of what in the document it is.
    pub flags: u16,
    /// Where it is.
    pub place: Place,
    /// The data set that it shows.
    pub set: u16,
    /// The picture, in the format of the Macintosh's (`PICT`).
    pub picture: Option<&'a [u8]>,
}

impl Frame<'_> {
    /// Shows what is in another data set.
    pub const SET: u8 = 1;
    /// Shows a picture. The first version has another number for it.
    pub const PICTURE: u8 = 8;
    /// Shows a text that is turned. It does not say which: it is one that is part of the same data set.
    pub const TURNED: u8 = 0x0b;
    /// It is the page.
    pub const IS_PAGE: u16 = 0x0800;
    /// In versions 1 and 2: it is a header or a footer.
    pub const IS_BAND: u16 = 0x0400;
}

/// The frames in the items of a data set, with the pictures in the lists after them.
pub(crate) fn frames<'a>(
    items: &Items<'a>,
    lists: &[&'a [u8]],
    version: Version,
    budget: &mut Budget,
) -> Result<Vec<Frame<'a>>, Error> {
    let mut frames = Vec::new();
    // Each picture has a list, in the order of the frames. There are others, which look otherwise.
    let mut pictures = lists.iter().filter(|list| is_picture(list));
    let set = if version == Version::One { 30 } else { 32 };
    for item in items.iter() {
        let Some((&kind, place)) = item.first().zip(Place::of(item, 4)) else { continue };
        budget.memory(size_of::<Frame<'_>>())?;
        let is_picture = match version {
            Version::One => matches!(kind, 0x0b | 0x0f),
            _ => kind == Frame::PICTURE,
        };
        frames.push(Frame {
            kind: if is_picture { Frame::PICTURE } else { kind },
            flags: word(item, 2).unwrap_or(0),
            place,
            set: word(item, set).unwrap_or(0),
            picture: is_picture.then(|| pictures.next().copied()).flatten(),
        });
    }
    Ok(frames)
}

/// Whether there is a picture of the Macintosh in a list: after its size and its frame comes what version it has.
fn is_picture(list: &[u8]) -> bool {
    list.get(10..14) == Some(&[0, 0x11, 2, 0xff]) || list.get(10..12) == Some(&[0x11, 1])
}

/// A painted picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Painting<'a> {
    /// How many dots it is wide.
    pub width: u16,
    /// How many it is high.
    pub height: u16,
    /// How many bits a dot has: 1, 2, 4, 8, 16 or 32.
    pub depth: u16,
    /// The colours of dots of up to eight bits.
    pub colors: Vec<[u8; 3]>,
    /// Rows from the top, with a dot more on every side.
    pub dots: &'a [u8],
}

impl<'a> Painting<'a> {
    /// Takes what a data set has before its items, and its lists.
    pub(crate) fn of(
        extra: &[u8],
        lists: &[&'a [u8]],
        budget: &mut Budget,
    ) -> Result<Option<Painting<'a>>, Error> {
        let [depth, height, width] = [12, 68, 70].map(|at| word(extra, at).unwrap_or(0));
        let (Some(colors), Some(dots)) = (lists.first(), lists.get(1)) else { return Ok(None) };
        let row = Painting::row(width, depth);
        let is_known = matches!(depth, 1 | 2 | 4 | 8 | 16 | 32) && width > 0 && height > 0;
        if !is_known || dots.len() < row * (usize::from(height) + 2) {
            return Ok(None);
        }
        // Eight bytes about all of them, and then a number and the three parts of each. Those of a screen are in their order.
        let by_order = word(colors, 4).is_some_and(|flags| flags & 0x8000 != 0);
        let mut table = Vec::new();
        if depth <= 8 {
            budget.memory(3 << depth)?;
            table.resize(1 << depth, [0; 3]);
            for (at, item) in colors.get(8..).unwrap_or_default().as_chunks::<8>().0.iter().enumerate() {
                let number = if by_order { at } else { usize::from(item[0]) << 8 | usize::from(item[1]) };
                if let Some(color) = table.get_mut(number) {
                    *color = [item[2], item[4], item[6]];
                }
            }
        }
        Ok(Some(Painting { width, height, depth, colors: table, dots }))
    }

    /// How many bytes a row has: an even number.
    fn row(width: u16, depth: u16) -> usize {
        ((usize::from(width) + 2) * usize::from(depth)).div_ceil(16) * 2
    }

    /// The part of it that is so wide and high from its corner, as a bitmap of Windows without a file's header.
    pub fn to_dib(&self, width: u16, height: u16) -> Vec<u8> {
        let (width, height) = (width.min(self.width), height.min(self.height));
        let row = Painting::row(self.width, self.depth);
        let row_len = Painting::dib_row(width, self.depth);
        let mut out = Vec::with_capacity(self.dib_len(width, height));
        let bits = if self.depth <= 8 { 8 } else { 24 };
        for n in [40, width.into(), height.into(), 1 | bits << 16] {
            out.extend(u32::to_le_bytes(n));
        }
        out.resize(40, 0);
        if self.depth <= 8 {
            let colors = self.colors.iter().copied().chain(std::iter::repeat([0; 3])).take(256);
            colors.for_each(|[red, green, blue]| out.extend([blue, green, red, 0]));
        }
        for line in (1..=usize::from(height)).rev() {
            let from = out.len();
            let line = self.dots.get(line * row..).unwrap_or_default();
            for dot in 1..=usize::from(width) {
                let byte = |at: usize| line.get(at).copied().unwrap_or(0);
                match self.depth {
                    16 => {
                        let color = u16::from_be_bytes([byte(2 * dot), byte(2 * dot + 1)]);
                        // Five bits for each part.
                        let parts = [0, 5, 10].map(|shift| (color >> shift & 31) as u8);
                        out.extend(parts.map(|part| part << 3 | part >> 2));
                    }
                    32 => out.extend([3, 2, 1].map(|n| byte(4 * dot + n))),
                    depth => {
                        let depth = usize::from(depth);
                        let shift = 8 - depth - dot * depth % 8;
                        out.push(byte(dot * depth / 8) >> shift & (0xff >> (8 - depth)));
                    }
                }
            }
            out.resize(from + row_len, 0);
        }
        out
    }

    fn dib_row(width: u16, depth: u16) -> usize {
        (usize::from(width) * if depth <= 8 { 1 } else { 3 }).next_multiple_of(4)
    }

    /// How long that bitmap is, for whoever has to pay for it.
    pub fn dib_len(&self, width: u16, height: u16) -> usize {
        let colors = if self.depth <= 8 { 4 * 256 } else { 0 };
        40 + colors + Painting::dib_row(width, self.depth) * usize::from(height)
    }
}

/// A cell of a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// Where it is in the table.
    pub place: Place,
    /// The data set with its text, or 0.
    pub set: u16,
}

/// The cells in the lists of a table: the first has its lines, and the second these.
pub(crate) fn cells(lists: &[&[u8]], budget: &mut Budget) -> Result<Vec<Cell>, Error> {
    let items = lists.get(1).and_then(|list| Items::of(list)).unwrap_or_default();
    budget.memory(items.iter().count() * size_of::<Cell>())?;
    let cell = |item: &[u8]| Some(Cell { place: Place::of(item, 0)?, set: word(item, 26)? });
    Ok(items.iter().filter_map(cell).collect())
}

/// The lists from a place to the next data set, and where they end.
pub(crate) fn lists<'a>(
    data: &'a [u8],
    mut at: usize,
    budget: &mut Budget,
) -> Result<(Vec<&'a [u8]>, usize), Error> {
    let mut lists = Vec::new();
    while !data[at.min(data.len())..].starts_with(crate::file::SET)
        && let Some((list, next)) = sized(data, at)
    {
        budget.memory(size_of::<&[u8]>())?;
        budget.work(1)?;
        lists.push(list);
        at = next;
    }
    Ok((lists, at))
}
